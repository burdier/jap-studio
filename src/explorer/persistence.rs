//! Library mappings. Never deletes or modifies files inside libraries.
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

const LIBRARIES_HEADER: &str =
    "# Hay libraries v1: hexadecimal UTF-8, one absolute path per line\n";
const FAVORITES_HEADER: &str =
    "# Hay favorites v1: hexadecimal UTF-8, one absolute path per line\n";

pub fn load(file: &Path) -> Result<Vec<PathBuf>, String> {
    read_hex_paths(
        file,
        "Invalid libraries file",
        "A saved library does not have an absolute path",
    )
}

pub fn save(file: &Path, roots: &[PathBuf]) -> Result<(), String> {
    write_hex_paths(file, LIBRARIES_HEADER, roots, "Library path must be UTF-8")
}

pub fn load_favorites(file: &Path) -> Result<Vec<PathBuf>, String> {
    read_hex_paths(
        file,
        "Invalid favorites file",
        "A saved favorite does not have an absolute path",
    )
}

pub fn save_favorites(file: &Path, favorites: &[PathBuf]) -> Result<(), String> {
    write_hex_paths(
        file,
        FAVORITES_HEADER,
        favorites,
        "Favorite path must be UTF-8",
    )
}

fn read_hex_paths(
    file: &Path,
    invalid_msg: &str,
    relative_msg: &str,
) -> Result<Vec<PathBuf>, String> {
    let text = match fs::read_to_string(file) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error.to_string()),
    };
    let mut paths = Vec::new();
    for line in text
        .lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
    {
        if line.len() % 2 != 0 || !line.is_ascii() {
            return Err(invalid_msg.into());
        }
        let bytes = (0..line.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&line[i..i + 2], 16))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;
        let path = PathBuf::from(String::from_utf8(bytes).map_err(|e| e.to_string())?);
        if !path.is_absolute() {
            return Err(relative_msg.into());
        }
        if !paths.contains(&path) {
            paths.push(path);
        }
    }
    Ok(paths)
}

fn write_hex_paths(
    file: &Path,
    header: &str,
    paths: &[PathBuf],
    utf8_err: &str,
) -> Result<(), String> {
    let mut text = String::from(header);
    for entry in paths {
        let path = entry.to_str().ok_or(utf8_err)?;
        for byte in path.as_bytes() {
            text.push_str(&format!("{byte:02x}"));
        }
        text.push('\n');
    }
    let parent = file.parent().ok_or("Invalid configuration path")?;
    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let temporary = file.with_extension(format!("{}.tmp", std::process::id()));
    let write = || -> std::io::Result<()> {
        let mut output = fs::File::create(&temporary)?;
        output.write_all(text.as_bytes())?;
        output.sync_all()?;
        fs::rename(&temporary, file)
    };
    let result = write().map_err(|e| e.to_string());
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}

pub fn resolve_library(path: PathBuf) -> Result<PathBuf, String> {
    let path = path.canonicalize().map_err(|e| e.to_string())?;
    if !path.is_dir() {
        return Err("Select a folder".into());
    }
    if path.to_str().is_none() {
        return Err("Library path must be UTF-8".into());
    }
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::{load_favorites, save_favorites};
    use std::path::PathBuf;

    #[test]
    fn favorites_round_trip_deduplicates_and_preserves_order() {
        let dir = std::env::temp_dir().join(format!("hay-fav-test-{}", std::process::id()));
        let file = dir.join("favorites");
        let a = dir.join("kick.wav");
        let b = dir.join("chord.mid");
        save_favorites(&file, &[a.clone(), b.clone(), a.clone()]).expect("save");
        let loaded = load_favorites(&file).expect("load");
        assert_eq!(loaded, vec![a, b]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
