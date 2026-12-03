//! Non-recursive discovery and bounded reading; any error discards the entire candidate.
use super::{Package, PackageDirectories, PackageError, descriptor, fields::Location};
use crate::scripting::sandbox::MAX_SOURCE_BYTES;
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{ErrorKind, Read},
    path::{Path, PathBuf},
    sync::Arc,
};

const MAX_ENTRIES: usize = 1024;
const MAX_PACKAGES: usize = 128;
const MAX_TOTAL_BYTES: usize = 8 * 1024 * 1024;

pub(super) fn load(
    directories: &PackageDirectories,
) -> Result<BTreeMap<String, Arc<Package>>, PackageError> {
    let mut paths = Vec::new();
    scan(&directories.bundled, true, &mut paths)?;
    if let Some(user) = &directories.user {
        scan(user, false, &mut paths)?;
    }
    paths.sort();
    let mut packages: BTreeMap<String, Arc<Package>> = BTreeMap::new();
    let mut total = 0;
    for (path, bundled) in paths {
        let source = read(&path)?;
        total += source.len();
        if total > MAX_TOTAL_BYTES {
            return Err(PackageError::load(&path, "Total source size exceeds 8 MiB"));
        }
        let descriptor = descriptor::read(&source, &path, bundled)?;
        if let Some(previous) = packages.get(&descriptor.id) {
            return Err(Location {
                path: &path,
                id: Some(descriptor.id.clone()),
            }
            .error(
                "id",
                format!(
                    "Duplicate ID; already declared in {}",
                    previous.path.display()
                ),
            ));
        }
        packages.insert(
            descriptor.id.clone(),
            Arc::new(Package {
                path,
                source,
                descriptor,
            }),
        );
    }
    Ok(packages)
}

fn scan(
    directory: &Path,
    bundled: bool,
    paths: &mut Vec<(PathBuf, bool)>,
) -> Result<(), PackageError> {
    let metadata = match fs::symlink_metadata(directory) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(PackageError::load(directory, error)),
    };
    if !metadata.is_dir() {
        return Err(PackageError::load(
            directory,
            "Expected a directory without symlinks",
        ));
    }
    let entries = fs::read_dir(directory).map_err(|e| PackageError::load(directory, e))?;
    for (index, entry) in entries.enumerate() {
        if index == MAX_ENTRIES {
            return Err(PackageError::load(
                directory,
                "Directory exceeds 1024 entries",
            ));
        }
        let entry = entry.map_err(|e| PackageError::load(directory, e))?;
        let path = entry.path();
        let kind = entry
            .file_type()
            .map_err(|e| PackageError::load(&path, e))?;
        if !kind.is_file() || path.extension().is_none_or(|extension| extension != "lua") {
            continue;
        }
        paths.push((path, bundled));
    }
    // Stable ordering even when the error is the package count limit.
    paths.sort();
    if paths.len() > MAX_PACKAGES {
        return Err(PackageError::load(
            &paths[MAX_PACKAGES].0,
            "Load exceeds 128 packages",
        ));
    }
    Ok(())
}

fn read(path: &Path) -> Result<String, PackageError> {
    let metadata = fs::symlink_metadata(path).map_err(|e| PackageError::load(path, e))?;
    if !metadata.is_file() {
        return Err(PackageError::load(
            path,
            "Expected a regular file without symlinks",
        ));
    }
    if metadata.len() > MAX_SOURCE_BYTES as u64 {
        return Err(PackageError::load(path, "Package exceeds 256 KiB"));
    }
    let file = File::open(path).map_err(|e| PackageError::load(path, e))?;
    let mut bytes = Vec::new();
    file.take(MAX_SOURCE_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| PackageError::load(path, e))?;
    if bytes.len() > MAX_SOURCE_BYTES {
        return Err(PackageError::load(path, "Package exceeds 256 KiB"));
    }
    String::from_utf8(bytes).map_err(|e| PackageError::load(path, e))
}
