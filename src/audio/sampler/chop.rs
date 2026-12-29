//! Prepare a map on the UI/worker side. All playback paths use the same SFZ.
use super::SampleAsset;
use elevate::devices::sampler::{
    END, START, SamplerParams,
    chop::{LIMIT, Page},
};
use std::{
    fs::{File, OpenOptions},
    io::{Read, Seek, SeekFrom, Write},
    path::Path,
};

/// Search within 3 ms in the left channel. Both channels share the chosen edge.
fn crossing(data: &[[f32; 2]], rate: u32, target: usize) -> usize {
    if target == 0 || target >= data.len() {
        return target;
    }
    let radius = (rate as usize * 3 / 1000).max(1);
    let lo = target.saturating_sub(radius).max(1);
    let hi = (target + radius).min(data.len() - 1);
    (lo..=hi)
        .filter(|&i| {
            let now = data[i][0];
            now == 0. || now.is_sign_negative() != data[i - 1][0].is_sign_negative()
        })
        .min_by_key(|&i| i.abs_diff(target))
        .unwrap_or(target)
}

/// Older sessions chose a quiet stereo sum crossing. Keep their timing.
fn legacy_crossing(data: &[[f32; 2]], rate: u32, target: usize) -> usize {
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
    let (start, end) = p.play_window();
    let marks = std::iter::once(start)
        .chain(p.active_cuts().map(|(_, x)| x))
        .chain([end]);
    for pct in marks {
        let frame = (n as f64 * pct as f64 / 100.).round() as usize;
        edges.push(frame.min(n));
    }
    // A valid percentage range can round to the same frame in a tiny hit.
    // Preserve at least one frame and keep any inner marks in source order.
    let last = edges.len() - 1;
    if n > 0 && edges[0] == edges[last] {
        edges[0] = edges[0].min(n - 1);
        edges[last] = edges[0] + 1;
    }
    if let Some(c) = p.chop.as_ref().filter(|c| c.snap) {
        let snap = if c.legacy_snap {
            legacy_crossing
        } else {
            crossing
        };
        // Adjacent cuts may be close. Never move one across its neighbours.
        for i in 0..edges.len() {
            let frame = asset
                .snapped_edges
                .iter()
                .find(|(raw, _)| *raw == edges[i])
                .map_or_else(
                    || snap(&file.frames, file.sample_rate, edges[i]),
                    |&(_, snapped)| snapped,
                );
            if (i == 0 || frame > edges[i - 1]) && (i + 1 == edges.len() || frame < edges[i + 1]) {
                edges[i] = frame;
            }
        }
    }
    edges
}

/// Both the region and loop here use inclusive SFZ frame indices.
pub(super) fn loop_bounds(
    asset: &SampleAsset,
    p: &SamplerParams,
    start: usize,
    end: usize,
) -> (usize, usize) {
    let file = &asset.file;
    let (left, right) = p.loop_window();
    let raw = |pct: f32| (pct as f64 / 100. * file.frames.len() as f64) as usize;
    let a = raw(left).clamp(start, end);
    let b = raw(right).clamp((a + 1).min(end), end);
    if !p.looped
        || !p
            .chop
            .as_ref()
            .is_some_and(|c| c.page == Page::Classic && c.snap && !c.legacy_snap)
    {
        return (a, b);
    }
    let snap = |i| crossing(&file.frames, file.sample_rate, i).clamp(start, end);
    let left = if a == start { a } else { snap(a) };
    let right = if b == end { b } else { snap(b) };
    if left < right { (left, right) } else { (a, b) }
}

/// Run on the loading worker. Rank onsets before thresholding so sensitivity
/// changes never shift the positions of already-detected transients.
pub(crate) fn transient_cuts(asset: &SampleAsset, p: &SamplerParams) -> Vec<f32> {
    let Some(c) = p.slices() else { return vec![] };
    let data = &asset.file.frames;
    let rate = asset.file.sample_rate.max(1) as f32;
    let frame = |pct: f32| (pct as f64 * data.len() as f64 / 100.).round() as usize;
    let (a, b) = (frame(p.get(START)), frame(p.get(END)));
    let pinned: Vec<_> = c
        .positions()
        .enumerate()
        .filter_map(|(i, x)| c.is_manual(i).then(|| frame(x)))
        .collect();
    let room = LIMIT - 1 - pinned.len();
    if room == 0 || b <= a || c.sensitivity == 0 {
        return vec![];
    }
    let mut peaks = Vec::<(usize, f32)>::with_capacity(room + 1);
    let gap = (rate * 0.025).round() as usize;
    let margin = (rate * 0.003).round() as usize;
    let mut collect = |pos: usize, score: f32| {
        if pos <= a + margin
            || pos + margin >= b
            || pinned.iter().any(|&pin| pin.abs_diff(pos) <= margin)
        {
            return;
        }
        let at = peaks.partition_point(|&(_, s)| s >= score);
        if at < room {
            peaks.insert(at, (pos, score));
            peaks.truncate(room);
        }
    };
    let fast_rate = 1. - (-1. / (0.0015 * rate)).exp();
    let slow_rate = 1. - (-1. / (0.03 * rate)).exp();
    let (mut fast, mut slow) = (0f32, 0f32);
    let mut rise: Option<(usize, f32)> = None;
    // Save the beginning of the rising edge, not the maximum of its envelope.
    for (offset, channels) in data[a..b].iter().enumerate() {
        let amplitude = channels[0].abs().max(channels[1].abs());
        fast += fast_rate * (amplitude - fast);
        slow += slow_rate * (amplitude - slow);
        // Avoid processing subnormal tails throughout long silent sections.
        if fast < 1e-18 {
            fast = 0.;
        }
        if slow < 1e-18 {
            slow = 0.;
        }
        let novelty = fast - 1.5 * slow;
        let now = a + offset;
        if novelty > 1e-7 {
            let (_, strongest) = rise.get_or_insert((now, novelty));
            *strongest = strongest.max(novelty);
        } else if let Some((pos, score)) = rise
            && now.saturating_sub(pos) >= gap
        {
            collect(pos, score);
            rise = None;
        }
    }
    if let Some((pos, score)) = rise {
        collect(pos, score);
    }
    // Compare to the loudest eligible onset, so gain staging does not move cuts.
    let Some(&(_, max)) = peaks.first() else {
        return vec![];
    };
    let threshold = max * 10_f32.powf(-2.5 * c.sensitivity as f32 / 100.);
    peaks.retain(|&(_, score)| score >= threshold);
    peaks.sort_unstable_by_key(|&(pos, _)| pos);
    peaks
        .into_iter()
        .map(|(i, _)| (i as f64 * 100. / data.len() as f64) as f32)
        .collect()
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
    use elevate::devices::sampler::{LOOP_END, LOOP_START};
    #[test]
    fn stereo_crossing_keeps_endpoints_and_stays_bounded() {
        let mut pcm = vec![[0.3; 2]; 4800];
        pcm[340..].fill([-0.1; 2]);
        assert_eq!(crossing(&pcm, 48000, 320), 340);
        assert_eq!(crossing(&pcm, 48000, 900), 900);
        assert_eq!(crossing(&pcm, 48000, 0), 0);
        assert_eq!(crossing(&pcm, 48000, 4800), 4800);
    }

    #[test]
    fn tiny_shot_regions_always_have_one_playable_frame() {
        let asset = SampleAsset::from_frames(vec![[0.1, 0.1]; 16], 48000);
        let mut p = SamplerParams::chop_instrument();
        p.chop.as_mut().unwrap().select_page(Page::Shot);
        p.sync_chop();
        p.set(START, 99.9);
        assert_eq!(bounds(&asset, &p), [15, 16]);
        p.set(START, 50.);
        p.set(END, 50.1);
        assert_eq!(bounds(&asset, &p), [8, 9]);
    }
    #[test]
    fn new_projects_snap_regions_and_loops_to_left_channel_even_in_antiphase() {
        use elevate::devices::sampler::chop::Chop;
        let mut frames = vec![[0.3, -0.3]; 4800];
        frames[620..1220].fill([-0.3, 0.3]);
        frames[3580..4180].fill([-0.3, 0.3]);
        let asset = SampleAsset::from_frames(frames, 48000);
        let mut p = SamplerParams::chop_instrument();
        p.looped = true;
        p.set(START, 12.5);
        p.set(END, 87.5);
        p.set(LOOP_START, 25.);
        p.set(LOOP_END, 75.);
        assert_eq!(bounds(&asset, &p), [620, 4180]);
        assert_eq!(loop_bounds(&asset, &p, 620, 4179), (1220, 3580));
        p.chop = Chop::decode("classic|false|true|");
        assert_eq!(bounds(&asset, &p), [600, 4200]);
        assert_eq!(loop_bounds(&asset, &p, 600, 4199), (1200, 3600));
    }

    #[test]
    fn sensitivity_orders_soft_hits_without_moving_louder_or_manual_cuts() {
        let mut frames = vec![[0.; 2]; 48000];
        for (i, level) in [
            (2400, 1.),
            (12000, 0.05),
            (24000, 0.2),
            (36000, 1.),
            (45600, 1.),
        ] {
            frames[i..i + 480].fill([0., level]);
        }
        let asset = SampleAsset::from_frames(frames, 48000);
        let mut p = SamplerParams::new_chop();
        p.set(START, 10.);
        p.set(END, 90.);
        p.chop.as_mut().unwrap().sensitivity = 10;
        let strong = transient_cuts(&asset, &p);
        assert_eq!(strong, [75.]);
        p.chop.as_mut().unwrap().sensitivity = 100;
        let all = transient_cuts(&asset, &p);
        assert_eq!(all.len(), 3);
        assert_eq!(all[2], strong[0]);
        assert!((all[0] - 25.).abs() < 0.05 && (all[1] - 50.).abs() < 0.05);
        p.chop.as_mut().unwrap().insert(74.99);
        let remaining = transient_cuts(&asset, &p);
        assert_eq!(remaining, all[..2]);
        p.chop.as_mut().unwrap().replace_transients(remaining);
        assert_eq!(p.active_cuts().last(), Some((2, 74.99)));
    }

    #[test]
    fn dense_onsets_keep_the_strongest_late_hit_and_all_pinned_cuts() {
        let mut frames = vec![[0.; 2]; 80000];
        for i in 1..100 {
            frames[i * 800..i * 800 + 80].fill([i as f32 / 100.; 2]);
        }
        let asset = SampleAsset::from_frames(frames, 8000);
        let mut p = SamplerParams::new_chop();
        p.chop.as_mut().unwrap().sensitivity = 100;
        p.chop.as_mut().unwrap().insert(0.5);
        let cuts = transient_cuts(&asset, &p);
        assert_eq!(cuts.len(), 62);
        assert!(cuts[0] > 35. && cuts[61] >= 99.);
        p.chop.as_mut().unwrap().replace_transients(cuts);
        assert_eq!(p.active_cuts().count(), 63);
        assert_eq!(p.active_cuts().next(), Some((0, 0.5)));
    }
}
