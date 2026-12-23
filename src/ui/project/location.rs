//! Project paths for launch, Save and Save As.
use std::{
    fs, io,
    path::{Path, PathBuf},
};

fn is_project(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("loro"))
}

/// Keep relative media anchored to the project even after the process changes directory.
/// Leave missing files to the regular Open error handler.
pub(crate) fn startup_project(
    mut args: impl Iterator<Item = std::ffi::OsString>,
) -> Option<PathBuf> {
    let arg = args.next()?;
    let path = PathBuf::from(if arg == "--" { args.next()? } else { arg });
    is_project(&path).then(|| std::path::absolute(&path).unwrap_or(path))
}

pub(super) fn project_file_path(selected: &Path) -> Result<PathBuf, String> {
    if !selected.is_absolute() {
        return Err("Choose an absolute path for the project".into());
    }
    let name = selected
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| !name.trim().is_empty() && !name.starts_with('.'))
        .ok_or("Enter a visible name for the project")?;
    if is_project(selected) {
        return Ok(selected.to_owned());
    }

    let file = selected.with_file_name(format!("{name}.loro"));
    // The picker may have confirmed the original name, but not the name with the appended extension.
    match fs::symlink_metadata(&file) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(file),
        Ok(_) => Err(format!(
            "{} already exists. Select that file explicitly or choose another name",
            file.display()
        )),
        Err(error) => Err(format!("{}: {error}", file.display())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn startup_keeps_project_paths_and_ignores_unrelated_invocations() {
        let path = Path::new("Mis sesiones/Café con swing.LORO");
        let launch = |args: &[&str]| startup_project(args.iter().map(std::ffi::OsString::from));
        assert_eq!(launch(&[]), None);
        assert_eq!(launch(&["--mcp", "song.loro"]), None);
        assert_eq!(launch(&["track.loro.wav"]), None);
        let full = std::path::absolute(path).unwrap();
        assert_eq!(launch(&["--", path.to_str().unwrap()]), Some(full.clone()));
        assert_eq!(
            startup_project([full.clone().into_os_string()].into_iter()),
            Some(full)
        );
    }

    #[test]
    fn keeps_the_selected_directory_and_checks_conflicts_when_adding_loro() {
        let root =
            std::env::temp_dir().join(format!("hay-project-location-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let result = (|| {
            let selected = root.join("My song.loro");
            assert_eq!(project_file_path(&selected)?, selected);
            assert_eq!(project_file_path(&root.join("My song"))?, selected);
            assert_eq!(
                project_file_path(&root.join("My song.v2"))?,
                root.join("My song.v2.loro")
            );
            fs::write(&selected, b"session").unwrap();
            assert!(project_file_path(&root.join("My song")).is_err());
            assert_eq!(project_file_path(&selected)?, selected);
            assert_eq!(fs::read(&selected).unwrap(), b"session");
            Ok::<_, String>(())
        })();
        fs::remove_dir_all(&root).unwrap();
        result.unwrap();
    }
}
