use super::{Directory, Entry, EntryKind, LibraryTree, Row};
use std::path::{Path, PathBuf};

impl LibraryTree {
    pub fn roots(&self) -> &[PathBuf] {
        &self.roots
    }
    pub fn rows(&self) -> &[Row] {
        &self.rows
    }

    pub fn add(&mut self, path: PathBuf) -> bool {
        if self.roots.contains(&path) {
            return false;
        }
        self.roots.push(path.clone());
        self.expanded.insert(path);
        self.rebuild();
        true
    }

    pub fn remove(&mut self, path: &Path) {
        self.roots.retain(|root| root != path);
        self.directories
            .retain(|dir, _| self.roots.iter().any(|root| dir.starts_with(root)));
        self.expanded
            .retain(|dir| self.roots.iter().any(|root| dir.starts_with(root)));
        self.rebuild();
    }

    pub fn toggle(&mut self, path: &Path) {
        if !self.expanded.remove(path) {
            self.expanded.insert(path.to_owned());
        }
        // A second attempt retries reading a folder that was previously unavailable.
        if matches!(self.directories.get(path), Some(Directory::Failed(_))) {
            self.directories.remove(path);
        }
        self.rebuild();
    }

    pub fn refresh(&mut self) {
        // Keep visible rows until their replacement is ready. Collapsed folders stay lazy.
        let visible: std::collections::HashSet<_> = self
            .rows
            .iter()
            .filter(|r| r.expanded)
            .map(|r| r.entry.path.clone())
            .collect();
        self.directories.retain(|path, _| visible.contains(path));
        self.stale = visible;
    }

    /// Reserves missing visible directory reads. The adapter decides how to execute them.
    pub fn pending(&mut self) -> Vec<PathBuf> {
        let paths: std::collections::HashSet<_> = self
            .rows
            .iter()
            .filter(|row| {
                row.expanded
                    && (!self.directories.contains_key(&row.entry.path)
                        || self.stale.contains(&row.entry.path))
            })
            .map(|row| row.entry.path.clone())
            .collect();
        for path in &paths {
            self.stale.remove(path);
            self.directories
                .entry(path.clone())
                .or_insert(Directory::Loading);
        }
        if !paths.is_empty() {
            self.rebuild();
        }
        paths.into_iter().collect()
    }

    pub fn complete(&mut self, path: PathBuf, result: Result<Vec<Entry>, String>) {
        if !self.roots.iter().any(|root| path.starts_with(root)) {
            return;
        }
        self.directories.insert(
            path,
            match result {
                Ok(entries) => Directory::Ready(entries),
                Err(error) => Directory::Failed(error),
            },
        );
        self.rebuild();
    }

    fn rebuild(&mut self) {
        let mut rows = Vec::new();
        // Explicit stack: library depth does not consume the UI thread's call stack.
        let mut pending: Vec<_> = self
            .roots
            .iter()
            .rev()
            .map(|root| (Entry::directory(root.clone()), 0))
            .collect();
        while let Some((entry, depth)) = pending.pop() {
            let expanded =
                entry.kind == EntryKind::Directory && self.expanded.contains(&entry.path);
            let status = if expanded {
                match self.directories.get(&entry.path) {
                    Some(Directory::Loading) => Some("Loading…".into()),
                    Some(Directory::Failed(error)) => Some(format!("Unavailable: {error}")),
                    Some(Directory::Ready(entries)) => {
                        pending.extend(entries.iter().rev().cloned().map(|e| (e, depth + 1)));
                        entries.is_empty().then(|| "Empty".into())
                    }
                    None => None,
                }
            } else {
                None
            };
            rows.push(Row {
                entry,
                depth,
                root: depth == 0,
                expanded,
                status,
            });
        }
        self.rows = rows;
    }
}
