//! Non-destructive piano voicing on a clip's original, simultaneous attacks.
//! This runs while preparing a playback plan or drawing visible notes, never on the audio thread.
mod model;

use super::{clip::MidiClip, model::NoteEvent, motion::Part};
use std::ops::Range;

/// Signed percent is one atomic project field. Negative retains a bypassed setting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ChordAccent(i8);

impl ChordAccent {
    pub fn new(percent: u8) -> Self {
        Self(percent.min(100) as i8)
    }

    pub fn percent(self) -> u8 {
        self.0.unsigned_abs()
    }

    pub fn active(self) -> bool {
        self.0 > 0
    }

    pub fn toggled(self) -> Self {
        Self(if self.0 == 0 { 100 } else { -self.0 })
    }

    pub(crate) fn encoded(self) -> i64 {
        i64::from(self.0)
    }

    pub(crate) fn decode(raw: i64) -> Result<Self, String> {
        if !(-100..=100).contains(&raw) {
            return Err("Invalid dynamics percentage".into());
        }
        Ok(Self(raw as i8))
    }
}

struct Key {
    index: usize,
    pitch: f64,
    velocity: u8,
    weight: f64,
    remainder: f64,
}

impl MidiClip {
    /// Indices always point into the untrimmed, editable pattern. Only the
    /// callback receives the performed velocity. Muted notes cannot steer it.
    pub fn visit_chord_accents(
        &self,
        ticks: Range<i64>,
        mut visit: impl FnMut(usize, &NoteEvent, u8),
    ) {
        if self.motion.original
            || !self.chord_accent.active()
            || self.drum_target.is_some()
            || ticks.is_empty()
        {
            return;
        }
        let notes = self.notes();
        let mut start = notes.partition_point(|n| n.start.0 < ticks.start);
        let end = notes.partition_point(|n| n.start.0 < ticks.end);
        let mut keys = Vec::new();
        for attack in notes[start..end].chunk_by(|a, b| a.start == b.start) {
            let first = start;
            start += attack.len();
            if attack.len() < 3 {
                continue;
            }
            // In a merged melody + accompaniment file, never redistribute
            // a piano chord across another track, even on a shared pitch.
            let role = |n: &NoteEvent| self.pattern.source_marks.get(&n.id).and_then(|m| m.part);
            let groups: &[Option<Part>] = if attack.iter().any(|n| role(n).is_some()) {
                &[Some(Part::Melody), Some(Part::Backing), None]
            } else {
                &[None]
            };
            for &part in groups {
                keys.clear();
                for (offset, n) in attack.iter().enumerate() {
                    if !self.muted_notes.contains(&n.id) && role(n) == part {
                        keys.push(Key {
                            index: first + offset,
                            pitch: f64::from(n.pitch),
                            velocity: n.velocity,
                            weight: 0.,
                            remainder: 0.,
                        });
                    }
                }
                if keys.len() < 3 || keys.len() > 128 {
                    continue;
                }
                keys.sort_unstable_by_key(|k| k.pitch as u8);
                if keys.windows(2).any(|w| w[0].pitch == w[1].pitch) {
                    continue;
                }
                score(&mut keys);
                mix(&mut keys, self.chord_accent.percent());
                for k in &keys {
                    visit(k.index, &notes[k.index], k.velocity);
                }
            }
        }
    }

    /// The same transient layer feeds the transport, offline bounce and clip preview.
    pub(super) fn accented_source(&self) -> std::borrow::Cow<'_, super::model::Pattern> {
        let mut source = std::borrow::Cow::Borrowed(&self.pattern);
        self.visit_performance(0..self.pattern.length().0, |i, _, velocity| {
            source.to_mut().notes[i].velocity = velocity;
        });
        source
    }

    pub fn audition_velocity(&self, note: &NoteEvent) -> u8 {
        let mut velocity = note.velocity;
        self.visit_performance(note.start.0..note.start.0 + 1, |_, n, v| {
            if n.id == note.id {
                velocity = v;
            }
        });
        self.groove.as_ref().map_or(velocity, |g| {
            g.velocity_at(
                note.start.0 - (self.trim_start * super::time::PPQ as f64).round() as i64,
                velocity,
            )
        })
    }
}

/// Independent of velocity. Only the chord's ordered pitches enter the predictor.
fn score(keys: &mut [Key]) {
    let n = keys.len();
    let center = keys.iter().map(|k| k.pitch).sum::<f64>() / n as f64;
    let span = keys[n - 1].pitch - keys[0].pitch;
    let extra = (n - 3) as f64;
    let mut peak = f64::NEG_INFINITY;
    for j in 0..n {
        let p = keys[j].pitch;
        let low = f64::from(j == 0);
        let high = f64::from(j == n - 1);
        let x = [
            low,
            high,
            j as f64 / (n - 1) as f64,
            p - 60.,
            (p - 60.).powi(2),
            (p - center).abs(),
            if j > 0 { p - keys[j - 1].pitch } else { 0. },
            if j + 1 < n { keys[j + 1].pitch - p } else { 0. },
            low * extra,
            high * extra,
            low * span,
            high * span,
        ];
        keys[j].weight = model::logit(x);
        peak = peak.max(keys[j].weight);
    }
    let mut sum = 0.;
    for k in &mut *keys {
        k.weight = (k.weight - peak).exp();
        sum += k.weight;
    }
    for k in keys {
        k.weight /= sum;
    }
}

/// At full mix, use the fitted shape with the reference 10-point contrast.
/// Blend from the actual source, then use largest remainders once so even
/// partially wet chords preserve their exact total velocity.
fn mix(keys: &mut [Key], amount: u8) {
    let total = keys.iter().map(|k| usize::from(k.velocity)).sum::<usize>();
    let n = keys.len() as f64;
    let mean = total as f64 / n;
    let contrast = |k: &Key| n * k.weight - 1.;
    let above = keys.iter().map(contrast).fold(0., f64::max);
    let below = -keys.iter().map(contrast).fold(0., f64::min);
    let mut scale = 10. / above.max(below).max(1.);
    if above > 0. {
        scale = scale.min((127. - mean) / above);
    }
    if below > 0. {
        scale = scale.min((mean - 1.) / below);
    }
    let wet = f64::from(amount) / 100.;
    let mut assigned = 0;
    for k in &mut *keys {
        let dry = f64::from(k.velocity);
        let target = mean + scale * contrast(k);
        let value = (dry + wet * (target - dry)).clamp(1., 127.);
        k.velocity = value.floor() as u8;
        k.remainder = value.fract();
        assigned += usize::from(k.velocity);
    }
    keys.sort_by(|a, b| {
        b.remainder
            .total_cmp(&a.remainder)
            .then(b.weight.total_cmp(&a.weight))
    });
    for k in keys
        .iter_mut()
        .filter(|k| k.velocity < 127)
        .take(total.saturating_sub(assigned))
    {
        k.velocity += 1;
    }
}
