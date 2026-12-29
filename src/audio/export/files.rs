//! Temporary files at the destination; non-overwriting commit and cleanup of failed batches.
use crate::audio::file_identity::{remove_owned, still_owned};
use std::{
    fs::{self, File, OpenOptions},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

pub(super) struct Batch {
    staged: Vec<(PathBuf, PathBuf, fs::Metadata)>,
    published: Vec<PathBuf>,
    committed: bool,
}

impl Batch {
    pub fn new() -> Self {
        Self {
            staged: Vec::new(),
            published: Vec::new(),
            committed: false,
        }
    }

    pub fn create(&mut self, path: &Path) -> Result<File, String> {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        if self.staged.iter().any(|(_, dest, _)| dest == path) {
            return Err(format!("Duplicate export target: {}", path.display()));
        }
        if match path.symlink_metadata() {
            Ok(_) => true,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => false,
            Err(e) => return Err(format!("{}: {e}", path.display())),
        } {
            return Err(format!(
                "{} already exists; choose another name or folder",
                path.display()
            ));
        }
        let parent = path.parent().ok_or("Destination has no parent folder")?;
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        let temp = parent.join(format!(
            ".hay-export-{}-{}.part",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let file = OpenOptions::new()
            .write(true)
            .read(true)
            .create_new(true)
            .open(&temp)
            .map_err(|e| e.to_string())?;
        let identity = file.metadata().map_err(|e| e.to_string())?;
        self.staged.push((temp, path.into(), identity));
        Ok(file)
    }

    pub fn commit(mut self) -> Result<Vec<PathBuf>, String> {
        for (temp, final_path, identity) in &self.staged {
            if !still_owned(temp, identity)
                || temp.metadata().map_err(|e| e.to_string())?.len() == 0
            {
                return Err(format!(
                    "Missing, replaced or empty audio for {}",
                    final_path.display()
                ));
            }
            // Same filesystem, avoiding any TOCTOU window that could overwrite another file.
            fs::hard_link(temp, final_path)
                .map_err(|e| format!("{}: {e}", final_path.display()))?;
            self.published.push(final_path.clone());
            if !still_owned(final_path, identity) {
                return Err(format!("Unexpected file at {}", final_path.display()));
            }
        }
        self.committed = true;
        Ok(self.published.clone())
    }
}

impl Drop for Batch {
    fn drop(&mut self) {
        for (i, (temp, path, identity)) in self.staged.iter().enumerate() {
            if !self.committed && i < self.published.len() {
                remove_owned(path, identity);
            }
            remove_owned(temp, identity);
        }
    }
}

pub(super) fn track_name(name: &str) -> String {
    let name: String = name
        .chars()
        .scan(0usize, |bytes, c| {
            *bytes += c.len_utf8();
            (*bytes <= 100).then_some(c)
        })
        .map(|c| {
            if c.is_alphanumeric() || matches!(c, '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect();
    if name.is_empty() {
        "track".into()
    } else {
        name
    }
}
