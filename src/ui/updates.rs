//! One optional startup query per process. Only a validated version crosses into the UI.
use super::{DawApp, profile};
use gpui::{AppContext, Context};
use std::process::Command;

const KEY: &str = "CHECK_UPDATES";
const FEED: &str = "https://api.github.com/repos/burdier/jap-studio/releases?per_page=10";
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

fn newest(bytes: &[u8]) -> Option<Version> {
    let rows: serde_json::Value = serde_json::from_slice(bytes).ok()?;
    rows.as_array()?
        .iter()
        .filter_map(|row| {
            if row.get("draft")?.as_bool()? || row.get("prerelease")?.as_bool()? {
                return None;
            }
            parse_version(row.get("tag_name")?.as_str()?.strip_prefix('v')?)
        })
        .max()
}

fn fetch() -> Option<Version> {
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
            "524288",
            "--user-agent",
            "JapStudio-UpdateCheck",
            FEED,
        ])
        .output()
        .ok()?;
    if !result.status.success() {
        return None;
    }
    newest(&result.stdout)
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
pub(super) struct Updates {
    pub automatic: bool,
    pub status: Status,
    pub save_error: bool,
    show_banner: bool,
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
        if self.status == Status::Checking || (!manual && !self.automatic) {
            return false;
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
                app.settings.updates.finish(result);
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
        let updates = &mut self.settings.updates;
        cx.open_url(&updates.download_url());
        updates.dismiss();
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_numeric_stable_tags_can_be_offered() {
        let feed = br#"[{"tag_name":"latest","draft":false,"prerelease":false},
          {"tag_name":"v1.9.10","draft":false,"prerelease":false},
          {"tag_name":"v1.10.2","draft":false,"prerelease":false},
          {"tag_name":"v7.0.0","draft":true,"prerelease":false},
          {"tag_name":"v8.0.0","draft":false,"prerelease":true},
          {"tag_name":"v9.0.0/evil","draft":false,"prerelease":false}]"#;
        assert_eq!(newest(feed), Some([1, 10, 2]));
        for raw in ["", "1.2", "0.01.0", "1.2.3-rc1", "1.2.3.4", "1.2.+3"] {
            assert_eq!(parse_version(raw), None);
        }
        assert_eq!(newest(br#"{"message":"rate limited"}"#), None);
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
