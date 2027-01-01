//! Explicit user action only. No project strings become commands or arguments.
use super::DawApp;
use gpui::{AppContext, Context};
use std::{io, process::Command};

impl DawApp {
    pub(in crate::ui) fn open_hardware_settings(&mut self, cx: &mut Context<Self>) {
        let audio = &self.settings.audio;
        let output = audio
            .inventory
            .selected(&audio.draft, false)
            .map(|d| d.name.clone())
            .or_else(|| audio.draft.output.clone())
            .unwrap_or_default();
        self.settings.audio.measured_output = None;
        let work = cx.background_spawn(async move { launch(&output) });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok(vendor) => this.audio_message(
                        true,
                        this.tr(if vendor {
                            "audio.vendor_open"
                        } else {
                            "audio.system_open"
                        })
                        .into(),
                    ),
                    Err(error) => this
                        .audio_message(false, format!("{} · {error}", this.tr("audio.hardware"))),
                }
                cx.notify();
            });
        })
        .detach();
    }
}

// Do not block GPUI waiting for another application to exit. Reap it off-thread.
fn start(command: &mut Command) -> io::Result<()> {
    let mut child = command.spawn()?;
    std::thread::Builder::new()
        .name("hardware-panel".into())
        .spawn(move || {
            let _ = child.wait();
        })?;
    Ok(())
}

#[cfg(target_os = "linux")]
fn launch(_: &str) -> io::Result<bool> {
    let desktop = std::env::var("XDG_CURRENT_DESKTOP")
        .unwrap_or_default()
        .to_ascii_lowercase();
    let mut choices = [
        ("systemsettings", "kcm_pulseaudio"),
        ("gnome-control-center", "sound"),
        ("pavucontrol", ""),
        ("pwvucontrol", ""),
    ];
    if desktop.contains("gnome") {
        choices.swap(0, 1);
    } else if !desktop.contains("kde") {
        choices.rotate_left(2);
    }
    for (program, arg) in choices {
        let mut command = Command::new(program);
        if !arg.is_empty() {
            command.arg(arg);
        }
        match start(&mut command) {
            Ok(()) => return Ok(false),
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::NotFound,
        "KDE / GNOME / pavucontrol / pwvucontrol",
    ))
}

#[cfg(target_os = "macos")]
fn launch(_: &str) -> io::Result<bool> {
    start(Command::new("/usr/bin/open").args(["-b", "com.apple.audio.AudioMIDISetup"]))?;
    Ok(false)
}

#[cfg(any(target_os = "windows", test))]
fn panel_names(output: &str) -> &'static [&'static str] {
    let name = output.to_ascii_lowercase();
    let has = |word: &str| {
        name.split(|c: char| !c.is_ascii_alphanumeric())
            .any(|part| part == word)
    };
    if has("ssl") || name.contains("solid state logic") {
        &[
            "SSL USB Control Panel",
            "SSL USB Audio Control Panel",
            "SSL ASIO Control Panel",
        ]
    } else if has("focusrite") || has("scarlett") || has("clarett") {
        &[
            "Focusrite Device Settings",
            "Focusrite Control 2",
            "Focusrite Control",
        ]
    } else if has("rme") || has("babyface") || has("fireface") {
        &["Fireface USB Settings", "RME USB Settings"]
    } else {
        &[]
    }
}

#[cfg(target_os = "windows")]
fn launch(output: &str) -> io::Result<bool> {
    use std::{fs, path::PathBuf};
    let root = PathBuf::from(std::env::var_os("SystemRoot").ok_or(io::ErrorKind::NotFound)?);
    let panels = panel_names(output);
    // WASAPI doesn't expose ASIOControlPanel. Only consider exact installer
    // shortcuts from the machine-wide Start menu, never a project-supplied path.
    if !panels.is_empty()
        && let Some(base) = std::env::var_os("ProgramData")
    {
        let programs = PathBuf::from(base).join(r"Microsoft\Windows\Start Menu\Programs");
        let mut folders = vec![programs.clone()];
        if let Ok(entries) = fs::read_dir(&programs) {
            folders.extend(
                entries
                    .flatten()
                    .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
                    .map(|e| e.path()),
            );
        }
        for name in panels {
            let shortcut = format!("{name}.lnk");
            if let Some(path) = folders
                .iter()
                .map(|dir| dir.join(&shortcut))
                .find(|p| p.is_file())
                && start(Command::new(root.join("explorer.exe")).arg(path)).is_ok()
            {
                return Ok(true);
            }
        }
    }
    start(Command::new(root.join("System32").join("control.exe")).arg("mmsys.cpl"))?;
    Ok(false)
}

#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
fn launch(_: &str) -> io::Result<bool> {
    Err(io::ErrorKind::Unsupported.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hardware_panel_matches_device_not_arbitrary_substrings() {
        assert_eq!(
            panel_names("Speakers (SSL 2+ MKII USB)")[0],
            "SSL USB Control Panel"
        );
        assert!(!panel_names("Scarlett 2i2 USB").is_empty());
        assert!(panel_names("WirelessLink Speaker").is_empty());
        assert!(panel_names("Realtek(R) Audio").is_empty());
    }
}
