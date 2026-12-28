//! Pack a bounded set of playable hits. MIDI positions always refer to the
//! original stem timeline, never to the order or length of the packed audio.
use crate::{
    audio::{groove, sample_analysis::analyze_frames},
    ui::sampler::match_distance,
};
use elevate::{
    StereoFrame,
    devices::sampler::{
        FADE_IN, FADE_OUT, SamplerParams, VEL_VOLUME,
        chop::{FIRST_KEY, LIMIT},
    },
    musical::{
        model::{InstrumentId, Pattern},
        time::{PPQ, Tempo, Tick},
    },
};

pub(super) struct Bank {
    pub frames: Vec<StereoFrame>,
    pub params: SamplerParams,
    pub pattern: Pattern,
}

struct Hit<'a> {
    start: usize,
    audio: &'a [StereoFrame],
    peak: f32,
}

fn detect(frames: &[StereoFrame], rate: u32) -> Vec<Hit<'_>> {
    let attacks = groove::detect(frames, rate);
    let mut hits = Vec::with_capacity(attacks.len());
    for (i, &(start, _)) in attacks.iter().enumerate() {
        let next = attacks.get(i + 1).map_or(frames.len(), |a| a.0);
        // Avoid copying the next transient into the preceding pad. Retain
        // at most one second per pad, including a possible final decay.
        let end = next.min(start.saturating_add(rate as usize));
        let audio = &frames[start..end];
        let peak = audio.iter().flatten().fold(0_f32, |p, x| p.max(x.abs()));
        if peak.is_finite() && peak > 1e-5 {
            hits.push(Hit { start, audio, peak });
        }
    }
    hits
}

/// Keep every slice on short loops. For longer recordings, choose contrasting
/// exemplars greedily, then reuse the closest key for each remaining attack.
/// The running minimum bounds memory to O(hits), even for a complete song.
fn pads(hits: &[Hit<'_>], rate: u32) -> (Vec<usize>, Vec<usize>) {
    if hits.len() <= LIMIT {
        return ((0..hits.len()).collect(), (0..hits.len()).collect());
    }
    let window = rate as usize * 160 / 1000;
    let profiles: Vec<_> = hits
        .iter()
        .map(|h| analyze_frames(&h.audio[..window.min(h.audio.len())], rate))
        .collect();
    let mut choice = 0;
    for (i, hit) in hits.iter().enumerate() {
        if hit.peak > hits[choice].peak {
            choice = i;
        }
    }
    let mut representatives = Vec::with_capacity(LIMIT);
    let mut assignments = vec![0; hits.len()];
    let mut nearest = vec![f32::INFINITY; hits.len()];
    while representatives.len() < LIMIT {
        let key = representatives.len();
        representatives.push(choice);
        let mut farthest = 0.;
        let reference = &profiles[choice];
        for (i, profile) in profiles.iter().enumerate() {
            let d = match_distance(profile, reference);
            if d < nearest[i] {
                nearest[i] = d;
                assignments[i] = key;
            }
            if nearest[i] > farthest {
                farthest = nearest[i];
                choice = i;
            }
        }
        if farthest <= 1e-5 {
            break;
        }
    }
    (representatives, assignments)
}

pub(super) fn build(
    frames: &[StereoFrame],
    rate: u32,
    bpm: f64,
    id: InstrumentId,
) -> Result<Bank, String> {
    let tempo = Tempo::new(bpm).map_err(|e| e.to_string())?;
    if !(8_000..=384_000).contains(&rate) || frames.is_empty() {
        return Err("Invalid drum stem audio".into());
    }
    if !frames.iter().flatten().all(|v| v.is_finite()) {
        return Err("Invalid drum stem samples".into());
    }
    let hits = detect(frames, rate);
    if hits.is_empty() {
        return Err("No distinct drum attacks found".into());
    }
    let ticks_per_frame = tempo.beats_per_second() * PPQ as f64 / f64::from(rate);
    let tick = |frame: usize| (frame as f64 * ticks_per_frame).round() as i64;
    let length = tick(frames.len()).max(1);
    let (keys, mapping) = pads(&hits, rate);
    let mut audio = Vec::new();
    let mut cuts = Vec::new();
    let peak = hits.iter().fold(0_f32, |p, hit| p.max(hit.peak)).min(1.);
    for key in keys {
        let hit = &hits[key];
        if !audio.is_empty() {
            cuts.push(audio.len());
        }
        // Each pad carries the same peak ceiling. Dynamics live in the
        // editable MIDI notes, so the source accent isn't applied twice.
        let gain = peak / hit.peak;
        audio.extend(hit.audio.iter().map(|[l, r]| [l * gain, r * gain]));
    }
    let mut params = SamplerParams::new_chop();
    let chop = params.chop.as_mut().ok_or("Missing Hay Chop map")?;
    chop.snap = false;
    chop.replace(
        cuts.iter()
            .map(|&f| (f as f64 * 100. / audio.len() as f64) as f32),
    );
    if params.active_cuts().count() != cuts.len() {
        return Err("Drum pad boundaries are too close to represent".into());
    }
    params.set(FADE_IN, 0.);
    params.set(FADE_OUT, 2.);
    params.set(VEL_VOLUME, 100.);
    let mut pattern = Pattern::new(Tick(length)).map_err(|e| e.to_string())?;
    for (i, hit) in hits.iter().enumerate() {
        let start = tick(hit.start).min(length - 1);
        let next = hits.get(i + 1).map_or(length, |h| tick(h.start));
        let end = next.min(tick(hit.start + hit.audio.len())).min(length);
        let velocity = (127. * (hit.peak / peak).sqrt()).round().clamp(1., 127.) as u8;
        pattern
            .add_note(
                id,
                Tick(start),
                Tick((end - start).max(1)),
                FIRST_KEY + mapping[i] as u8,
                velocity,
            )
            .map_err(|e| e.to_string())?;
    }
    Ok(Bank {
        frames: audio,
        params,
        pattern,
    })
}

#[cfg(test)]
mod tests;
