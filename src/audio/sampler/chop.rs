//! Prepare a map on the UI/worker side. All playback paths use the same SFZ.
use super::SampleAsset;
use elevate::devices::sampler::{END, START, SamplerParams, chop::LIMIT};
use std::{
    fs::{File, OpenOptions},
    io::{Read, Seek, SeekFrom, Write},
    path::Path,
};

/// Search within 3 ms. Keep stereo locked and prefer a quiet crossing in both channels.
pub(crate) fn crossing(data: &[[f32; 2]], rate: u32, target: usize) -> usize {
    if target == 0 || target >= data.len() {
        return target;
    }
    let radius = (rate as usize * 3 / 1000).max(1);
    let lo = target.saturating_sub(radius).max(1);
    let hi = (target + radius).min(data.len() - 1);
    let mut best = (target, f32::INFINITY);
    for i in lo..=hi {
        let prev = data[i - 1];
        let now = data[i];
        if (prev[0] + prev[1]).is_sign_negative() == (now[0] + now[1]).is_sign_negative() {
            continue;
        }
        let score =
            now[0].abs().max(now[1].abs()) + 0.02 * i.abs_diff(target) as f32 / radius as f32;
        if score < best.1 {
            best = (i, score);
        }
    }
    best.0
}
pub(crate) fn bounds(asset: &SampleAsset, p: &SamplerParams) -> Vec<usize> {
    let file = &asset.file;
    let n = file.frames.len();
    let mut edges = Vec::with_capacity(LIMIT + 1);
    let marks = std::iter::once(p.get(START))
        .chain(p.active_cuts().map(|(_, x)| x))
        .chain([p.get(END)]);
    for pct in marks {
        let frame = (n as f64 * pct as f64 / 100.).round() as usize;
        edges.push(frame.min(n));
    }
    if p.chop.is_some_and(|c| c.snap) {
        // Adjacent cuts may be close. Never move one across its neighbours.
        for i in 0..edges.len() {
            let frame = asset
                .snapped_edges
                .iter()
                .find(|(raw, _)| *raw == edges[i])
                .map_or_else(
                    || crossing(&file.frames, file.sample_rate, edges[i]),
                    |&(_, snapped)| snapped,
                );
            if (i == 0 || frame > edges[i - 1]) && (i + 1 == edges.len() || frame < edges[i + 1]) {
                edges[i] = frame;
            }
        }
    }
    edges
}

// Replacing a hit changes the zero crossings on BOTH sides of it. Remember each
// original snap in a RIFF chunk of the derived float WAV. Moving a cut invalidates
// only that entry. Disabling Snap still uses the raw editor positions.
const SNAP_CHUNK: &[u8; 4] = b"jSc1";

pub(crate) fn append_snap_map(
    path: &Path,
    source: &SampleAsset,
    params: &SamplerParams,
) -> Result<(), String> {
    let mut raw = params.clone();
    let Some(chop) = raw.chop.as_mut().filter(|c| c.snap) else {
        return Ok(());
    };
    chop.snap = false;
    let snapped = bounds(source, params);
    let bytes = (snapped.len() * 8) as u32;
    let write = || -> std::io::Result<()> {
        let mut file = OpenOptions::new().write(true).open(path)?;
        let size = file.seek(SeekFrom::End(0))?;
        let riff_size = u32::try_from(size + bytes as u64)
            .map_err(|_| std::io::Error::other("Too large for a WAV with cuts"))?;
        file.write_all(SNAP_CHUNK)?;
        file.write_all(&bytes.to_le_bytes())?;
        for (mark, edge) in bounds(source, &raw).into_iter().zip(snapped) {
            file.write_all(&(mark as u32).to_le_bytes())?;
            file.write_all(&(edge as u32).to_le_bytes())?;
        }
        file.seek(SeekFrom::Start(4))?;
        file.write_all(&riff_size.to_le_bytes())
    };
    write().map_err(|e| e.to_string())
}

pub(super) fn read_snap_map(
    path: &Path,
    file: &crate::audio::AudioFile,
) -> Option<Vec<(usize, usize)>> {
    // Only our writer emits this extension, directly following 44-byte-header
    // float stereo PCM. Bound every read even for a malformed third-party file.
    let size = file.frames.len();
    let offset = 44 + size as u64 * 8;
    let extra = path.metadata().ok()?.len().checked_sub(offset + 8)?;
    if !(16..=((LIMIT + 1) * 8) as u64).contains(&extra) || extra % 8 != 0 {
        return None;
    }
    let mut input = File::open(path).ok()?;
    input.seek(SeekFrom::Start(offset)).ok()?;
    let mut buf = [0u8; 8];
    input.read_exact(&mut buf).ok()?;
    if &buf[..4] != SNAP_CHUNK || buf[4..] != (extra as u32).to_le_bytes() {
        return None;
    }
    let decode = |b: &[u8]| u32::from_le_bytes(b.try_into().unwrap()) as usize;
    let mut map = Vec::with_capacity(extra as usize / 8);
    for _ in 0..extra / 8 {
        input.read_exact(&mut buf).ok()?;
        let (mark, edge) = (decode(&buf[..4]), decode(&buf[4..]));
        if mark > size
            || edge > size
            || mark.abs_diff(edge) > (file.sample_rate as usize * 3 / 1000).max(1)
        {
            return None;
        }
        map.push((mark, edge));
    }
    Some(map)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stereo_crossing_keeps_endpoints_and_stays_bounded() {
        let mut pcm = vec![[0.3; 2]; 4800];
        pcm[340..].fill([-0.1; 2]);
        assert_eq!(crossing(&pcm, 48000, 320), 340);
        assert_eq!(crossing(&pcm, 48000, 900), 900);
        assert_eq!(crossing(&pcm, 48000, 0), 0);
        assert_eq!(crossing(&pcm, 48000, 4800), 4800);
    }
}
