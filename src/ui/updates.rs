//! Stable release discovery and user-initiated updates.
#[cfg(all(
    any(target_os = "linux", target_os = "windows"),
    target_arch = "x86_64"
))]
mod package;
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod portable;
#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
#[path = "updates/windows.rs"]
mod portable;
use super::{DawApp, profile};
use gpui::{AppContext, Context};
use std::process::Command;

const KEY: &str = "CHECK_UPDATES";
const FEED: &str = "https://api.github.com/repos/burdier/jap-studio/releases?per_page=30";
const RELEASES: &str = "https://github.com/burdier/jap-studio/releases";
type Version = [u32; 3];

fn parse_version(s: &str) -> Option<Version> {
    let mut parts = s.split('.');
    let mut version = [0; 3];
    for field in &mut version {
        let part = parts.next()?;
        if (part.len() > 1 && part.starts_with('0')) || !part.bytes().all(|c| c.is_ascii_digit()) {
            return None;
        }
        *field = part.parse().ok()?;
    }
    parts.next().is_none().then_some(version)
}

pub(super) fn installed() -> &'static str {
    option_env!("JAP_RELEASE_VERSION")
        .filter(|s| parse_version(s).is_some())
        .unwrap_or(include_str!("../../VERSION").trim())
}

// A Linux-only hotfix must not prompt Windows or Mac users to install it.
fn package_name() -> Option<&'static str> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "x86_64") => Some("JapStudio-Windows-x64.zip"),
        ("macos", "aarch64") => Some("JapStudio-macOS-AppleSilicon.zip"),
        ("linux", "x86_64") if std::env::var_os("FLATPAK_ID").is_some() => {
            Some("jap-studio-x86_64.flatpak")
        }
        ("linux", "x86_64") => Some("JapStudio-Linux-x86_64.tar.xz"),
        _ => None,
    }
}

fn newest(bytes: &[u8], package: &str) -> Option<(Version, serde_json::Value)> {
    let rows: serde_json::Value = serde_json::from_slice(bytes).ok()?;
    rows.as_array()?
        .iter()
        .filter_map(|row| {
            if row.get("draft")?.as_bool()?
                || row.get("prerelease")?.as_bool()?
                || !row.get("assets")?.as_array()?.iter().any(|a| {
                    a["name"] == package
                        && a["state"] == "uploaded"
                        && a["size"].as_u64().is_some_and(|s| s > 0)
                })
            {
                return None;
            }
            Some((
                parse_version(row.get("tag_name")?.as_str()?.strip_prefix('v')?)?,
                row,
            ))
        })
        .max_by_key(|(v, _)| *v)
        .map(|(v, row)| (v, row.clone()))
}

fn fetch() -> Option<(Version, Install)> {
    #[cfg(target_os = "windows")]
    let mut curl = {
        use std::os::windows::process::CommandExt;
        let mut cmd = Command::new(
            std::path::PathBuf::from(std::env::var_os("SystemRoot")?)
                .join("System32")
                .join("curl.exe"),
        );
        cmd.creation_flags(0x08000000); // CREATE_NO_WINDOW
        cmd
    };
    #[cfg(not(target_os = "windows"))]
    let mut curl = Command::new("/usr/bin/curl");
    let result = curl
        .args([
            "--disable",
            "--proto",
            "=https",
            "--fail",
            "--silent",
            "--max-time",
            "8",
            "--connect-timeout",
            "4",
            "--max-filesize",
            "2097152",
            "--user-agent",
            "JapStudio-UpdateCheck",
            FEED,
        ])
        .output()
        .ok()?;
    if !result.status.success() {
        return None;
    }
    let (version, _row) = newest(&result.stdout, package_name()?)?;
    #[cfg(all(
        any(target_os = "linux", target_os = "windows"),
        target_arch = "x86_64"
    ))]
    if let Some((dir, asset)) = portable::root().zip(package::Asset::from_feed(&_row)) {
        return Some((version, Install::Offer(dir, asset)));
    }
    Some((version, Install::Browser))
}

#[derive(Default, PartialEq, Debug)]
pub(super) enum Status {
    #[default]
    Idle,
    Checking,
    Current,
    Available(String),
    Unreachable,
}

#[derive(Default)]
enum Install {
    #[default]
    Browser,
    #[cfg(all(
        any(target_os = "linux", target_os = "windows"),
        target_arch = "x86_64"
    ))]
    Offer(std::path::PathBuf, package::Asset),
    Downloading,
    #[cfg(all(
        any(target_os = "linux", target_os = "windows"),
        target_arch = "x86_64"
    ))]
    Ready(portable::Prepared),
}

#[derive(Default)]
pub(super) struct Updates {
    pub automatic: bool,
    pub status: Status,
    pub save_error: bool,
    show_banner: bool,
    install: Install,
    pub error: Option<&'static str>,
}

impl Updates {
    pub fn load() -> Self {
        Self::from_profile(&profile::load().unwrap_or_default())
    }

    fn from_profile(content: &str) -> Self {
        Self {
            automatic: !content.lines().any(|s| s.trim() == "CHECK_UPDATES=0"),
            ..Self::default()
        }
    }

    fn begin(&mut self, manual: bool) -> bool {
        if !self.can_check() || (!manual && !self.automatic) {
            return false;
        }
        self.install = Install::Browser;
        self.error = None;
        #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
        if !manual && std::env::var_os("JAP_UPDATE_RESTORED").is_some() {
            self.error = Some("updates.restored");
        }
        self.status = Status::Checking;
        self.show_banner = !manual;
        true
    }

    fn finish(&mut self, latest: Option<Version>) {
        self.status = match latest.zip(parse_version(installed())) {
            Some((v, current)) if v > current => {
                let [major, minor, patch] = v;
                Status::Available(format!("{major}.{minor}.{patch}"))
            }
            Some(_) => Status::Current,
            None => Status::Unreachable,
        };
    }

    pub fn banner(&self) -> Option<&str> {
        match &self.status {
            Status::Available(v) if self.automatic && self.show_banner => Some(v),
            _ => None,
        }
    }

    pub fn can_check(&self) -> bool {
        if self.status == Status::Checking || matches!(self.install, Install::Downloading) {
            return false;
        }
        #[cfg(all(
            any(target_os = "linux", target_os = "windows"),
            target_arch = "x86_64"
        ))]
        if matches!(self.install, Install::Ready(_)) {
            return false;
        }
        true
    }

    pub fn action(&self) -> &'static str {
        match self.install {
            Install::Browser => "updates.download",
            Install::Downloading => "updates.downloading",
            #[cfg(all(
                any(target_os = "linux", target_os = "windows"),
                target_arch = "x86_64"
            ))]
            Install::Offer(..) => "updates.install",
            #[cfg(all(
                any(target_os = "linux", target_os = "windows"),
                target_arch = "x86_64"
            ))]
            Install::Ready(_) => "updates.restart",
        }
    }

    pub fn downloading(&self) -> bool {
        matches!(self.install, Install::Downloading)
    }

    pub fn dismiss(&mut self) {
        self.show_banner = false;
    }

    pub fn download_url(&self) -> String {
        match &self.status {
            Status::Available(version) => format!("{RELEASES}/tag/v{version}"),
            _ => RELEASES.into(),
        }
    }
}

impl DawApp {
    pub(super) fn check_updates(&mut self, manual: bool, cx: &mut Context<Self>) {
        if !self.settings.updates.begin(manual) {
            return;
        }
        let job = cx.background_spawn(async { fetch() });
        cx.spawn(async move |this, cx| {
            let result = job.await;
            let _ = this.update(cx, |app, cx| {
                let updates = &mut app.settings.updates;
                let latest = result.map(|(version, install)| {
                    updates.install = install;
                    version
                });
                updates.finish(latest);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn set_update_checks(&mut self, enabled: bool, cx: &mut Context<Self>) {
        let updates = &mut self.settings.updates;
        updates.save_error = profile::save_values(&[(KEY, u8::from(enabled).to_string())]).is_err();
        if !updates.save_error {
            updates.automatic = enabled;
            updates.dismiss();
        }
        cx.notify();
    }

    pub(super) fn open_update(&mut self, cx: &mut Context<Self>) {
        if matches!(self.settings.updates.install, Install::Browser) {
            self.open_download_page(cx);
            return;
        }
        #[cfg(all(
            any(target_os = "linux", target_os = "windows"),
            target_arch = "x86_64"
        ))]
        self.install_portable(cx);
    }

    pub(super) fn open_download_page(&mut self, cx: &mut Context<Self>) {
        let updates = &mut self.settings.updates;
        cx.open_url(&updates.download_url());
        updates.dismiss();
        cx.notify();
    }
}

#[cfg(all(
    any(target_os = "linux", target_os = "windows"),
    target_arch = "x86_64"
))]
impl DawApp {
    fn install_portable(&mut self, cx: &mut Context<Self>) {
        let u = &mut self.settings.updates;
        let Status::Available(version) = &u.status else {
            return;
        };
        u.error = None;
        if matches!(u.install, Install::Ready(_)) {
            if let Some(reason) = self.update_restart_blocker() {
                self.settings.updates.error = Some(reason);
            } else if let Install::Ready(prepared) = &mut self.settings.updates.install {
                match prepared.activate() {
                    #[cfg(target_os = "linux")]
                    Ok(exe) => {
                        cx.set_restart_path(exe);
                        cx.restart();
                        return;
                    }
                    #[cfg(target_os = "windows")]
                    Ok(()) => {
                        cx.quit();
                        return;
                    }
                    Err(_) => {
                        self.settings.updates.error = Some("updates.disk");
                        #[cfg(target_os = "windows")]
                        {
                            self.settings.updates.install = Install::Browser;
                        }
                    }
                }
            }
        } else if matches!(u.install, Install::Offer(..)) {
            let version = version.clone();
            let Install::Offer(path, asset) =
                std::mem::replace(&mut u.install, Install::Downloading)
            else {
                return;
            };
            let job = cx.background_spawn(async move {
                let result = portable::prepare(path.clone(), &version, &asset);
                (path, asset, result)
            });
            cx.spawn(async move |this, cx| {
                let (dir, asset, result) = job.await;
                let _ = this.update(cx, |app, cx| {
                    let u = &mut app.settings.updates;
                    u.install = match result {
                        Ok(prepared) => Install::Ready(prepared),
                        Err(error) => {
                            u.error = Some(match error {
                                package::Error::Network => "updates.network",
                                package::Error::Integrity => "updates.integrity",
                                package::Error::Layout | package::Error::Disk => "updates.disk",
                            });
                            Install::Offer(dir, asset)
                        }
                    };
                    cx.notify();
                });
            })
            .detach();
        }
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_numeric_stable_tags_can_be_offered() {
        let mut rows = Vec::new();
        for tag in [
            "latest",
            "v1.9.10",
            "v1.10.2",
            "v7.0.0",
            "v8.0.0",
            "v9.0.0/evil",
        ] {
            rows.push(serde_json::json!({
                "tag_name": tag, "draft": tag == "v7.0.0", "prerelease": tag == "v8.0.0",
                "assets": [{"name":"mac.zip","size":123,"state":"uploaded"}]
            }));
        }
        rows.push(serde_json::json!({
            "tag_name": "v1.10.3", "draft": false, "prerelease": false,
            "assets": [{"name":"linux.tar.xz","size":123,"state":"uploaded"},
                       {"name":"mac.zip","size":0,"state":"starter"}]
        }));
        let feed = serde_json::to_vec(&rows).unwrap();
        assert_eq!(newest(&feed, "mac.zip").map(|v| v.0), Some([1, 10, 2]));
        assert_eq!(newest(&feed, "linux.tar.xz").map(|v| v.0), Some([1, 10, 3]));
        assert!(newest(&feed, "unknown").is_none());
        for raw in ["", "1.2", "0.01.0", "1.2.3-rc1", "1.2.3.4", "1.2.+3"] {
            assert_eq!(parse_version(raw), None);
        }
        assert_eq!(newest(br#"{"message":"rate limited"}"#, "mac.zip"), None);
    }

    #[test]
    fn later_is_session_only_and_disabled_still_allows_manual_check() {
        let mut u = Updates::from_profile("LANGUAGE=es");
        let future = Some([999, 1, 2]);
        assert!(u.begin(false));
        assert!(!u.begin(true));
        u.finish(future);
        assert_eq!(u.banner(), Some("999.1.2"));
        assert_eq!(u.download_url(), format!("{RELEASES}/tag/v999.1.2"));
        u.dismiss();
        assert!(u.banner().is_none());
        assert!(u.begin(false));
        u.finish(future);
        assert!(u.banner().is_some());
        let mut off = Updates::from_profile("LANGUAGE=en\nCHECK_UPDATES=0\n");
        assert!(!off.begin(false));
        assert!(off.begin(true));
        off.finish(future);
        assert!(off.banner().is_none());
        assert_eq!(off.status, Status::Available("999.1.2".into()));
    }

    #[test]
    fn equal_older_offline_and_opt_out_during_request_are_quiet() {
        let mut u = Updates::from_profile("");
        for v in [parse_version(installed()), Some([0, 0, 0]), None] {
            assert!(u.begin(false));
            u.finish(v);
            assert!(u.banner().is_none());
        }
        assert_eq!(u.status, Status::Unreachable);
        assert!(u.begin(false));
        u.automatic = false;
        u.finish(Some([999, 0, 0]));
        assert!(u.banner().is_none());
    }
}
