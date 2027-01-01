//! Meter-aware reading of a single performed part. Keep the notes in source
//! time for playback. Only the written projection shares attacks and releases.
use super::{Meter, NoteEvent, PPQ, Pattern, Reading, Score, UNIT, WHOLE, WrittenNote};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Performance {
    pub(crate) pulse: i64,
    pub(crate) division: u8,
}

fn chord_len(notes: &[NoteEvent], window: i64) -> usize {
    let mut pitches = 0u128;
    for (i, n) in notes.iter().enumerate() {
        let bit = 1u128 << n.pitch;
        if n.start.0 - notes[0].start.0 > window || pitches & bit != 0 {
            return i;
        }
        pitches |= bit;
    }
    notes.len()
}

impl Performance {
    pub fn new(pulse: i64, division: u8) -> Option<Self> {
        ((PPQ * 2 / 3..=PPQ * 8 / 5).contains(&pulse) && matches!(division, 8 | 16 | 32))
            .then_some(Self { pulse, division })
    }
    pub fn division(self) -> u8 {
        self.division
    }
    pub fn pulse(self) -> i64 {
        self.pulse
    }
    pub fn unit(self) -> i64 {
        WHOLE / i64::from(self.division)
    }

    // Give a six-note strum one vote, just like a single melody note.
    // Bound analysis to the beginning of the take, outside the audio thread.
    pub fn analyze(pattern: &Pattern) -> Self {
        let mut times = Vec::new();
        let mut notes = pattern.notes();
        while !notes.is_empty() && times.len() < 384 {
            let n = chord_len(notes, PPQ / 12);
            times.push(notes[n / 2].start.0);
            notes = &notes[n..];
        }
        let mut pulse = PPQ;
        if times.len() >= 8
            && times[times.len() - 1] - times[0] >= PPQ * 4
            && pattern.import_timing().bpm().is_none()
        {
            // Prefer the project clock. Accept a different one only if it
            // explains a substantial majority of attacks across several beats.
            let cost = |p: i64| {
                let mut total = 0.;
                let mut aligned = 0;
                let mut beats = [0usize; 2];
                for &at in &times {
                    let x = at as f64 * 4. / p as f64;
                    let q = x.round();
                    let error = (x - q).abs();
                    aligned += usize::from(error <= 0.32);
                    if error <= 0.32 && q as i64 % 4 == 0 {
                        beats[(q as usize / 4) % 2] += 1;
                    }
                    total += error.min(0.4).powi(2)
                        + match q as i64 % 4 {
                            0 => 0.,
                            2 => 0.008,
                            _ => 0.058,
                        };
                }
                // Double-time can explain the same attacks with shorter gaps,
                // but all of its strong attacks then skip every other beat.
                if p != PPQ
                    && beats[0].max(beats[1]) >= 6
                    && beats[0].min(beats[1]) * 5 < beats[0].max(beats[1])
                {
                    total += 0.022 * beats[0].abs_diff(beats[1]) as f64;
                }
                (
                    total / times.len() as f64 + 0.022 * (p as f64 / PPQ as f64 - 1.).abs(),
                    aligned,
                )
            };
            let (nominal, _) = cost(PPQ);
            let mut best = nominal * 0.55;
            for trial in PPQ * 2 / 3..=PPQ * 8 / 5 {
                let (error, aligned) = cost(trial);
                if error < best && error < 0.060 && aligned * 5 >= times.len() * 4 {
                    best = error;
                    pulse = trial;
                }
            }
        }
        let mut result = Self {
            pulse,
            division: 16,
        };
        let on_eighth = |&at: &i64| {
            let x = at as f64 * 2. / pulse as f64;
            (x - x.round()).abs() <= 0.20
        };
        if times.iter().all(on_eighth) {
            result.division = 8;
        }
        if times.windows(2).any(|w| w[1] - w[0] < pulse * 3 / 16) {
            result.division = 32;
        }
        result
    }

    pub fn eligible(pattern: &Pattern) -> bool {
        pattern.original_ly.is_none()
            && pattern.source_marks.is_empty()
            && pattern.tempo_changes.is_empty()
            && pattern.meter_changes.is_empty()
            && pattern.source_layout.pickup == 0
            && pattern.source_layout.lead == 0
            && !pattern.import_timing().performed
    }

    fn detect(pattern: &Pattern) -> Option<Self> {
        let notes = pattern.notes();
        if notes.len() < 2 || !Self::eligible(pattern) {
            return None;
        }
        // Preserve exact programming, even very short figures, and existing
        // tuplet recovery. An isolated short MIDI gate is not a triplet.
        if notes
            .iter()
            .all(|n| n.start.0 % UNIT == 0 && n.duration.0 % UNIT == 0)
            || notes.windows(2).any(|w| {
                let d = w[0].duration.0;
                matches!(d, 40 | 80 | 160 | 320 | 640 | 1280)
                    && w[1].start.0 - w[0].start.0 == d
                    && w[1].duration.0 == d
            })
        {
            return None;
        }
        Some(Self::analyze(pattern))
    }

    fn scale(tick: i64, to: i64, from: i64) -> i64 {
        ((i128::from(tick) * i128::from(to) + i128::from(from / 2)) / i128::from(from))
            .min(i128::from(i64::MAX)) as i64
    }
    fn written(self, tick: i64) -> i64 {
        Self::scale(tick, PPQ, self.pulse)
    }
    fn snap(self, tick: i64) -> i64 {
        let unit = self.unit();
        (self.written(tick).saturating_add(unit / 2) / unit) * unit
    }

    pub(super) fn project(
        self,
        pattern: &Pattern,
        first: i64,
        end: i64,
        clip_end: i64,
    ) -> Vec<WrittenNote> {
        let mut written = Vec::new();
        let mut notes = pattern.notes();
        let unit = self.unit();
        let last = (clip_end - 1) / unit * unit;
        let window = (self.pulse / 12).min(Self::scale(unit, self.pulse, PPQ) / 2);
        let mut previous = None;
        let mut count = chord_len(notes, window);
        while !notes.is_empty() {
            let (chord, rest) = notes.split_at(count);
            notes = rest;
            let center = chord[count / 2].start.0;
            let mut start = self.snap(center).min(last);
            // Do not collapse a trill, a repeated pitch or a fast arpeggio.
            if let Some(t) = previous
                && start <= t
            {
                start = (self.written(center) / UNIT * UNIT)
                    .max(t + UNIT)
                    .min((clip_end - 1) / UNIT * UNIT);
            }
            previous = Some(start);
            if start >= end {
                break;
            }
            count = chord_len(notes, window);
            let next = if count > 0 {
                self.snap(notes[count / 2].start.0).min(last + unit)
            } else {
                last + unit
            };
            let shortest = chord.iter().map(|n| n.duration.0).min().unwrap();
            let longest = chord.iter().map(|n| n.duration.0).max().unwrap();
            // A late key-up does not create another voice. Long independent
            // sustains still get their own stem, even within a chord.
            let together = longest - shortest <= self.pulse / 5;
            let typical = shortest + (longest - shortest) / 2;
            for n in chord {
                let gate = self.written(if together { typical } else { n.duration.0 });
                let mut duration = ((gate + unit / 2) / unit).max(1) * unit;
                let gap = next - start;
                if gap > 0 && gate <= gap + unit.min(PPQ / 4) {
                    if duration >= gap || (gap - duration <= unit && gate * 2 >= gap) {
                        duration = gap;
                    } else if unit == PPQ / 4
                        && gate >= PPQ / 4
                        && gap >= PPQ / 2
                        && start % (PPQ / 2) == 0
                    {
                        duration = ((gate + PPQ / 4) / (PPQ / 2)).max(1) * (PPQ / 2);
                        duration = duration.min(gap);
                    }
                }
                let mark = pattern.score_mark(n.id);
                let finish = start
                    + if mark.ticks > 0 {
                        i64::from(mark.ticks)
                    } else {
                        duration
                    };
                if finish <= first {
                    continue;
                }
                let mut note = WrittenNote::from_midi(n, start, finish, mark);
                note.flat |= pattern.source_layout.fifths < 0;
                written.push(note);
            }
        }
        written
    }
}

impl Reading {
    pub fn for_clip(pattern: &Pattern, meter: Meter) -> Self {
        let mut reading = Self::detect(pattern, meter);
        if reading.piano.is_none() {
            reading.performance = Performance::detect(pattern);
        }
        reading
    }
    pub fn written(self, tick: i64) -> i64 {
        if let Some(p) = self.performance {
            p.written(tick)
        } else {
            self.piano.map_or(tick, |p| p.written(tick))
        }
    }
    pub fn source(self, tick: i64) -> i64 {
        if let Some(p) = self.performance {
            Performance::scale(tick, p.pulse, PPQ)
        } else {
            self.piano.map_or(tick, |p| p.source(tick))
        }
    }
    pub fn attack(self, tick: i64) -> i64 {
        self.performance
            .map_or_else(|| Score::attack(tick, self.piano), |p| p.snap(tick))
    }
    pub fn length(self, pattern: &Pattern, meter: Meter) -> i64 {
        let full = self.written(pattern.length().0).max(1);
        let Some(p) = self.performance.filter(|p| p.pulse != PPQ) else {
            return full;
        };
        let bar = meter.ticks_per_bar();
        let boundary = full / bar * bar;
        if boundary > 0
            && full % bar != 0
            && pattern.notes().iter().all(|n| {
                p.snap(n.start.0) < boundary
                    && p.snap(n.start.0 + n.duration.0) <= boundary
                    && p.snap(n.start.0) + i64::from(pattern.score_mark(n.id).ticks) <= boundary
            })
        {
            boundary
        } else {
            full
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::musical::{model::InstrumentId, time::Tick};

    fn add(p: &mut Pattern, t: i64, d: i64, key: u8) {
        p.add_note(InstrumentId(1), Tick(t), Tick(d), key, 84)
            .unwrap();
    }

    #[test]
    fn human_chords_share_stems_and_keep_every_original_key() {
        let mut p = Pattern::new(Tick(4 * PPQ)).unwrap();
        for t in [0, PPQ / 2] {
            for (offset, d, key) in [(7, 358, 60), (23, 404, 64), (37, 322, 67)] {
                add(&mut p, t + offset, d, key);
            }
        }
        let before = p.clone();
        let meter = Meter::default();
        let r = Reading::for_clip(&p, meter);
        assert_eq!(r.performance, Performance::new(PPQ, 8));
        let score = Score::read(&p, meter, None, r);
        let ly = score.lilypond(false).unwrap();
        assert!(ly.contains("<c' e' g' >8 <c' e' g' >8"), "{ly}");
        assert_eq!(ly.matches("new Voice").count(), 1);
        assert_eq!(p, before);
        assert_eq!(score.notes.len(), 6);
    }

    #[test]
    fn stable_external_pulse_gives_identical_pages_and_full_score() {
        let mut p = Pattern::new(Tick(24 * PPQ)).unwrap();
        for i in 0..16 {
            let t = 1340 * i + 13 * (i % 3);
            add(&mut p, t, 480, 65);
            add(&mut p, t + 18, 520, 69);
            if i % 4 == 2 {
                add(&mut p, t + 1008, 243, 72);
            }
        }
        let meter = Meter::default();
        let r = Reading::for_clip(&p, meter);
        let perf = r.performance.unwrap();
        assert!(perf.pulse().abs_diff(1340) <= 4, "{perf:?}");
        assert_eq!(perf.division(), 16);
        assert_eq!(r.length(&p, meter), 16 * PPQ);
        let all = Score::read(&p, meter, None, r);
        let mut pages = Vec::new();
        for bar in 0..4 {
            pages.extend(Score::read(&p, meter, Some((bar, 1)), r).notes);
        }
        assert_eq!(all.notes, pages);
        assert_eq!(all.notes.len(), p.notes().len());
        for t in [PPQ, 4 * PPQ, 15 * PPQ] {
            assert!(r.source(r.written(t)).abs_diff(t) <= 1);
        }
    }

    #[test]
    fn fast_repeats_and_held_bass_keep_their_own_timing() {
        let mut p = Pattern::new(Tick(4 * PPQ)).unwrap();
        add(&mut p, 0, 1930, 55);
        for t in [9, 122, 244, 365] {
            add(&mut p, t, 96, 64);
        }
        let meter = Meter::default();
        let r = Reading::for_clip(&p, meter);
        assert_eq!(r.performance, Performance::new(PPQ, 32));
        let score = Score::read(&p, meter, None, r);
        assert_eq!(
            score.notes.iter().find(|n| n.pitch == 55).unwrap().end,
            2 * PPQ
        );
        assert_eq!(
            score
                .notes
                .iter()
                .filter(|n| n.pitch == 64)
                .map(|n| n.start)
                .collect::<Vec<_>>(),
            [0, 120, 240, 360]
        );
    }

    #[test]
    fn exact_programming_and_tuplets_keep_literal_reading() {
        for d in [30, 120, 320, 640] {
            let mut p = Pattern::new(Tick(4 * PPQ)).unwrap();
            for i in 0..3 {
                add(&mut p, d * i, d, 67);
            }
            assert_eq!(Reading::for_clip(&p, Meter::default()).performance, None);
        }
        assert!(Performance::new(0, 16).is_none());
        assert!(Performance::new(PPQ, 12).is_none());
    }
}
