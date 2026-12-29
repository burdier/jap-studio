//! Portable x64 ZIP. Windows locks the running executable, so a preflighted
//! helper waits for explicit consent AND the process handle before replacing it.
use super::{
    RELEASES, installed,
    package::{Asset, Error},
    parse_version,
};
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    os::windows::{fs::MetadataExt, process::CommandExt},
    path::{Component, Path, PathBuf, Prefix},
    process::{Child, Command, Stdio},
};

pub(super) const FILE: &str = "JapStudio-Windows-x64.zip";
const EXE: &str = "jap-studio.exe";
const POWERSHELL: &str = r"WindowsPowerShell\v1.0\powershell.exe";
const WORKER: &str = include_str!("windows.ps1");
const REPARSE: u32 = 0x400;

fn system(tool: &str) -> Option<PathBuf> {
    let path = PathBuf::from(std::env::var_os("SystemRoot")?)
        .join("System32")
        .join(tool);
    (path.is_absolute() && path.is_file()).then_some(path)
}

fn plain(path: &Path, dir: bool) -> bool {
    path.symlink_metadata().is_ok_and(|m| {
        m.file_attributes() & REPARSE == 0 && if dir { m.is_dir() } else { m.is_file() }
    })
}

fn layout(dir: &Path) -> Option<()> {
    if !matches!(dir.components().next(), Some(Component::Prefix(p)) if matches!(p.kind(), Prefix::Disk(_)))
        || !dir.is_absolute()
        || dir.parent()?.parent().is_none()
        || !dir.ancestors().all(|ancestor| plain(ancestor, true))
        || !["assets", "assets/scripts", "assets/themes"]
            .iter()
            .all(|p| plain(&dir.join(p), true))
        || ![EXE, "LICENSE", "README.md"]
            .iter()
            .all(|p| plain(&dir.join(p), false))
    {
        return None;
    }
    for item in fs::read_dir(dir).ok()? {
        if !matches!(
            item.ok()?.file_name().to_str()?,
            EXE | "assets" | "README.md" | "LICENSE"
        ) {
            return None;
        }
    }
    Some(())
}

pub(super) fn root() -> Option<PathBuf> {
    system(POWERSHELL)?;
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    if exe.file_name()? != EXE {
        return None;
    }
    layout(dir)?;
    Some(dir.to_path_buf())
}

pub(super) struct Prepared {
    stage: PathBuf,
    helper: Option<Child>,
}

impl Drop for Prepared {
    fn drop(&mut self) {
        if self.stage.as_os_str().is_empty() {
            return; // Windows owns the staged files and the backup after consent.
        }
        if let Some(helper) = &mut self.helper {
            // No authorization was sent. The worker cannot have moved the install.
            let _ = helper.kill();
            let _ = helper.wait();
        }
        let _ = fs::remove_dir_all(&self.stage);
    }
}

pub(super) fn prepare(dir: PathBuf, version: &str, asset: &Asset) -> Result<Prepared, Error> {
    if !parse_version(version)
        .zip(parse_version(installed()))
        .is_some_and(|(a, b)| a > b)
        || root().as_ref() != Some(&dir)
    {
        return Err(Error::Layout);
    }
    let stage = dir.parent().ok_or(Error::Layout)?.join(format!(
        ".jap-backup-{}-{:016x}",
        installed(),
        fastrand::u64(..)
    ));
    fs::create_dir(&stage)?;
    let mut prepared = Prepared {
        stage,
        helper: None,
    };
    let archive = prepared.stage.join("package.zip");
    let status = Command::new(system("curl.exe").ok_or(Error::Network)?)
        .creation_flags(0x08000000)
        .args([
            "--disable",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--location",
            "--max-redirs",
            "5",
            "--fail",
            "--silent",
            "--connect-timeout",
            "10",
            "--max-time",
            "300",
            "--max-filesize",
        ])
        .arg(asset.size.to_string())
        .arg("--output")
        .arg(&archive)
        .arg(format!("{RELEASES}/download/v{version}/{FILE}"))
        .status()
        .map_err(|_| Error::Network)?;
    if !status.success() {
        return Err(Error::Network);
    }
    asset.verify(&archive)?;
    prepared.start(&dir, asset)?;
    Ok(prepared)
}

impl Prepared {
    fn start(&mut self, dir: &Path, asset: &Asset) -> Result<(), Error> {
        // The command is a fixed, embedded script. Never interpolate paths,
        // release metadata or project data into PowerShell source.
        let helper = Command::new(system(POWERSHELL).ok_or(Error::Layout)?)
            .creation_flags(0x08000000)
            .args([
                "-NoLogo",
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                WORKER,
            ])
            .current_dir(dir.parent().ok_or(Error::Layout)?)
            .env("JAP_ROOT", dir)
            .env("JAP_STAGE", &self.stage)
            .env("JAP_SHA256", &asset.digest)
            .env("JAP_OWNER", std::process::id().to_string())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        self.helper = Some(helper);
        let output = self
            .helper
            .as_mut()
            .and_then(|p| p.stdout.take())
            .ok_or(Error::Disk)?;
        let mut response = String::new();
        BufReader::new(output).read_line(&mut response)?;
        match response.trim() {
            "READY" => Ok(()),
            "INVALID" => Err(Error::Integrity),
            _ => Err(Error::Disk),
        }
    }

    pub(super) fn activate(&mut self) -> Result<(), Error> {
        let child = self.helper.as_mut().ok_or(Error::Disk)?;
        if child.try_wait()?.is_some() {
            return Err(Error::Disk);
        }
        child
            .stdin
            .take()
            .ok_or(Error::Disk)?
            .write_all(b"APPLY\n")?;
        self.stage.clear();
        Ok(())
    }
}
