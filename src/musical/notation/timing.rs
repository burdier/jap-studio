//! File timing belongs to the clip. Performance offsets only touch a playback copy.
use super::{Meter, PPQ, Pattern, Piano};
use crate::musical::time::Tempo;

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct ImportTiming {
    pub milli_bpm: u32,
    pub meter: Option<Meter>,
    pub key: Option<(i8, bool)>,
    /// Thousandths of a quarter. Zero means no swing instruction.
    pub swing: u16,
    pub performed: bool,
}
impl ImportTiming {
    pub fn bpm(self) -> Option<f64> {
        (self.milli_bpm != 0).then_some(self.milli_bpm as f64 / 1000.)
    }
    pub(crate) fn tempo(&mut self, t: Tempo) {
        self.milli_bpm = (t.bpm() * 1000.).round() as u32;
    }
    pub fn scale(self) -> Option<(u8, bool)> {
        self.key
            .map(|(k, m)| ((7 * k + if m { 9 } else { 0 }).rem_euclid(12) as u8, m))
    }
    pub(crate) fn finish(&mut self, pattern: &Pattern) {
        if self.key.is_none() && pattern.notes().len() >= 3 {
            let k = Piano::analyze(pattern).fifths;
            let root = (7 * k).rem_euclid(12) as u8;
            let tonic = pattern.notes().last().unwrap().pitch % 12;
            self.key = Some((k, tonic == (root + 9) % 12));
        }
        // One offbeat per quarter, at least three consistent pairs. A complete
        // triplet or a lone delayed attack is not evidence of swing.
        let mut pairs = Vec::new();
        let mut straight = 0;
        let mut notes = pattern.notes();
        while let Some(first) = notes.first() {
            let beat = first.start.0 / PPQ;
            let n = notes.partition_point(|p| p.start.0 / PPQ == beat);
            let mut times = notes[..n].iter().map(|p| p.start.0 % PPQ);
            let start = times.next().unwrap();
            if start <= PPQ / 20
                && let Some(off) = times.find(|&x| x > PPQ / 10)
                && times.all(|t| t - off <= PPQ / 20)
            {
                if (PPQ * 56 / 100..=PPQ * 3 / 4).contains(&off) {
                    pairs.push(off);
                } else if off.abs_diff(PPQ / 2) < 48 {
                    straight += 1;
                }
            }
            notes = &notes[n..];
        }
        if pairs.len() >= 3 && pairs.len() > straight * 2 {
            pairs.sort_unstable();
            let mid = pairs[pairs.len() / 2];
            if pairs.iter().filter(|t| t.abs_diff(mid) < 48).count() * 4 >= pairs.len() * 3 {
                self.performed = true;
                self.swing = ((mid * 1000 + PPQ / 2) / PPQ) as u16;
            }
        }
    }
}

impl Pattern {
    pub fn import_timing(&self) -> ImportTiming {
        self.source_layout.timing
    }
    pub fn set_swing(&mut self, value: u16) {
        if !self.source_layout.timing.performed {
            self.source_layout.timing.swing = if value <= 500 { 0 } else { value.min(750) };
        }
    }
    pub(crate) fn swing_playback(&mut self, offset: i64) {
        let timing = self.import_timing();
        if timing.performed || timing.swing <= 500 {
            return;
        }
        let shift = (PPQ * i64::from(timing.swing) + 500) / 1000 - PPQ / 2;
        let len = self.length().0;
        // Only displace exact eighth boundaries in binary beats. Protect
        // sixteenths, written triplets, and already performed offbeats.
        let mut busy = std::collections::HashSet::new();
        for n in &self.notes {
            let t = n.start.0 + offset;
            if t % (PPQ / 2) != 0 {
                busy.insert(t / PPQ);
            }
        }
        let warp = |t: i64| {
            let pos = t + offset;
            if pos % PPQ == PPQ / 2 && !busy.contains(&(pos / PPQ)) {
                (t + shift).min(len)
            } else {
                t
            }
        };
        for n in &mut self.notes {
            let start = n.start.0;
            let end = start + n.duration.0;
            let new_end = warp(end);
            n.start.0 = warp(start).min(new_end - 1);
            n.duration.0 = new_end - n.start.0;
        }
        self.notes.sort_by_key(|n| (n.start, n.pitch, n.id));
    }
}

// Integrate once per compilation, then seek in logarithmic time. The transport
// remains the reference BPM, so changing it scales all file tempi together.
impl Pattern {
    pub fn tempo_changes(&self) -> &[(i64, u32)] {
        &self.tempo_changes
    }
    pub(crate) fn tempo_segments(&self) -> Vec<(i64, f64, f64)> {
        let base = self.import_timing().milli_bpm;
        if base == 0 || self.tempo_changes.is_empty() {
            return Vec::new();
        }
        let mut segments = vec![(0, 0., 1.)];
        for &(tick, bpm) in &self.tempo_changes {
            let &(at, elapsed, rate) = segments.last().unwrap();
            segments.push((
                tick,
                elapsed + (tick - at) as f64 * rate,
                base as f64 / bpm as f64,
            ));
        }
        segments
    }
    pub(crate) fn mapped_tick(segments: &[(i64, f64, f64)], tick: i64) -> f64 {
        let i = segments.partition_point(|s| s.0 <= tick);
        if i == 0 {
            return tick as f64;
        }
        let (at, elapsed, rate) = segments[i - 1];
        elapsed + (tick - at) as f64 * rate
    }
    pub fn performance_beats(&self) -> f64 {
        Self::mapped_tick(&self.tempo_segments(), self.length().0) / PPQ as f64
    }
}

impl super::Score {
    pub(super) fn write_changes(&self, out: &mut String) {
        use super::WHOLE;
        use std::fmt::Write;
        if self.tempos.iter().any(|(at, _)| *at > self.first) {
            out.push_str("{ ");
            let mut cursor = self.first;
            for &(at, bpm) in &self.tempos {
                if at > cursor {
                    write!(
                        out,
                        "s1*{}/{} \\tempo 4 = {} ",
                        at - cursor,
                        WHOLE,
                        ((bpm + 500) / 1000).max(1)
                    )
                    .unwrap();
                    cursor = at;
                }
            }
            out.push_str("}\n");
        }
        // An independent skip voice places time changes exactly even through sustained notes.
        if self.meters.iter().any(|(at, _)| *at > self.first) {
            out.push_str("{ ");
            let mut cursor = self.first;
            for &(at, meter) in &self.meters {
                if at > cursor {
                    write!(
                        out,
                        "s1*{}/{} \\time {} ",
                        at - cursor,
                        WHOLE,
                        meter.label()
                    )
                    .unwrap();
                    cursor = at;
                }
            }
            out.push_str("}\n");
        }
    }
}
