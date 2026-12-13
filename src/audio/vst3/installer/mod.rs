//! Linux Wine plugin installer runner with automatic prefix/yabridge integration.
pub(crate) mod prefixes;
pub(crate) mod probe;
pub(crate) mod tools;
pub(crate) mod webview2;

pub(crate) use prefixes::{WinePrefix, discover_prefixes};
pub(crate) use probe::{Vst3ProbeItem, probe_prefix};
pub(crate) use tools::{
    WINETRICKS_VERBS, WineRunner, WineToolStatus, create_clean_prefix, detect_tool_status,
    discover_runners, launch_winecfg, open_prefix_vst3_dir, run_winetricks,
};
pub(crate) use webview2::install_webview2;

#[cfg(target_os = "linux")]
use prefixes::{home_dir, load_yabridgectl_plugin_dirs, scan_dir_plugins, standard_vst_dirs};
use std::{
    fs,
    path::{Path, PathBuf},
};

#[derive(Debug, Clone)]
pub(crate) struct InstallOutcome {
    pub exit_code: i32,
    pub added_dirs: Vec<PathBuf>,
    pub synced_yabridge: bool,
    pub sync_note: String,
    pub new_plugins: Vec<String>,
    pub probe_results: Vec<Vst3ProbeItem>,
}

fn state_file() -> Option<PathBuf> {
    if cfg!(test) {
        return None;
    }
    let data = std::env::var_os("XDG_DATA_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME")
                .filter(|v| !v.is_empty())
                .map(|h| PathBuf::from(h).join(".local/share"))
        })?;
    Some(data.join("hay-daw/wine-installer-prefix.txt"))
}

pub(crate) fn last_used_prefix() -> Option<PathBuf> {
    let raw = fs::read_to_string(state_file()?).ok()?;
    let trimmed = raw.trim();
    (!trimmed.is_empty())
        .then(|| PathBuf::from(trimmed))
        .filter(|p| p.is_dir())
}

#[cfg(target_os = "linux")]
pub(crate) fn save_last_used_prefix(prefix: &Path) {
    let Some(file) = state_file() else {
        return;
    };
    if let Some(parent) = file.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::write(file, format!("{}\n", prefix.display()));
}

#[cfg(target_os = "linux")]
pub(crate) fn run_installer(
    prefix: &Path,
    installer: &Path,
    runner: Option<&Path>,
    auto_sync: bool,
) -> Result<InstallOutcome, String> {
    let is_vst3 = installer
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("vst3"));
    if is_vst3 && installer.exists() {
        return tools::install_vst3_bundle(prefix, installer, auto_sync);
    }
    if !installer.is_file() {
        return Err(format!("Installer not found: {}", installer.display()));
    }
    if prefix.as_os_str().is_empty() {
        return Err("Select or create a Wine prefix folder first".into());
    }
    fs::create_dir_all(prefix).map_err(|e| format!("Cannot create Wine prefix: {e}"))?;

    let before_plugins = snapshot_prefix_plugins(prefix);
    let need_boot = !prefix.join("system.reg").is_file();

    if need_boot {
        let mut boot = wine_command(runner)?;
        configure_wine_env(&mut boot, prefix);
        boot.arg("wineboot").arg("--init");
        let out = boot
            .output()
            .map_err(|e| format!("Failed to initialize Wine prefix: {e}"))?;
        if !out.status.success() {
            let err = summarize_stderr(&out.stderr);
            return Err(format!("wineboot failed ({}): {err}", out.status));
        }
    }

    let mut cmd = wine_command(runner)?;
    configure_wine_env(&mut cmd, prefix);
    if let Some(parent) = installer.parent().filter(|p| p.is_dir()) {
        cmd.current_dir(parent);
    }
    let is_msi = installer
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("msi"));
    if is_msi {
        cmd.arg("msiexec").arg("/i").arg(installer);
    } else {
        cmd.arg(installer);
    }

    let output = cmd
        .output()
        .map_err(|e| format!("Failed to launch Wine installer: {e}"))?;
    let exit_code = output.status.code().unwrap_or(-1);
    if !matches!(exit_code, 0 | 3010) {
        let detail = summarize_stderr(&output.stderr);
        let suffix = if detail.is_empty() {
            String::new()
        } else {
            format!(" · {detail}")
        };
        return Err(format!("Installer exited with code {exit_code}{suffix}"));
    }

    save_last_used_prefix(prefix);
    let after_plugins = snapshot_prefix_plugins(prefix);
    let new_plugins: Vec<String> = after_plugins
        .into_iter()
        .filter(|name| {
            !before_plugins
                .iter()
                .any(|old| old.eq_ignore_ascii_case(name))
        })
        .collect();

    if !auto_sync {
        return Ok(InstallOutcome {
            exit_code,
            added_dirs: Vec::new(),
            synced_yabridge: false,
            sync_note: "yabridge sync skipped (enable auto-sync or press Sync)".into(),
            new_plugins,
            probe_results: Vec::new(),
        });
    }

    match sync_prefix_with_yabridge(Some(prefix)) {
        Ok((added_dirs, sync_note)) => {
            super::scan::clear_cache();
            let probe_results = probe::probe_matching_plugins(prefix, &new_plugins);
            Ok(InstallOutcome {
                exit_code,
                added_dirs,
                synced_yabridge: true,
                sync_note,
                new_plugins,
                probe_results,
            })
        }
        Err(err) => Ok(InstallOutcome {
            exit_code,
            added_dirs: Vec::new(),
            synced_yabridge: false,
            sync_note: err,
            new_plugins,
            probe_results: Vec::new(),
        }),
    }
}

#[cfg(not(target_os = "linux"))]
pub(crate) fn run_installer(
    _prefix: &Path,
    _installer: &Path,
    _runner: Option<&Path>,
    _auto_sync: bool,
) -> Result<InstallOutcome, String> {
    Err("Wine VST installer is only available on Linux".into())
}

#[cfg(target_os = "linux")]
pub(crate) fn sync_yabridge(prefix: Option<&Path>) -> Result<(Vec<PathBuf>, String), String> {
    let res = sync_prefix_with_yabridge(prefix)?;
    super::scan::clear_cache();
    Ok(res)
}

#[cfg(not(target_os = "linux"))]
pub(crate) fn sync_yabridge(_prefix: Option<&Path>) -> Result<(Vec<PathBuf>, String), String> {
    Err("yabridge sync is only available on Linux".into())
}

#[cfg(target_os = "linux")]
pub(super) fn sync_prefix_with_yabridge(
    prefix: Option<&Path>,
) -> Result<(Vec<PathBuf>, String), String> {
    let existing = load_yabridgectl_plugin_dirs();
    let existing_canon: Vec<PathBuf> = existing
        .iter()
        .filter_map(|p| p.canonicalize().ok())
        .collect();
    let mut added = Vec::new();

    if let Some(prefix) = prefix {
        for dir in populated_vst_dirs(prefix) {
            let Ok(canon) = dir.canonicalize() else {
                continue;
            };
            let covered = existing_canon.iter().any(|known| canon.starts_with(known));
            if covered {
                continue;
            }
            let mut add_cmd = host_command("yabridgectl")?;
            add_cmd.arg("add").arg(&dir);
            let out = add_cmd
                .output()
                .map_err(|e| format!("Failed to run yabridgectl add: {e}"))?;
            if out.status.success() {
                added.push(dir);
            }
        }
    }

    let mut sync_cmd = host_command("yabridgectl")?;
    sync_cmd.arg("sync");
    let out = sync_cmd
        .output()
        .map_err(|e| format!("Failed to run yabridgectl sync: {e}"))?;
    if !out.status.success() {
        let err = summarize_stderr(&out.stderr);
        return Err(format!("yabridgectl sync failed ({}): {err}", out.status));
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    let summary = stdout
        .lines()
        .rev()
        .find(|line| !line.trim().is_empty())
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|| "yabridgectl sync completed".into());
    Ok((added, summary))
}

#[cfg(target_os = "linux")]
fn populated_vst_dirs(prefix: &Path) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    for dir in standard_vst_dirs(prefix) {
        if dir_has_plugins(&dir) {
            dirs.push(dir);
        }
    }
    // Also detect non-standard standalone bundle folders directly under drive_c (e.g. Pianoteq 9)
    let drive_c = prefix.join("drive_c");
    if let Ok(entries) = fs::read_dir(&drive_c) {
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name();
            let s = name.to_string_lossy();
            if path.is_dir()
                && !matches!(
                    s.as_ref(),
                    "Program Files" | "Program Files (x86)" | "ProgramData" | "users" | "windows"
                )
                && dir_has_vst3_bundle(&path)
            {
                dirs.push(path);
            }
        }
    }
    dirs
}

#[cfg(target_os = "linux")]
fn dir_has_plugins(dir: &Path) -> bool {
    let mut found = Vec::new();
    scan_dir_plugins(dir, &mut found, 1);
    !found.is_empty()
}

#[cfg(target_os = "linux")]
fn dir_has_vst3_bundle(dir: &Path) -> bool {
    let Ok(entries) = fs::read_dir(dir) else {
        return false;
    };
    for entry in entries.flatten().take(32) {
        let p = entry.path();
        if p.extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("vst3"))
        {
            return true;
        }
        if p.file_name().is_some_and(|n| n == "VST3") && dir_has_plugins(&p) {
            return true;
        }
    }
    false
}

#[cfg(target_os = "linux")]
fn snapshot_prefix_plugins(prefix: &Path) -> Vec<String> {
    let mut found = Vec::new();
    for dir in populated_vst_dirs(prefix) {
        scan_dir_plugins(&dir, &mut found, 128);
    }
    found
}

#[cfg(target_os = "linux")]
pub(super) fn configure_wine_env(cmd: &mut std::process::Command, prefix: &Path) {
    cmd.env("WINEPREFIX", prefix)
        .env_remove("LD_LIBRARY_PATH")
        .env_remove("LD_PRELOAD")
        .env_remove("WINELOADER");
    if std::env::var_os("WINEDEBUG").is_none() {
        cmd.env("WINEDEBUG", "fixme-all");
    }
}

#[cfg(target_os = "linux")]
fn use_distrobox_host() -> bool {
    find_binary("wine").is_none()
        && find_binary("distrobox-host-exec").is_some()
        && fs::symlink_metadata("/run/host/usr/bin/wine").is_ok()
}

#[cfg(target_os = "linux")]
fn distrobox_command(host_bin: PathBuf) -> std::process::Command {
    let mut cmd = std::process::Command::new("distrobox-host-exec");
    cmd.arg("env")
        .arg("-u")
        .arg("LD_LIBRARY_PATH")
        .arg("-u")
        .arg("LD_PRELOAD")
        .arg("-u")
        .arg("WINELOADER")
        .arg(host_bin);
    cmd
}

#[cfg(target_os = "linux")]
pub(super) fn wine_command(runner: Option<&Path>) -> Result<std::process::Command, String> {
    if let Some(bin) = runner {
        if !bin.is_file() {
            return Err(format!("Selected Wine runner not found: {}", bin.display()));
        }
        return Ok(std::process::Command::new(bin));
    }
    host_command("wine")
}

#[cfg(target_os = "linux")]
pub(super) fn host_command(tool: &str) -> Result<std::process::Command, String> {
    if use_distrobox_host()
        && let Some(host_bin) = find_host_binary(tool)
    {
        return Ok(distrobox_command(host_bin));
    }
    if let Some(bin) = find_binary(tool) {
        return Ok(std::process::Command::new(bin));
    }
    if find_binary("distrobox-host-exec").is_some()
        && let Some(host_bin) = find_host_binary(tool)
    {
        return Ok(distrobox_command(host_bin));
    }
    Err(format!(
        "Could not find `{tool}` in PATH or standard Linux locations"
    ))
}

#[cfg(target_os = "linux")]
pub(super) fn find_binary(tool: &str) -> Option<PathBuf> {
    if let Some(paths) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&paths) {
            let candidate = dir.join(tool);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    let mut fallbacks = vec![
        PathBuf::from("/usr/bin").join(tool),
        PathBuf::from("/usr/local/bin").join(tool),
    ];
    if let Some(home) = home_dir() {
        fallbacks.push(home.join(".local/bin").join(tool));
        fallbacks.push(home.join(".local/share/yabridge").join(tool));
    }
    fallbacks.into_iter().find(|p| p.is_file())
}

#[cfg(target_os = "linux")]
fn find_host_binary(tool: &str) -> Option<PathBuf> {
    let mut candidates = vec![
        PathBuf::from("/run/host/usr/bin").join(tool),
        PathBuf::from("/run/host/usr/local/bin").join(tool),
    ];
    if let Some(home) = home_dir() {
        candidates.push(home.join(".local/bin").join(tool));
    }
    candidates
        .into_iter()
        .find(|p| fs::symlink_metadata(p).is_ok())
        .map(|p| {
            p.strip_prefix("/run/host")
                .map(|rel| PathBuf::from("/").join(rel))
                .unwrap_or(p)
        })
}

#[cfg(target_os = "linux")]
pub(super) fn summarize_stderr(stderr: &[u8]) -> String {
    let text = String::from_utf8_lossy(stderr);
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.contains(":fixme:"))
        .rev()
        .take(2)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect::<Vec<_>>()
        .join(" | ")
}
