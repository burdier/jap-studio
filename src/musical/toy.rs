//! Hey Toy. Short, repeatable accompaniment sketches from an audible MIDI window.
use super::{
    clip::MidiClip,
    model::{InstrumentId, Pattern},
    time::{Meter, PPQ, Tick},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Feel {
    #[default]
    Space,
    Answer,
    Tension,
}

#[cfg(test)]
#[path = "toy/tests.rs"]
mod continuation_tests;
#[path = "toy/rhythm.rs"]
mod rhythm;
#[path = "toy/weights.rs"]
mod weights;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Recipe {
    pub feel: Feel,
    pub seed: u32,
    /// Wildness, gravity and movement, from 0 to 100.
    pub knobs: [u8; 3],
}
impl Recipe {
    pub const DEFAULTS: [u8; 3] = [40, 55, 48];
    fn amounts(self) -> [i32; 3] {
        self.knobs.map(|n| i32::from(n.min(100)))
    }
}
pub struct Sketch {
    pub melody: Pattern,
    pub backing: Pattern,
}

const SCALE: [i32; 7] = [0, 2, 4, 5, 7, 9, 11];
type Pair = (i32, i32);

fn distance(a: Pair, b: Pair) -> i32 {
    (a.0 - b.0).abs() + (a.1 - b.1).abs()
}

fn overlap(start: i64, len: i64, t: i64, d: i64) -> i64 {
    ((start + len).min(t + d) - start.max(t)).max(0)
}

fn triad(key: i32, degree: usize) -> [i32; 3] {
    [0, 2, 4].map(|i| (key + SCALE[(degree + i) % 7]) % 12)
}

fn key_of(melody: &Pattern) -> i32 {
    (0..12)
        .max_by_key(|k| {
            melody
                .notes()
                .iter()
                .map(|n| {
                    let pc = (i32::from(n.pitch) - k).rem_euclid(12);
                    let weight = if [0, 9].contains(&pc) {
                        11
                    } else if SCALE.contains(&pc) {
                        10
                    } else {
                        -15
                    };
                    n.duration.0 * weight
                })
                .sum::<i64>()
        })
        .unwrap_or(0)
}

// Score entire paths so the next chord can change the choice at this bar.
fn harmony(melody: &Pattern, bar: i64, key: i32) -> Vec<[i32; 3]> {
    let bars = (melody.length().0 - 1) / bar + 1;
    let mut paths = [(0_i64, [0_usize; 4]); 6];
    for i in 0..bars as usize {
        let mut weights = [0_i64; 12];
        for n in melody.notes() {
            weights[(n.pitch % 12) as usize] +=
                overlap(n.start.0, n.duration.0, i as i64 * bar, bar);
        }
        let prev = paths;
        for (degree, dst) in paths.iter_mut().enumerate() {
            let chord = triad(key, degree);
            let score = weights
                .iter()
                .enumerate()
                .map(|(pc, len)| {
                    len * if chord.contains(&(pc as i32)) {
                        100
                    } else if [1, 6, 8].contains(&(pc as i32 - chord[0]).rem_euclid(12)) {
                        -80
                    } else {
                        -13
                    }
                })
                .sum::<i64>();
            let (best, mut seq) = prev
                .iter()
                .enumerate()
                .map(|(j, (s, seq))| {
                    let gap = (SCALE[j] - SCALE[degree]).abs();
                    let bonus = if i == 0 {
                        0
                    } else if j == degree {
                        -29
                    } else if gap == 5 || gap == 7 {
                        9
                    } else {
                        0
                    };
                    (s + bar * bonus, *seq)
                })
                .max_by_key(|entry| entry.0)
                .unwrap_or_default();
            seq[i] = degree;
            *dst = (
                best + score
                    + if i + 1 == bars as usize && matches!(degree, 0 | 5) {
                        16 * bar
                    } else {
                        0
                    },
                seq,
            );
        }
    }
    let (_, seq) = paths.into_iter().max_by_key(|x| x.0).unwrap_or_default();
    seq[..bars as usize]
        .iter()
        .map(|&d| triad(key, d))
        .collect()
}

impl Sketch {
    pub fn make(source: &MidiClip, meter: Meter, feel: Feel, seed: u32) -> Result<Self, String> {
        Self::generate(
            source,
            meter,
            Recipe {
                feel,
                seed,
                knobs: Recipe::DEFAULTS,
            },
            None,
        )
    }

    /// A pinned recipe is replayed only for the opening. No stored audio or copied source notes.
    pub fn generate(
        source: &MidiClip,
        meter: Meter,
        recipe: Recipe,
        pinned: Option<Recipe>,
    ) -> Result<Self, String> {
        if source.drum_target.is_some() {
            return Err("Pick a melodic MIDI clip".into());
        }
        let bar = meter.ticks_per_bar();
        let len = ((source.duration_beats() * PPQ as f64).round() as i64).clamp(1, 4 * bar);
        // Bound the work before playback_pattern expands repeated and trimmed notes.
        let cycle = (source.cycle_beats() * PPQ as f64).round().max(1.0) as i64;
        let repeats = if source.props.looped {
            1 + (len - 1) / cycle
        } else {
            1
        };
        let notes = source.pattern.notes();
        if notes.len() > 16384
            || repeats > 64
            || (repeats > 1 && notes.len() * repeats as usize > 4096)
        {
            return Err("Split the clip into a shorter phrase first".into());
        }
        let audible = if source.duration_beats() * PPQ as f64 <= len as f64 {
            source.playback_pattern()
        } else {
            let mut window = source.clone();
            window.trim_len = Some(len as f64 / PPQ as f64);
            window.playback_pattern()
        };
        if audible.notes().is_empty() {
            return Err("Play a few notes in the first four bars".into());
        }
        if audible.notes().len() > 1024 {
            return Err("Choose a sparser phrase".into());
        }
        let mut notes = audible.notes().to_vec();
        for n in &mut notes {
            n.pitch =
                (i16::from(n.pitch) + i16::from(source.props.pitch_semitones)).clamp(0, 127) as u8;
            n.instrument = InstrumentId(1);
        }
        let mut melody = Pattern::restore(Tick(len), notes).map_err(|e| e.to_string())?;
        let key = key_of(&melody);
        let mut chords = harmony(&melody, bar, key);
        let original_bars = chords.len();
        let extend = pinned.is_some() && len == 2 * bar;
        if extend {
            chords.extend_from_within(..);
            melody.resize(Tick(4 * bar)).map_err(|e| e.to_string())?;
        }
        let len = melody.length().0;
        let mut backing = Pattern::new(Tick(len)).map_err(|e| e.to_string())?;
        let mut previous = None;
        let mut home = None;
        let mut history = [0u16; 2];
        for (i, chord) in chords.iter().enumerate() {
            let origin = i as i64 * bar;
            let current = if i < 2 {
                pinned.unwrap_or(recipe)
            } else {
                recipe
            };
            let [wild, gravity, movement] = current.amounts();
            let last = i + 1 == chords.len() || (extend && i + 1 == original_bars);
            let mut dice = rhythm::Dice::new(current.seed, i);
            let rhythm = rhythm::plan(current, meter, &melody, i, last, history, &mut dice);
            history = [history[1], rhythm.mask];
            let feel = current.feel;
            let bass = 34 + (chord[0] - 34).rem_euclid(12);
            let mut put = |t: i64, d: i64, p: i32, v: i32| -> Result<(), String> {
                backing
                    .add_note(
                        InstrumentId(1),
                        Tick(t),
                        Tick(d.min(len - t)),
                        p as u8,
                        v as u8,
                    )
                    .map(|_| ())
                    .map_err(|e| e.to_string())
            };
            let gate = match feel {
                Feel::Space => 84,
                Feel::Answer => 65,
                Feel::Tension => 91,
            };
            let bounce =
                movement >= 45 && dice.below(100) < movement / 2 && rhythm.mask.count_ones() >= 3;
            let off = bar / 2;
            put(
                origin,
                if bounce {
                    off * 4 / 5
                } else {
                    bar * gate / 100
                },
                bass,
                56,
            )?;
            if bounce && origin + off < len {
                put(
                    origin + off,
                    bar / 4,
                    if bass > 39 { bass - 5 } else { bass + 7 },
                    50,
                )?;
            }
            // Compute the legal pitch classes once per chord.
            let mut classes = [0u8; 12];
            for (pc, class) in classes.iter_mut().enumerate() {
                let p = pc as i32;
                *class = if chord.contains(&p) {
                    2
                } else if SCALE.contains(&(p - key).rem_euclid(12))
                    && [2, 10, 11].contains(&(p - chord[0]).rem_euclid(12))
                {
                    1
                } else {
                    0
                };
            }
            for (offset, gap, slot) in rhythm.hits(bar) {
                let t = origin + offset;
                let gate = match feel {
                    Feel::Space => 90,
                    Feel::Answer => 60,
                    Feel::Tension => 77,
                };
                let d = (gap * (gate - dice.below(1 + wild / 4)) as i64 / 100).max(1);
                let top = melody
                    .notes()
                    .iter()
                    .filter(|n| overlap(n.start.0, n.duration.0, t, d) > 0)
                    .map(|n| n.pitch)
                    .min()
                    .or_else(|| {
                        melody
                            .notes()
                            .iter()
                            .min_by_key(|n| (n.start.0 - t).abs())
                            .map(|n| n.pitch)
                    })
                    .unwrap_or(72) as i32;
                // A low melody may cross the accompaniment. Move above it instead of dropping a voice.
                let (lo, hi) = if top < 56 {
                    ((top + 3).max(48), 70)
                } else {
                    ((bass + 6).max(46), top.min(71) - 1)
                };
                let tension = match feel {
                    Feel::Space => [-72, -18, 65, -88][i],
                    Feel::Answer => [-65, 72, -30, 48][i],
                    Feel::Tension if last => 60 - (offset * 206 / bar) as i32,
                    Feel::Tension => [-88, -12, 95, -62][i],
                };
                let mut best = None;
                for u in lo..hi {
                    let lower = classes[u as usize % 12];
                    if lower == 0 {
                        continue;
                    }
                    for v in u + 3..=(u + 10).min(hi) {
                        let upper = classes[v as usize % 12];
                        if lower + upper < 3 {
                            continue;
                        }
                        let plain = lower + upper == 4;
                        let pair = (u, v);
                        let motion = previous.map_or(0, |p| distance(p, pair));
                        let back = if last {
                            home.map_or(0, |h| distance(h, pair))
                        } else {
                            0
                        };
                        let rub = [u, v]
                            .iter()
                            .filter(|p| matches!((top - **p).abs(), 1 | 13))
                            .count() as i32;
                        let score = motion * (8 + gravity / 8)
                            + back * gravity / 8
                            + rub * 180
                            + if plain { tension } else { -tension }
                            + dice.below(22 + wild * 2);
                        if best.is_none_or(|(s, _)| score < s) {
                            best = Some((score, pair));
                        }
                    }
                }
                if let Some((_, pair)) = best {
                    let velocity = 56 + tension / 20 + i32::from(weights::ACCENT[slot]) / 2;
                    let chord_odds = (i32::from(weights::CHORD[slot])
                        + if feel == Feel::Space { 45 } else { 15 })
                    .min(100);
                    if dice.below(100) < chord_odds {
                        put(t, d, pair.0, velocity)?;
                        put(t, d, pair.1, velocity + 2)?;
                    } else {
                        let pitch = if dice.below(100) < 50 { pair.0 } else { pair.1 };
                        put(t, d, pitch, velocity + 3)?;
                    }
                    previous = Some(pair);
                    home.get_or_insert(pair);
                }
            }
        }
        Ok(Self { melody, backing })
    }
    pub fn pattern(&self, id: InstrumentId, with_melody: bool) -> Result<Pattern, String> {
        let mut p = Pattern::new(self.backing.length()).map_err(|e| e.to_string())?;
        for n in self
            .backing
            .notes()
            .iter()
            .chain(self.melody.notes().iter().filter(|_| with_melody))
        {
            p.add_note_copy(n, n.start, n.duration, id)
                .map_err(|e| e.to_string())?;
        }
        Ok(p)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn source() -> MidiClip {
        let mut p = Pattern::new(Tick(24 * PPQ)).unwrap();
        for (i, pitch) in [
            67, 69, 71, 67, 64, 59, 60, 62, 38, 41, 43, 40, 64, 65, 67, 60,
        ]
        .into_iter()
        .enumerate()
        {
            p.add_note(InstrumentId(5), Tick(i as i64 * PPQ), Tick(465), pitch, 92)
                .unwrap();
        }
        MidiClip::new("lead", 1, 7.5, p)
    }

    #[test]
    fn draft_is_repeatable_and_commit_only_contains_backing() {
        let src = source();
        let before = src.clone();
        let meter = Meter::new(4, 4).unwrap();
        for feel in [Feel::Space, Feel::Answer, Feel::Tension] {
            let sketch = Sketch::make(&src, meter, feel, 0).unwrap();
            assert_eq!(
                sketch.backing,
                Sketch::make(&src, meter, feel, 0).unwrap().backing
            );
            assert_ne!(
                sketch.backing,
                Sketch::make(&src, meter, feel, 1).unwrap().backing
            );
            let committed = sketch.pattern(InstrumentId(8), false).unwrap();
            assert!(
                committed
                    .notes()
                    .iter()
                    .all(|n| n.instrument == InstrumentId(8))
            );
            assert_eq!(committed.notes().len(), sketch.backing.notes().len());
            assert_eq!(
                sketch.pattern(InstrumentId(1), true).unwrap().notes().len(),
                committed.notes().len() + 16
            );
            assert_eq!(sketch.backing.length(), Tick(16 * PPQ));
        }
        assert_eq!(src, before);
    }

    #[test]
    fn respects_window_mutes_loop_and_transpose() {
        let mut src = source();
        src.trim_start = 1.;
        src.trim_len = Some(2.5);
        src.props.pitch_semitones = 5;
        src.muted_notes.insert(src.pattern.notes()[1].id);
        let meter = Meter::new(3, 4).unwrap();
        let sketch = Sketch::make(&src, meter, Feel::Space, 1).unwrap();
        assert_eq!(sketch.melody.notes()[0].pitch, 76);
        assert_eq!(sketch.melody.notes()[0].start, Tick(PPQ));
        assert_eq!(sketch.backing.length(), Tick(2400));
        src.trim_start = 0.;
        src.pattern = Pattern::new(Tick(PPQ)).unwrap();
        assert!(Sketch::make(&src, meter, Feel::Answer, 0).is_err());
        src.pattern
            .add_note(InstrumentId(1), Tick(0), Tick(960), 70, 99)
            .unwrap();
        src.props.looped = true;
        let sketch = Sketch::make(&src, meter, Feel::Answer, 1).unwrap();
        assert_eq!(sketch.melody.notes().len(), 3);
        assert_eq!(sketch.melody.notes()[2].duration, Tick(480));
    }

    #[test]
    fn every_register_and_meter_stays_in_bounds() {
        for (num, den) in [(4, 4), (3, 4), (6, 8), (7, 8), (1, 16)] {
            for pitch in 0..=127 {
                let meter = Meter::new(num, den).unwrap();
                let mut p = Pattern::new(Tick(meter.ticks_per_bar())).unwrap();
                p.add_note(InstrumentId(1), Tick(0), p.length(), pitch, 90)
                    .unwrap();
                let src = MidiClip::new("lead", 0, 2., p);
                for feel in [Feel::Space, Feel::Answer, Feel::Tension] {
                    let s = Sketch::make(&src, meter, feel, 1).unwrap();
                    assert!(
                        s.backing.notes().iter().all(|n| n.duration.0 > 0
                            && n.start.0 + n.duration.0 <= s.backing.length().0)
                    );
                }
            }
        }
    }
}
