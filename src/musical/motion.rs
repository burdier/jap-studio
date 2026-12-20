//! Non-destructive attack dynamics. G and L are the slow and fast parts of
//! one common change. Only B can change the gap between simultaneous voices.
mod predict;

use super::{chord_accent::ChordAccent, clip::MidiClip, model::NoteEvent, time::PPQ};
use std::{cell::RefCell, ops::Range, rc::Rc};

/// Keep the original chord fader and its saved register compatible.
pub type Amount = ChordAccent;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Motion {
    pub original: bool,
    pub flujo: super::flujo::Flujo,
    pub global: Amount,
    pub balance: Amount,
    pub local: Amount,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Field {
    Global,
    Balance,
    Local,
    Chord,
}

impl Field {
    pub const ALL: [Self; 4] = [Self::Global, Self::Balance, Self::Local, Self::Chord];

    pub fn command(self) -> &'static str {
        match self {
            Self::Global => "midi.clip.global",
            Self::Balance => "midi.clip.balance",
            Self::Local => "midi.clip.local",
            Self::Chord => "midi.clip.accent",
        }
    }

    pub fn from_command(command: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|f| f.command() == command)
    }

    pub fn letter(self) -> &'static str {
        match self {
            Self::Global => "G",
            Self::Balance => "B",
            Self::Local => "L",
            Self::Chord => "C",
        }
    }
}

/// A source track role is separate from the staff used to engrave the note.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Part {
    Melody,
    Backing,
    Other,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Point {
    start: i64,
    end: i64,
    pitch: u8,
    velocity: u8,
    part: Option<Part>,
}

#[derive(Clone, Copy, Default, Debug)]
struct Shift {
    global: f64,
    balance: f64,
    local: f64,
}

impl Motion {
    pub fn active(self) -> bool {
        self.global.active() || self.balance.active() || self.local.active()
    }

    fn blend(self, shift: Shift, velocity: u8) -> u8 {
        let gain = |f: Amount| {
            if f.active() {
                f64::from(f.percent()) / 100.
            } else {
                0.
            }
        };
        let shared = gain(self.global) * shift.global + gain(self.local) * shift.local;
        let balance = gain(self.balance) * shift.balance;
        // Round the two opposing offsets symmetrically. There is one vote per
        // voice, regardless of the number of notes being struck in that voice.
        (f64::from(velocity) + shared.round() + balance.round()).clamp(1., 127.) as u8
    }
}

// Snapshots of the same clip are cloned for the editor and playback worker.
// Keep just the last analysis on each preparing thread. Comparing exact input
// values avoids stale answers after undo, edits, muting, or switching clips.
// Fader movement and scrolling do not require another kernel evaluation.
#[derive(Default)]
struct Analysis {
    input: Vec<Point>,
    shifts: Rc<[Shift]>,
}
thread_local! {
    static LAST: RefCell<Analysis> = RefCell::new(Analysis::default());
}

impl MidiClip {
    pub fn amount(&self, field: Field) -> Amount {
        if self.motion.flujo.enabled {
            return self.motion.flujo.parts[field as usize];
        }
        match field {
            Field::Global => self.motion.global,
            Field::Balance => self.motion.balance,
            Field::Local => self.motion.local,
            Field::Chord => self.chord_accent,
        }
    }

    pub fn set_amount(&mut self, field: Field, value: Amount) {
        if self.motion.flujo.enabled {
            self.motion.flujo.parts[field as usize] = value;
            return;
        }
        match field {
            Field::Global => self.motion.global = value,
            Field::Balance => self.motion.balance = value,
            Field::Local => self.motion.local = value,
            Field::Chord => self.chord_accent = value,
        }
    }

    pub fn dynamics_active(&self) -> bool {
        !self.motion.original
            && self.drum_target.is_none()
            && if self.motion.flujo.enabled {
                self.motion.flujo.mix > 0
            } else {
                self.motion.active() || self.chord_accent.active()
            }
    }

    fn motion_shifts(&self) -> Rc<[Shift]> {
        let points = || {
            self.notes().iter().map(|n| {
                let mark = self.pattern.source_marks.get(&n.id);
                let part = if self.muted_notes.contains(&n.id) {
                    Some(Part::Other)
                } else {
                    mark.and_then(|m| {
                        m.part.or_else(|| {
                            m.lower
                                .map(|lower| if lower { Part::Backing } else { Part::Melody })
                        })
                    })
                };
                Point {
                    start: n.start.0,
                    end: n.start.0 + n.duration.0,
                    pitch: n.pitch,
                    velocity: n.velocity,
                    part,
                }
            })
        };
        LAST.with_borrow_mut(|cache| {
            if cache.input.len() != self.notes().len() || !points().eq(cache.input.iter().copied())
            {
                let input: Vec<_> = points().collect();
                let shifts = analyze(&input).into();
                *cache = Analysis { input, shifts };
            }
            cache.shifts.clone()
        })
    }

    /// Playback, audition and the velocity overlay use the same projection.
    /// The range only limits output. Analysis always includes the whole clip.
    pub fn visit_performance(
        &self,
        ticks: Range<i64>,
        mut visit: impl FnMut(usize, &NoteEvent, u8),
    ) {
        if !self.dynamics_active() || ticks.is_empty() {
            return;
        }
        if self.motion.flujo.enabled {
            let notes = self.notes();
            let first = notes.partition_point(|n| n.start.0 < ticks.start);
            let end = notes.partition_point(|n| n.start.0 < ticks.end);
            self.visit_flujo(first..end, |i, r| {
                if notes[i].velocity != r.velocity {
                    visit(i, &notes[i], r.velocity);
                }
            });
            return;
        }
        if !self.motion.active() {
            self.visit_chord_accents(ticks, visit);
            return;
        }
        let shifts = self.motion_shifts();
        let notes = self.notes();
        let first = notes.partition_point(|n| n.start.0 < ticks.start);
        let end = notes.partition_point(|n| n.start.0 < ticks.end);
        let mut values: Vec<_> = notes[first..end].iter().map(|n| n.velocity).collect();
        // Apply C to the source first, so a full chord mix cannot flatten B.
        self.visit_chord_accents(ticks, |i, _, v| values[i - first] = v);
        for (i, v) in (first..end).zip(values) {
            let note = &notes[i];
            let next = self.motion.blend(shifts[i], v);
            if next != note.velocity {
                visit(i, note, next);
            }
        }
    }
}

/// An unlabeled keyboard part uses the top line over the other notes. Between
/// chords a lone pitch follows the nearest register. Monophonic clips stay one voice.
fn voices(input: &[Point]) -> [Vec<usize>; 2] {
    let mut result = [Vec::new(), Vec::new()];
    let mut at = 0;
    let mut divide = None;
    for group in input.chunk_by(|a, b| a.start == b.start) {
        let start = at;
        at += group.len();
        let pitches = group
            .iter()
            .filter(|n| n.part != Some(Part::Other))
            .map(|n| n.pitch);
        let Some(top) = pitches.clone().max() else {
            continue;
        };
        let second = pitches.filter(|&p| p < top).max();
        if let Some(low) = second {
            divide = Some(u16::from(top) + u16::from(low));
        }
        for (j, n) in group.iter().enumerate() {
            let lower = match n.part {
                Some(Part::Other) => continue,
                Some(Part::Backing) => true,
                Some(Part::Melody) => false,
                None => divide.is_some_and(|d| 2 * u16::from(n.pitch) < d),
            };
            result[usize::from(lower)].push(start + j);
        }
    }
    result
}

struct Attack {
    tick: i64,
    indices: Vec<usize>,
    change: f64,
}

fn analyze(input: &[Point]) -> Vec<Shift> {
    let mut shifts = vec![Shift::default(); input.len()];
    let parts = voices(input);
    let Some(end) = parts.iter().flatten().map(|&i| input[i].end).max() else {
        return shifts;
    };
    let mut attacks = Vec::new();
    for (v, indices) in parts.iter().enumerate() {
        let begin = attacks.len();
        for ids in indices.chunk_by(|&a, &b| input[a].start == input[b].start) {
            attacks.push(Attack {
                tick: input[ids[0]].start,
                indices: ids.to_vec(),
                change: 0.,
            });
        }
        predict::changes(input, &mut attacks[begin..], end, v);
    }
    attacks.sort_by_key(|a| a.tick);
    let mut common = Vec::new();
    for pair in attacks.chunk_by(|a, b| a.tick == b.tick) {
        let m = pair.iter().map(|a| a.change).sum::<f64>() / pair.len() as f64;
        common.push((pair[0].tick, m));
        for a in pair {
            for &i in &a.indices {
                shifts[i].balance = a.change - m;
            }
        }
    }
    // Keep the clip's original mean attack level. Split the *difference*
    // from the performance into slow and fast parts, without adding it twice.
    let slow = smooth(&common);
    let center = common.iter().map(|x| x.1).sum::<f64>() / common.len() as f64;
    let slow_center = slow.iter().sum::<f64>() / slow.len() as f64;
    for ((pair, (_, m)), g) in attacks
        .chunk_by(|a, b| a.tick == b.tick)
        .zip(common)
        .zip(slow)
    {
        for a in pair {
            for &i in &a.indices {
                shifts[i].global = g - slow_center;
                shifts[i].local = m - center - shifts[i].global;
            }
        }
    }
    shifts
}

/// Symmetric exponential smoothing with a two-quarter half-life. Two linear
/// passes include future notes, and an attack at the center counts only once.
fn smooth(points: &[(i64, f64)]) -> Vec<f64> {
    let mut sums = vec![(0., 0.); points.len()];
    let mut pass = |i: usize, prev: &mut (i64, f64, f64)| {
        let (at, value) = points[i];
        let k = (-(at.abs_diff(prev.0) as f64) / (2. * PPQ as f64)).exp2();
        sums[i].0 += prev.1 * k;
        sums[i].1 += prev.2 * k;
        *prev = (at, prev.1 * k + value, prev.2 * k + 1.);
    };
    let mut prev = (0, 0., 0.);
    for i in 0..points.len() {
        pass(i, &mut prev);
    }
    prev = (0, 0., 0.);
    for i in (0..points.len()).rev() {
        pass(i, &mut prev);
    }
    sums.into_iter()
        .zip(points)
        .map(|((s, w), &(_, x))| (s + x) / (w + 1.))
        .collect()
}
