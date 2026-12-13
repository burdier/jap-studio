//! Wine/Proton runner discovery, tool health probes, clean prefix creation,
//! loose `.vst3` bundle installation, and prefix utilities (`winecfg`, `winetricks`, VST3 folder).
use super::InstallOutcome;
#[cfg(target_os = "linux")]
use super::{
    configure_wine_env, host_command, probe, save_last_used_prefix, summarize_stderr,
    sync_prefix_with_yabridge, wine_command,
};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct WineRunner {
    pub name: String,
    pub binary: PathBuf,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct WineToolStatus {
    pub wine: Option<String>,
    pub yabridge: Option<String>,
    pub winetricks: Option<String>,
}

/// Curated winetricks verbs commonly required by Windows VST3 installers & GUIs.
pub(crate) const WINETRICKS_VERBS: [(&str, &str); 4] = [
    ("vcrun2022", "VC++ 2022"),
    ("corefonts", "CoreFonts"),
    ("gdiplus", "GDI+"),
    ("dxvk", "DXVK"),
];

pub(crate) fn sanitize_prefix_name(raw: &str) -> String {
    let cleaned: String = raw
        .trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    let trimmed = cleaned.trim_matches('-');
    if trimmed.is_empty() {
        "vst-prefix".into()
    } else {
        trimmed.chars().take(40).collect()
    }
}

pub(crate) fn managed_prefixes_root() -> Option<PathBuf> {
    let data = std::env::var_os("XDG_DATA_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME")
                .filter(|v| !v.is_empty())
                .map(|h| PathBuf::from(h).join(".local/share"))
        })?;
    Some(data.join("hay-daw/wine-prefixes"))
}

#[cfg(target_os = "linux")]
pub(crate) fn discover_runners() -> Vec<WineRunner> {
    use std::collections::HashSet;

    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let mut push_bin = |name: String, bin: PathBuf| {
        if !bin.is_file() {
            return;
        }
        let key = bin.canonicalize().unwrap_or_else(|_| bin.clone());
        if seen.insert(key) {
            out.push(WineRunner { name, binary: bin });
        }
    };

    if let Some(bin) = super::find_binary("wine") {
        push_bin("System Wine".into(), bin);
    }
    if let Some(bin) = super::find_binary("wine-staging") {
        push_bin("Wine Staging".into(), bin);
    }
    push_bin(
        "Wine Staging (/opt)".into(),
        PathBuf::from("/opt/wine-staging/bin/wine"),
    );

    if let Some(home) = super::prefixes::home_dir() {
        // Bottles runners: ~/.local/share/bottles/runners/<name>/bin/wine
        scan_runner_dir(
            &home.join(".local/share/bottles/runners"),
            &["bin/wine"],
            "Bottles",
            &mut push_bin,
        );
        // Steam / GE-Proton compatibility tools
        for compat in [
            home.join(".steam/root/compatibilitytools.d"),
            home.join(".local/share/Steam/compatibilitytools.d"),
        ] {
            scan_runner_dir(
                &compat,
                &["files/bin/wine", "dist/bin/wine"],
                "Proton",
                &mut push_bin,
            );
        }
        // Lutris runners
        scan_runner_dir(
            &home.join(".local/share/lutris/runners/wine"),
            &["bin/wine"],
            "Lutris",
            &mut push_bin,
        );
    }
    out
}

#[cfg(target_os = "linux")]
fn scan_runner_dir(
    root: &Path,
    rel_bins: &[&str],
    tag: &str,
    push_bin: &mut impl FnMut(String, PathBuf),
) {
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let dir = entry.path();
        if !dir.is_dir() {
            continue;
        }
        let label = entry.file_name().to_string_lossy().to_string();
        for rel in rel_bins {
            let candidate = dir.join(rel);
            if candidate.is_file() {
                push_bin(format!("{tag} · {label}"), candidate);
                break;
            }
        }
    }
}

#[cfg(not(target_os = "linux"))]
pub(crate) fn discover_runners() -> Vec<WineRunner> {
    Vec::new()
}

#[cfg(target_os = "linux")]
pub(crate) fn detect_tool_status() -> WineToolStatus {
    WineToolStatus {
        wine: probe_version("wine", &["--version"]),
        yabridge: probe_version("yabridgectl", &["--version"]),
        winetricks: probe_version("winetricks", &["--version"]),
    }
}

#[cfg(target_os = "linux")]
fn probe_version(tool: &str, args: &[&str]) -> Option<String> {
    let mut cmd = host_command(tool).ok()?;
    cmd.args(args);
    let out = cmd.output().ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    text.lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .map(|line| line.chars().take(36).collect())
}

#[cfg(not(target_os = "linux"))]
pub(crate) fn detect_tool_status() -> WineToolStatus {
    WineToolStatus::default()
}

#[cfg(target_os = "linux")]
pub(crate) fn create_clean_prefix(name: &str, runner: Option<&Path>) -> Result<PathBuf, String> {
    let root = managed_prefixes_root()
        .ok_or_else(|| "Could not determine user data directory for new Wine prefix".to_string())?;
    let safe = sanitize_prefix_name(name);
    let prefix = root.join(safe);
    std::fs::create_dir_all(&prefix).map_err(|e| format!("Cannot create prefix folder: {e}"))?;

    let mut boot = wine_command(runner)?;
    configure_wine_env(&mut boot, &prefix);
    boot.env("WINEARCH", "win64").arg("wineboot").arg("--init");
    let out = boot
        .output()
        .map_err(|e| format!("Failed to initialize Wine prefix: {e}"))?;
    if !out.status.success() {
        let err = summarize_stderr(&out.stderr);
        return Err(format!("wineboot --init failed ({}): {err}", out.status));
    }

    let vst3_dir = prefix.join("drive_c/Program Files/Common Files/VST3");
    let _ = std::fs::create_dir_all(&vst3_dir);
    if let Ok(mut add_cmd) = host_command("yabridgectl") {
        let _ = add_cmd.arg("add").arg(&vst3_dir).output();
    }
    save_last_used_prefix(&prefix);
    Ok(prefix)
}

#[cfg(not(target_os = "linux"))]
pub(crate) fn create_clean_prefix(_name: &str, _runner: Option<&Path>) -> Result<PathBuf, String> {
    Err("Wine prefix creation is only available on Linux".into())
}

#[cfg(target_os = "linux")]
pub(crate) fn install_vst3_bundle(
    prefix: &Path,
    bundle: &Path,
    auto_sync: bool,
) -> Result<InstallOutcome, String> {
    let name = bundle
        .file_name()
        .ok_or_else(|| format!("Invalid VST3 path: {}", bundle.display()))?;
    let vst3_dir = prefix.join("drive_c/Program Files/Common Files/VST3");
    std::fs::create_dir_all(&vst3_dir)
        .map_err(|e| format!("Cannot create VST3 folder in prefix: {e}"))?;
    let dest = vst3_dir.join(name);
    copy_path_recursive(bundle, &dest)?;
    save_last_used_prefix(prefix);

    let plugin_name = bundle
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("VST3")
        .to_string();
    let new_plugins = vec![plugin_name];

    if !auto_sync {
        return Ok(InstallOutcome {
            exit_code: 0,
            added_dirs: Vec::new(),
            synced_yabridge: false,
            sync_note: "Copied .vst3 bundle (yabridge sync skipped)".into(),
            new_plugins,
            probe_results: Vec::new(),
        });
    }

    match sync_prefix_with_yabridge(Some(prefix)) {
        Ok((added_dirs, sync_note)) => {
            super::super::scan::clear_cache();
            let probe_results = probe::probe_matching_plugins(prefix, &new_plugins);
            Ok(InstallOutcome {
                exit_code: 0,
                added_dirs,
                synced_yabridge: true,
                sync_note,
                new_plugins,
                probe_results,
            })
        }
        Err(err) => Ok(InstallOutcome {
            exit_code: 0,
            added_dirs: Vec::new(),
            synced_yabridge: false,
            sync_note: err,
            new_plugins,
            probe_results: Vec::new(),
        }),
    }
}

#[cfg(target_os = "linux")]
fn copy_path_recursive(src: &Path, dst: &Path) -> Result<(), String> {
    if src.is_dir() {
        std::fs::create_dir_all(dst)
            .map_err(|e| format!("Cannot create {}: {e}", dst.display()))?;
        for entry in
            std::fs::read_dir(src).map_err(|e| format!("Cannot read {}: {e}", src.display()))?
        {
            let entry = entry.map_err(|e| format!("Read error: {e}"))?;
            copy_path_recursive(&entry.path(), &dst.join(entry.file_name()))?;
        }
        Ok(())
    } else {
        std::fs::copy(src, dst)
            .map(|_| ())
            .map_err(|e| format!("Cannot copy {} -> {}: {e}", src.display(), dst.display()))
    }
}

#[cfg(not(target_os = "linux"))]
pub(crate) fn install_vst3_bundle(
    _prefix: &Path,
    _bundle: &Path,
    _auto_sync: bool,
) -> Result<InstallOutcome, String> {
    Err("Wine VST installer is only available on Linux".into())
}

#[cfg(target_os = "linux")]
pub(crate) fn launch_winecfg(prefix: &Path, runner: Option<&Path>) -> Result<String, String> {
    if !prefix.is_dir() {
        return Err("Select an existing Wine prefix first".into());
    }
    let mut cmd = wine_command(runner)?;
    configure_wine_env(&mut cmd, prefix);
    cmd.arg("winecfg");
    cmd.spawn()
        .map_err(|e| format!("Failed to launch winecfg: {e}"))?;
    Ok(format!("winecfg launched for {}", prefix.display()))
}

#[cfg(not(target_os = "linux"))]
pub(crate) fn launch_winecfg(_prefix: &Path, _runner: Option<&Path>) -> Result<String, String> {
    Err("winecfg is only available on Linux".into())
}

#[cfg(target_os = "linux")]
pub(crate) fn open_prefix_vst3_dir(prefix: &Path) -> Result<PathBuf, String> {
    if !prefix.is_dir() {
        return Err("Select an existing Wine prefix first".into());
    }
    let dir = prefix.join("drive_c/Program Files/Common Files/VST3");
    std::fs::create_dir_all(&dir).map_err(|e| format!("Cannot create VST3 folder: {e}"))?;
    let mut cmd = host_command("xdg-open")?;
    cmd.arg(&dir);
    cmd.spawn()
        .map_err(|e| format!("Failed to open folder with xdg-open: {e}"))?;
    Ok(dir)
}

#[cfg(not(target_os = "linux"))]
pub(crate) fn open_prefix_vst3_dir(_prefix: &Path) -> Result<PathBuf, String> {
    Err("Opening Wine VST3 folder is only available on Linux".into())
}

#[cfg(target_os = "linux")]
pub(crate) fn run_winetricks(
    prefix: &Path,
    verb: &str,
    runner: Option<&Path>,
) -> Result<String, String> {
    if !prefix.is_dir() {
        return Err("Select an existing Wine prefix first".into());
    }
    let mut cmd = host_command("winetricks")?;
    configure_wine_env(&mut cmd, prefix);
    if let Some(bin) = runner {
        cmd.env("WINE", bin);
    }
    cmd.arg("-q").arg(verb);
    let out = cmd
        .output()
        .map_err(|e| format!("Failed to run winetricks {verb}: {e}"))?;
    if !out.status.success() {
        let detail = summarize_stderr(&out.stderr);
        return Err(format!(
            "winetricks {verb} failed ({}): {detail}",
            out.status
        ));
    }
    Ok(format!("winetricks {verb} installed"))
}

#[cfg(not(target_os = "linux"))]
pub(crate) fn run_winetricks(
    _prefix: &Path,
    _verb: &str,
    _runner: Option<&Path>,
) -> Result<String, String> {
    Err("winetricks is only available on Linux".into())
}

const WEBVIEW2_OFFLINE_URL: &str = "https://msedge.sf.dl.delivery.mp.microsoft.com/filestreamingservice/files/79f5276c-391e-481d-9e0f-50d730ae66a9/MicrosoftEdgeWebView2RuntimeInstallerX64.exe";

#[cfg(target_os = "linux")]
pub(crate) fn install_webview2(prefix: &Path, runner: Option<&Path>) -> Result<String, String> {
    if !prefix.is_dir() {
        return Err("Select an existing Wine prefix first".into());
    }
    let cache_root = std::env::var_os("XDG_CACHE_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| super::prefixes::home_dir().map(|h| h.join(".cache")))
        .ok_or_else(|| "Cannot resolve cache directory for WebView2".to_string())?;
    let cache_dir = cache_root.join("hay-daw/webview2");
    std::fs::create_dir_all(&cache_dir)
        .map_err(|e| format!("Cannot create WebView2 cache dir: {e}"))?;
    let exe = cache_dir.join("MicrosoftEdgeWebView2RuntimeInstallerX64.exe");

    let cached_ok = std::fs::metadata(&exe).is_ok_and(|m| m.len() > 50_000_000);
    if !cached_ok {
        let part = cache_dir.join("MicrosoftEdgeWebView2RuntimeInstallerX64.exe.part");
        let mut dl = host_command("curl")?;
        dl.args(["-fL", "--retry", "3", "-o"])
            .arg(&part)
            .arg(WEBVIEW2_OFFLINE_URL);
        let out = dl
            .output()
            .map_err(|e| format!("Failed to download WebView2 Runtime: {e}"))?;
        if !out.status.success() {
            return Err(format!(
                "WebView2 download failed ({}): {}",
                out.status,
                summarize_stderr(&out.stderr)
            ));
        }
        std::fs::rename(&part, &exe)
            .map_err(|e| format!("Cannot finalize WebView2 installer file: {e}"))?;
    }

    let mut cmd = wine_command(runner)?;
    configure_wine_env(&mut cmd, prefix);
    cmd.arg(&exe).args(["/silent", "/install"]);
    let out = cmd
        .output()
        .map_err(|e| format!("Failed to run WebView2 installer: {e}"))?;
    if !out.status.success() {
        let detail = summarize_stderr(&out.stderr);
        return Err(format!(
            "WebView2 install failed ({}): {detail}",
            out.status
        ));
    }
    Ok("Microsoft Edge WebView2 Runtime installed".into())
}

#[cfg(not(target_os = "linux"))]
pub(crate) fn install_webview2(_prefix: &Path, _runner: Option<&Path>) -> Result<String, String> {
    Err("WebView2 Wine installer is only available on Linux".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_prefix_name_cleans_spaces_and_symbols() {
        assert_eq!(
            sanitize_prefix_name("  Fab Filter / Pro-Q 4  "),
            "Fab-Filter---Pro-Q-4"
        );
        assert_eq!(sanitize_prefix_name("!!!"), "vst-prefix");
        assert_eq!(sanitize_prefix_name("vst_shared-01"), "vst_shared-01");
    }
}
