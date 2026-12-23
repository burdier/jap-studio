//! Single-level directory read; the adapter runs it on its worker.
use super::{Entry, EntryKind};
use std::path::Path;

/// Single level only. Does not follow symlinked directories: avoids cycles and accidental recursive walks.
pub fn read_directory(path: &Path) -> Result<Vec<Entry>, String> {
    if crate::paths::excluded_from_library(path) {
        return Ok(Vec::new());
    }
    let mut entries = Vec::new();
    for item in std::fs::read_dir(path).map_err(|e| e.to_string())? {
        let item = item.map_err(|e| e.to_string())?;
        let name = item.file_name().to_string_lossy().into_owned();
        if name.starts_with('.')
            || name == "__MACOSX"
            || name.eq_ignore_ascii_case("$RECYCLE.BIN")
            || name.eq_ignore_ascii_case("System Volume Information")
        {
            continue;
        }
        let path = item.path();
        let kind = if item.file_type().map_err(|e| e.to_string())?.is_dir() {
            if crate::paths::excluded_from_library(&path) {
                continue;
            }
            EntryKind::Directory
        } else {
            EntryKind::for_file(&path)
        };
        if kind == EntryKind::Other {
            continue;
        }
        entries.push(Entry { path, name, kind });
    }
    entries.sort_by_cached_key(|e| {
        (
            e.kind != EntryKind::Directory,
            e.name.to_lowercase(),
            e.path.clone(),
        )
    });
    Ok(entries)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::explorer::LibraryTree;
    use std::fs;

    #[test]
    fn browsing_ignores_metadata_and_never_modifies_files() {
        let dir = std::env::temp_dir().join(format!("jap-media-list-{}", std::process::id()));
        fs::create_dir_all(dir.join("Beats")).unwrap();
        for folder in [".cache", "__MACOSX", "$RECYCLE.BIN"] {
            fs::create_dir_all(dir.join(folder)).unwrap();
        }
        for file in [
            "notes.txt",
            "Icon.png",
            "._hit.wav",
            ".test.mid",
            "render.wav.tmp",
            "Beat.WAV",
            "song.mid",
            "drumkit.xml",
            "score.ly",
        ] {
            fs::write(dir.join(file), []).unwrap();
        }
        let rows = read_directory(&dir).unwrap();
        assert_eq!(
            rows.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(),
            ["Beats", "Beat.WAV", "drumkit.xml", "score.ly", "song.mid"]
        );
        assert!(dir.join(".test.mid").is_file());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn refresh_keeps_expansion_and_rows_during_background_reads() {
        let mut tree = LibraryTree::default();
        let root = std::env::temp_dir().join("jap-test-library");
        let folder = root.join("Beats");
        tree.add(root.clone());
        tree.pending();
        tree.complete(root.clone(), Ok(vec![Entry::directory(folder.clone())]));
        tree.toggle(&folder);
        tree.pending();
        tree.complete(
            folder.clone(),
            Ok(vec![Entry::directory(folder.join("Sub"))]),
        );
        tree.refresh();
        assert_eq!(tree.pending().len(), 2);
        assert_eq!(tree.rows().len(), 3);
        assert!(tree.pending().is_empty());
        tree.complete(root.clone(), Ok(vec![Entry::directory(folder.clone())]));
        assert!(tree.rows()[1].expanded);
        assert_eq!(tree.rows().len(), 3);
        tree.complete(folder, Ok(vec![]));
        assert_eq!(tree.rows().len(), 2);
        tree.toggle(&root);
        tree.refresh();
        assert!(tree.pending().is_empty());
    }
}
