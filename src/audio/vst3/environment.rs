//! Launcher environment setup before spawning threads (Linux/Wine/X11 only).
#[cfg(not(target_os = "linux"))]
pub(crate) fn configure() -> Result<(), String> {
    Ok(())
}

#[cfg(target_os = "linux")]
use std::{io::Write, os::unix::fs::OpenOptionsExt, path::PathBuf};

/// Call only during startup, before GPUI/CPAL or any worker threads are spawned.
#[cfg(target_os = "linux")]
pub(crate) fn configure() -> Result<(), String> {
    configure_webkit_x11();
    configure_wine_host_env();
    if std::env::var_os("WINELOADER").is_some()
        || on_path("wine")
        || !on_path("distrobox-host-exec")
        || std::fs::symlink_metadata("/run/host/usr/bin/wine").is_err()
    {
        return Ok(());
    }
    let cache = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".cache")))
        .ok_or("Could not find cache directory for the Wine launcher")?
        .join("hay-daw/runtime");
    std::fs::create_dir_all(&cache).map_err(|e| e.to_string())?;
    let path = cache.join("wine-host.sh");
    let temporary = cache.join(format!("wine-host-{}.tmp", std::process::id()));
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o700)
        .open(&temporary)
        .map_err(|e| e.to_string())?;
    let result = file
        .write_all(include_bytes!("../../../scripts/wine-host.sh"))
        .and_then(|_| std::fs::rename(&temporary, &path));
    if result.is_err() {
        let _ = std::fs::remove_file(&temporary);
    }
    result.map_err(|e| e.to_string())?;
    // This point runs before application(), which spawns GPUI threads.
    unsafe {
        std::env::set_var("WINELOADER", path);
        std::env::set_var("YABRIDGE_NO_WATCHDOG", "1");
    }
    Ok(())
}
#[cfg(target_os = "linux")]
fn configure_webkit_x11() {
    // Under Wayland or NVIDIA/hybrid GPUs, WebKitGTK's DMA-BUF renderer fails
    // to allocate GBM buffers in embedded X11 windows (e.g., calfNXT plugins),
    // leaving the editor completely black even though the UI loaded.
    if std::env::var_os("WEBKIT_DISABLE_DMABUF_RENDERER").is_some() {
        return;
    }
    let needs_fix = std::env::var_os("WAYLAND_DISPLAY").is_some()
        || std::env::var_os("__NV_PRIME_RENDER_OFFLOAD").is_some()
        || std::path::Path::new("/proc/driver/nvidia/version").exists();
    if needs_fix {
        // SAFETY: configure() runs in main before creating any threads (GPUI/CPAL/workers).
        unsafe {
            std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
        }
    }
}

#[cfg(target_os = "linux")]
fn configure_wine_host_env() {
    // Pianoteq 9 (JUCE 8 Direct2DHwndContext) stalls createView, burns CPU in
    // wined3d_cs, and renders icons as black boxes on Wine 11 Direct2D;
    // MDRT_DIRECT2D=0 selects JUCE's Software Renderer unless overridden.
    if std::env::var_os("MDRT_DIRECT2D").is_none() {
        // SAFETY: configure() runs in main before creating any threads (GPUI/CPAL/workers).
        unsafe {
            std::env::set_var("MDRT_DIRECT2D", "0");
        }
    }
    // Suppress Wine fixme: stderr storms that stall yabridge's pipe on every repaint.
    if std::env::var_os("WINEDEBUG").is_none() {
        // SAFETY: configure() runs in main before creating any threads (GPUI/CPAL/workers).
        unsafe {
            std::env::set_var("WINEDEBUG", "fixme-all");
        }
    }
    // Embedded Chromium/WebView2 VST3 UIs (e.g. VANIX) abort with 0x00000028 under Wine
    // unless AppContainer/GPU sandboxing is disabled via WebView2's official env override.
    if std::env::var_os("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS").is_none() {
        // SAFETY: configure() runs in main before creating any threads (GPUI/CPAL/workers).
        unsafe {
            std::env::set_var(
                "WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS",
                "--no-sandbox --disable-gpu",
            );
        }
    }
}

#[cfg(target_os = "linux")]
fn on_path(name: &str) -> bool {
    std::env::var_os("PATH")
        .is_some_and(|paths| std::env::split_paths(&paths).any(|dir| dir.join(name).is_file()))
}
