//! A clip's written layout. Absence of a manual reading means analyze on entry.
use super::{Meter, PPQ, Pattern, Piano, Score, SourceLayout, UNIT, WrittenNote};

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub enum SystemBars {
    One = 1,
    #[default]
    Two = 2,
    Four = 4,
}

impl SystemBars {
    pub fn page(self, bar: i64) -> i64 {
        let bars = self as i64;
        bar / bars * bars
    }
}

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScoreSetup {
    pub bars: SystemBars,
    pub manual: Option<Reading>,
}

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reading {
    pub bass: bool,
    pub piano: Option<Piano>,
    pub triple: bool,
    pub performance: Option<super::Performance>,
}

impl Reading {
    pub fn meter(self, project: Meter) -> Meter {
        if self.triple && self.piano.is_some() {
            Meter::new(3, 4).expect("valid meter")
        } else {
            project
        }
    }

    /// Require repeated wide simultaneous attacks before assuming two hands.
    /// Sparse melodies and ambiguous meters retain their literal timing.
    pub fn detect(pattern: &Pattern, meter: Meter) -> Self {
        let notes = pattern.notes();
        if notes.len() < 8 {
            return Self::default();
        }
        let mut wide = 0;
        let mut rest = notes;
        while let Some(first) = rest.first() {
            let count = rest.partition_point(|n| n.start.0 - first.start.0 < PPQ / 10);
            let mut low = 127;
            let mut high = 0;
            for n in &rest[..count] {
                low = low.min(n.pitch);
                high = high.max(n.pitch);
            }
            if low <= 53 && high >= 64 && high - low >= 12 {
                wide += 1;
                if wide >= 3 {
                    let piano = Piano::analyze(pattern);
                    return Self {
                        piano: Some(piano),
                        performance: None,
                        triple: meter == Meter::default() && triple_accompaniment(pattern, piano),
                        bass: false,
                    };
                }
            }
            rest = &rest[count..];
        }
        Self::default()
    }
}

#[derive(Default)]
struct Beat {
    low: Option<u8>,
    high: u8,
    chord: bool,
}

// Compare downbeats on the fitted pulse, before any written durations or ties.
// Limit work and storage for long performances and distant isolated events.
fn triple_accompaniment(pattern: &Pattern, piano: Piano) -> bool {
    let mut beats = std::collections::BTreeMap::<i64, Beat>::new();
    for n in pattern.notes().iter().take(1024) {
        let t = piano.written(n.start.0);
        let beat = (t + PPQ / 2) / PPQ;
        if (t - beat * PPQ).abs() > PPQ / 5 {
            continue;
        }
        let b = beats.entry(beat).or_default();
        b.low = Some(b.low.unwrap_or(n.pitch).min(n.pitch));
        b.high = b.high.max(n.pitch);
        b.chord = b.low != Some(b.high);
    }
    let mut accents = 0;
    let mut triples = 0;
    let mut fours = 0;
    let mut supported = 0;
    for (&i, b) in &beats {
        let Some(low) = b.low else { continue };
        if low > 53 || b.high < 64 || b.high - low < 12 {
            continue;
        }
        accents += 1;
        fours += i32::from(i % 4 == 0);
        if i % 3 == 0 {
            triples += 1;
            if [i + 1, i + 2]
                .iter()
                .all(|k| beats.get(k).is_some_and(|b| b.chord))
            {
                supported += 1;
            }
        }
    }
    supported >= 3 && triples * 4 >= accents * 3 && triples >= fours * 2
}

impl Score {
    pub(super) fn literal_notes(
        pattern: &Pattern,
        piano: Option<Piano>,
        first: i64,
        end: i64,
        clip_end: i64,
        length: i64,
        layout: SourceLayout,
    ) -> Vec<WrittenNote> {
        let lead = layout.lead;
        let clean = piano.filter(|p| p.simplify);
        let unit = if clean.is_some() { PPQ / 2 } else { UNIT };
        let snap = |tick: i64| Self::attack((tick - lead).max(0), piano);
        let mut notes = Vec::new();
        let source = pattern.notes();
        // Include the same accompaniment context on both sides of a page boundary.
        // Written durations can also sustain across later attacks in the same hand.
        let context = if clean.is_some_and(|p| p.legato) {
            (2 * length).min(8 * PPQ)
        } else {
            0
        };
        let horizon = end + context + unit;
        let earliest = first - context;
        let preceding = clean.map(|p| {
            let before = source.partition_point(|n| snap(n.start.0) < earliest);
            let mut last = [None; 2];
            for n in source[..before].iter().rev() {
                last[usize::from(n.pitch < p.split)].get_or_insert(snap(n.start.0));
                if last.iter().all(Option::is_some) {
                    break;
                }
            }
            last
        });
        for n in source {
            let start = snap(n.start.0).min((clip_end - 1) / unit * unit);
            if start > horizon {
                break;
            }
            let mark = pattern.score_mark(n.id);
            let written_end = start + i64::from(mark.ticks);
            if let (Some(p), Some(last)) = (clean, preceding)
                && start < earliest
                && written_end <= first
                && last[usize::from(n.pitch < p.split)] != Some(start)
            {
                continue;
            }
            let written = pattern
                .source_marks
                .get(&n.id)
                .filter(|s| s.gate == n.duration.0 && s.written > 0)
                .map_or(n.duration.0, |s| s.written);
            let finish = snap(n.start.0 + written).max(start + unit);
            if clean.is_none() && (finish.max(written_end) <= first || start >= end) {
                continue;
            }
            let mut note = WrittenNote::from_midi(n, start, finish, mark);
            if let Some(mark) = pattern.source_marks.get(&n.id) {
                note.source = mark.clone();
                note.raw.1 = written;
                if n.start.0 < lead && mark.grace > 0 {
                    note.end = 0;
                }
            }
            note.flat |= piano.map_or(layout.fifths, |p| p.fifths) < 0;
            notes.push(note);
        }
        if let Some(p) = clean {
            p.group(&mut notes, length);
        }
        for note in &mut notes {
            if note.mark.ticks > 0 {
                note.end = note.start + i64::from(note.mark.ticks);
            }
        }
        notes.retain(|n| (n.end > first || (first == 0 && n.source.grace > 0)) && n.start < end);
        notes
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::musical::{model::InstrumentId, time::Tick};

    #[test]
    fn infer_only_a_supported_triple_accompaniment() {
        for period in [3, 4, 6, 12] {
            let mut pattern = Pattern::new(Tick(48 * 1031)).unwrap();
            for i in 0..48 {
                let pitches: &[u8] = if i % period == 0 {
                    &[44, 68]
                } else {
                    &[56, 60, 63]
                };
                for (offset, &pitch) in pitches.iter().enumerate() {
                    pattern
                        .add_note(
                            InstrumentId(1),
                            Tick(i * 1031 + offset as i64 * 12),
                            Tick(420),
                            pitch,
                            82,
                        )
                        .unwrap();
                }
            }
            let reading = Reading::detect(&pattern, Meter::default());
            assert!(reading.piano.is_some());
            assert_eq!(reading.triple, matches!(period, 3 | 6));
            assert!(!Reading::detect(&pattern, Meter::new(6, 8).unwrap()).triple);
        }
    }

    #[test]
    fn a_melody_with_register_leaps_stays_on_one_staff() {
        let mut pattern = Pattern::new(Tick(24 * PPQ)).unwrap();
        for i in 0..24 {
            pattern
                .add_note(
                    InstrumentId(1),
                    Tick(i * PPQ),
                    Tick(480),
                    if i % 3 == 0 { 44 } else { 72 },
                    80,
                )
                .unwrap();
        }
        assert_eq!(
            Reading::detect(&pattern, Meter::default()),
            Reading::default()
        );
    }
}
