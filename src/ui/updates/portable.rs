//! Only the unpacked, user-owned x86_64 Linux release is replaced in place.
//! Stage on the same filesystem. Never unlink or overwrite the old tree.
use super::package::{Asset, Error};
use super::{RELEASES, installed, parse_version};
use std::{
    ffi::CString,
    fs::{self, File},
    io,
    os::unix::{
        ffi::OsStrExt,
        fs::{DirBuilderExt, MetadataExt, symlink},
    },
    path::{Path, PathBuf},
    process::Command,
};

const PACKAGE: &str = "JapStudio-Linux-x86_64";
pub(super) const FILE: &str = "JapStudio-Linux-x86_64.tar.xz";
const BIN: &str = "jap-studio";

fn private_owner(path: &Path) -> bool {
    path.symlink_metadata().is_ok_and(|m| {
        // SAFETY: geteuid reads the process identity without arguments.
        let uid = unsafe { libc::geteuid() };
        m.is_dir() && uid != 0 && m.uid() == uid && m.mode() & 0o022 == 0
    })
}

fn layout(dir: &Path) -> Result<bool, Error> {
    if !private_owner(dir)
        || !private_owner(&dir.join("assets"))
        || !dir.join("assets/scripts").is_dir()
        || !dir.join("assets/themes").is_dir()
        || !dir.join("LICENSE").is_file()
        || !dir.join("README.md").is_file()
        || !dir.join(BIN).symlink_metadata()?.is_file()
        || dir.join(BIN).metadata()?.mode() & 0o111 == 0
    {
        return Err(Error::Layout);
    }
    let mut alias = false;
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        match entry.file_name().to_str() {
            Some("LICENSE" | "README.md" | "assets" | BIN) => (),
            Some("daw-gpui") if fs::read_link(entry.path())? == Path::new(BIN) => alias = true,
            _ => return Err(Error::Layout),
        }
    }
    Ok(alias)
}

pub(super) fn root() -> Option<PathBuf> {
    if std::env::var_os("FLATPAK_ID").is_some() || Path::new("/.flatpak-info").exists() {
        return None;
    }
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    if exe.file_name()? != BIN || !private_owner(dir.parent()?) {
        return None;
    }
    layout(dir).ok()?;
    Some(dir.to_owned())
}

struct Stage(PathBuf);
impl Drop for Stage {
    fn drop(&mut self) {
        // A successfully exchanged directory is disarmed before cleanup.
        if !self.0.as_os_str().is_empty() {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
}

pub(super) struct Prepared {
    root: PathBuf,
    stage: Stage,
    alias: bool,
}

pub(super) fn prepare(dir: PathBuf, version: &str, asset: &Asset) -> Result<Prepared, Error> {
    if !parse_version(version)
        .zip(parse_version(installed()))
        .is_some_and(|(a, b)| a > b)
        || root().as_ref() != Some(&dir)
    {
        return Err(Error::Layout);
    }
    let alias = layout(&dir)?;
    let path = dir.parent().ok_or(Error::Layout)?.join(format!(
        ".jap-backup-{}-{:016x}",
        installed(),
        fastrand::u64(..)
    ));
    fs::DirBuilder::new().mode(0o700).create(&path)?;
    let stage = Stage(path);
    let archive = stage.0.join("package.tar.xz");
    // Only the pinned repository and numeric stable tag form the URL.
    let status = Command::new("/usr/bin/curl")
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
        .status()?;
    if !status.success() {
        return Err(Error::Network);
    }
    asset.verify(&archive)?;
    let status = Command::new("/usr/bin/tar")
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .current_dir(&stage.0)
        .args([
            "--no-same-owner",
            "--no-same-permissions",
            "--extract",
            "--xz",
            "--file",
            "package.tar.xz",
            PACKAGE,
        ])
        .status()?;
    if !status.success() {
        return Err(Error::Integrity);
    }
    fs::remove_file(&archive)?;
    let new = stage.0.join(PACKAGE);
    if layout(&new)? {
        return Err(Error::Layout);
    }
    if alias {
        symlink(BIN, new.join("daw-gpui"))?
    }
    Ok(Prepared {
        root: dir,
        stage,
        alias,
    })
}

fn exchange(a: &Path, b: &Path) -> io::Result<()> {
    let a = CString::new(a.as_os_str().as_bytes())?;
    let b = CString::new(b.as_os_str().as_bytes())?;
    // SAFETY: both absolute, NUL-terminated names live for the syscall.
    let rc = unsafe {
        libc::renameat2(
            libc::AT_FDCWD,
            a.as_ptr(),
            libc::AT_FDCWD,
            b.as_ptr(),
            libc::RENAME_EXCHANGE,
        )
    };
    if rc == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

impl Prepared {
    pub(super) fn activate(&mut self) -> Result<PathBuf, Error> {
        // Serialize two running copies, then recheck that our executable is still here.
        let dir = File::open(&self.root)?;
        dir.try_lock().map_err(|_| Error::Layout)?;
        if root().as_ref() != Some(&self.root) {
            return Err(Error::Layout);
        }
        self.swap()
    }

    fn swap(&mut self) -> Result<PathBuf, Error> {
        let new = self.stage.0.join(PACKAGE);
        if layout(&self.root)? != self.alias || layout(&new)? != self.alias {
            return Err(Error::Layout);
        }
        let exe = self.root.join(BIN);
        exchange(&self.root, &new)?;
        self.stage.0.clear();
        Ok(exe)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    fn temp() -> Stage {
        let path = std::env::temp_dir().join(format!("jap-test-{:016x}", fastrand::u64(..)));
        fs::DirBuilder::new().mode(0o700).create(&path).unwrap();
        Stage(path)
    }

    fn bundle(dir: &Path, bytes: &[u8]) {
        fs::create_dir_all(dir.join("assets/scripts")).unwrap();
        fs::create_dir_all(dir.join("assets/themes")).unwrap();
        for name in [BIN, "LICENSE", "README.md", "assets/scripts/test.lua"] {
            fs::write(dir.join(name), bytes).unwrap();
        }
        fs::set_permissions(dir.join(BIN), fs::Permissions::from_mode(0o755)).unwrap();
        symlink(BIN, dir.join("daw-gpui")).unwrap();
    }

    #[test]
    fn swap_keeps_launcher_assets_and_previous_version_together() {
        let tmp = temp();
        let root = tmp.0.join("Jap Test");
        let staging = tmp.0.join(".stage");
        let new = staging.join(PACKAGE);
        bundle(&root, b"old");
        bundle(&new, b"new");
        let mut update = Prepared {
            root: root.clone(),
            stage: Stage(staging),
            alias: true,
        };
        fs::write(root.join("unsaved.loro"), b"session").unwrap();
        assert_eq!(update.swap(), Err(Error::Layout));
        assert_eq!(fs::read(root.join("daw-gpui")).unwrap(), b"old");
        fs::rename(root.join("unsaved.loro"), tmp.0.join("unsaved.loro")).unwrap();
        update.swap().unwrap();
        drop(update);
        for file in ["daw-gpui", "assets/scripts/test.lua"] {
            assert_eq!(fs::read(root.join(file)).unwrap(), b"new");
            assert_eq!(fs::read(new.join(file)).unwrap(), b"old");
        }
    }
}
