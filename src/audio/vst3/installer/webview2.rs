//! Wine-compatible Microsoft Edge WebView2 Fixed Runtime (109.0.1518.78) installer.
#[cfg(target_os = "linux")]
use super::{configure_wine_env, host_command, summarize_stderr, wine_command};
use std::path::Path;
#[cfg(target_os = "linux")]
use std::path::PathBuf;

#[cfg(target_os = "linux")]
const WEBVIEW2_FIXED109_URL: &str = "https://github.com/westinyang/WebView2RuntimeArchive/releases/download/109.0.1518.78/Microsoft.WebView2.FixedVersionRuntime.109.0.1518.78.x64.cab";
#[cfg(target_os = "linux")]
const WEBVIEW2_FIXED109_DIR: &str = "Microsoft.WebView2.FixedVersionRuntime.109.0.1518.78.x64";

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
    let cab = cache_dir.join("Microsoft.WebView2.FixedVersionRuntime.109.0.1518.78.x64.cab");

    if !std::fs::metadata(&cab).is_ok_and(|m| m.len() > 50_000_000) {
        let part = cache_dir.join("webview2-109.cab.part");
        let mut dl = host_command("curl")?;
        dl.args(["-fL", "--retry", "3", "-o"])
            .arg(&part)
            .arg(WEBVIEW2_FIXED109_URL);
        let out = dl
            .output()
            .map_err(|e| format!("Failed to download WebView2 109 Runtime: {e}"))?;
        if !out.status.success() {
            return Err(format!(
                "WebView2 download failed ({}): {}",
                out.status,
                summarize_stderr(&out.stderr)
            ));
        }
        std::fs::rename(&part, &cab)
            .map_err(|e| format!("Cannot finalize WebView2 archive: {e}"))?;
    }

    let dest_root = prefix.join("drive_c/Program Files/WebView2Fixed");
    let _ = std::fs::remove_dir_all(&dest_root);
    std::fs::create_dir_all(&dest_root)
        .map_err(|e| format!("Cannot create WebView2Fixed folder: {e}"))?;
    extract_cab(&cab, &dest_root)?;

    let win_folder = format!("C:\\Program Files\\WebView2Fixed\\{WEBVIEW2_FIXED109_DIR}");
    for args in [
        &[
            "reg",
            "add",
            "HKCU\\Software\\Wine\\AppDefaults\\msedgewebview2.exe",
            "/v",
            "Version",
            "/t",
            "REG_SZ",
            "/d",
            "win7",
            "/f",
        ][..],
        &[
            "reg",
            "add",
            "HKCU\\Environment",
            "/v",
            "WEBVIEW2_BROWSER_EXECUTABLE_FOLDER",
            "/t",
            "REG_SZ",
            "/d",
            &win_folder,
            "/f",
        ],
        &[
            "reg",
            "add",
            "HKCU\\Environment",
            "/v",
            "WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS",
            "/t",
            "REG_SZ",
            "/d",
            "--no-sandbox --disable-gpu",
            "/f",
        ],
    ] {
        let mut reg = wine_command(runner)?;
        configure_wine_env(&mut reg, prefix);
        reg.args(args);
        let _ = reg.output();
    }
    Ok("WebView2 109 Fixed Runtime installed & configured for Wine".into())
}

#[cfg(target_os = "linux")]
fn extract_cab(cab: &Path, dest: &Path) -> Result<(), String> {
    if let Ok(mut cmd) = host_command("cabextract") {
        let out = cmd
            .arg("-q")
            .arg("-d")
            .arg(dest)
            .arg(cab)
            .output()
            .map_err(|e| format!("cabextract failed: {e}"))?;
        if out.status.success() {
            return Ok(());
        }
    }
    let mut seven = host_command("7z")
        .or_else(|_| host_command("7za"))
        .map_err(|_| "Install `cabextract` or `7z` to unpack WebView2 .cab".to_string())?;
    let out = seven
        .arg("x")
        .arg("-y")
        .arg(format!("-o{}", dest.display()))
        .arg(cab)
        .output()
        .map_err(|e| format!("7z failed: {e}"))?;
    if !out.status.success() {
        return Err(format!("Failed to unpack WebView2 .cab ({})", out.status));
    }
    Ok(())
}

#[cfg(not(target_os = "linux"))]
pub(crate) fn install_webview2(_prefix: &Path, _runner: Option<&Path>) -> Result<String, String> {
    Err("WebView2 Wine installer is only available on Linux".into())
}
