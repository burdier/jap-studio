//! Content-addressed transfer and local asset resolution.
use super::*;
pub(super) fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for b in bytes {
        hash ^= u64::from(*b);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

fn sanitize_asset_filename(raw: &str) -> String {
    let base = raw
        .rsplit(['/', '\\'])
        .next()
        .filter(|n| !n.is_empty())
        .unwrap_or("sample.wav");
    let clean: String = base
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | ' ') {
                c
            } else {
                '_'
            }
        })
        .take(96)
        .collect();
    let clean = clean.trim_matches('.');
    if clean.is_empty() {
        "sample.wav".into()
    } else {
        clean.into()
    }
}

/// Rewrites all snapshot audio paths to portable content-addressed keys
/// (`p2p-asset://<hash>/<name>`) to avoid path issues across machines.
pub(super) fn canonicalize_snapshot_assets(
    snapshot: &mut Snapshot,
    root: &Path,
    asset_paths: &mut HashMap<String, PathBuf>,
    path_to_asset: &mut HashMap<PathBuf, String>,
    sent: &mut HashSet<String>,
    force_send_all: bool,
) -> Result<Vec<SharedAsset>, String> {
    let mut assets = Vec::new();
    let mut queued = HashSet::new();
    let sources = snapshot
        .audio
        .iter_mut()
        .map(|clip| &mut clip.source)
        .chain(snapshot.samplers.iter_mut().map(|s| &mut s.source))
        .chain(snapshot.frozen_tracks.iter_mut().map(|s| &mut s.wav_path))
        .chain(
            snapshot
                .drums
                .kit
                .pieces
                .iter_mut()
                .flat_map(|piece| piece.layers.iter_mut().map(|layer| &mut layer.source)),
        );

    for source in sources {
        if source.is_empty() {
            continue;
        }
        let (key, local_path, cached_bytes) = if source.starts_with("p2p-asset://") {
            let key = source.clone();
            let Some(path) = asset_paths.get(&key).cloned() else {
                continue;
            };
            (key, path, None)
        } else {
            let path = root.join(source.as_str());
            let canonical = std::fs::canonicalize(&path).unwrap_or(path);
            if let Some(existing_key) = path_to_asset.get(&canonical).cloned() {
                *source = existing_key.clone();
                (existing_key, canonical, None)
            } else {
                let Ok(meta) = std::fs::metadata(&canonical) else {
                    continue;
                };
                if !meta.is_file() {
                    continue;
                }
                if meta.len() as usize > MAX_ASSET_BYTES {
                    return Err(format!(
                        "Audio {} exceeds 32 MiB for P2P transfer",
                        canonical
                            .file_name()
                            .unwrap_or(canonical.as_os_str())
                            .to_string_lossy()
                    ));
                }
                let bytes = std::fs::read(&canonical)
                    .map_err(|e| format!("Could not read audio {}: {e}", canonical.display()))?;
                let hash = fnv1a_64(&bytes);
                let clean = sanitize_asset_filename(source);
                let key = format!("p2p-asset://{hash:016x}/{clean}");
                asset_paths.insert(key.clone(), canonical.clone());
                asset_paths.insert(format!("name:{clean}"), canonical.clone());
                path_to_asset.insert(canonical.clone(), key.clone());
                *source = key.clone();
                (key, canonical, Some(bytes))
            }
        };

        let should_send = (force_send_all || !sent.contains(&key)) && queued.insert(key.clone());
        if should_send {
            let bytes = match cached_bytes {
                Some(b) => b,
                None => {
                    let meta = std::fs::metadata(&local_path).map_err(|e| {
                        format!("Could not read audio {}: {e}", local_path.display())
                    })?;
                    if meta.len() as usize > MAX_ASSET_BYTES {
                        return Err("An audio file exceeds 32 MiB for P2P transfer".into());
                    }
                    std::fs::read(&local_path).map_err(|e| {
                        format!("Could not read audio {}: {e}", local_path.display())
                    })?
                }
            };
            sent.insert(key.clone());
            assets.push(SharedAsset { key, bytes });
        }
    }
    Ok(assets)
}

pub(super) fn store_received_asset(
    origin: u64,
    asset: &SharedAsset,
    asset_paths: &mut HashMap<String, PathBuf>,
    path_to_asset: &mut HashMap<PathBuf, String>,
) -> Result<(String, PathBuf), String> {
    let clean_name = sanitize_asset_filename(&asset.key);
    let hash = fnv1a_64(&asset.bytes);

    let dir = dirs::cache_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join(format!("jap-studio/collab/{origin:016x}"));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let target = dir.join(format!("{hash:016x}_{clean_name}"));

    let needs_write = std::fs::metadata(&target)
        .map(|m| m.len() as usize != asset.bytes.len())
        .unwrap_or(true);
    if needs_write {
        let tmp = target.with_extension(format!("tmp.{}", std::process::id()));
        std::fs::write(&tmp, &asset.bytes).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, &target).map_err(|e| e.to_string())?;
    }

    let canonical = std::fs::canonicalize(&target).unwrap_or(target);
    asset_paths.insert(asset.key.clone(), canonical.clone());
    asset_paths.insert(format!("name:{clean_name}"), canonical.clone());
    path_to_asset.insert(canonical.clone(), asset.key.clone());
    Ok((clean_name, canonical))
}
