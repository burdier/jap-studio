//! File identity checks for audio workers. Keep all filesystem calls out of RT.
use std::{fs, path::Path};
// Refuse to remove a replacement if the target changed during rollback.
// This detects an already completed replacement, not concurrent filesystem races.
pub(super) fn still_owned(path: &Path, original: &fs::Metadata) -> bool {
    let Ok(now) = path.symlink_metadata() else {
        return false;
    };
    if !now.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        now.dev() == original.dev() && now.ino() == original.ino()
    }
    #[cfg(not(unix))]
    {
        matches!((now.created(),original.created()),(Ok(a),Ok(b)) if a==b)
    }
}

pub(super) fn remove_owned(path: &Path, original: &fs::Metadata) {
    if still_owned(path, original) {
        let _ = fs::remove_file(path);
    }
}

#[test]
#[cfg(unix)]
fn cleanup_preserves_replacement() {
    use std::io::Write;
    let path = std::env::temp_dir().join(format!("jap-owned-{}.tmp", std::process::id()));
    let initial = fs::File::create_new(&path).unwrap();
    let id = initial.metadata().unwrap();
    fs::remove_file(&path).unwrap();
    let mut replacement = fs::File::create_new(&path).unwrap();
    replacement.write_all(b"keep me").unwrap();
    remove_owned(&path, &id);
    assert_eq!(fs::read(&path).unwrap(), b"keep me");
    remove_owned(&path, &replacement.metadata().unwrap());
    assert!(!path.exists());
}
