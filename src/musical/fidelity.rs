//! Independent note comparison. Do not quantize, deduplicate or clamp through the DAW importer.
use super::{model::Pattern, time::PPQ};
use midly::{MidiMessage, Smf, Timing, TrackEventKind};
use std::collections::{HashMap, VecDeque};

/// Start, pitch, length in project ticks.
pub type Event = (i64, u8, i64);

pub fn events(pattern: &Pattern) -> Vec<Event> {
    pattern
        .notes()
        .iter()
        .map(|n| (n.start.0, n.pitch, n.duration.0))
        .collect()
}

pub fn midi(bytes: &[u8]) -> Result<Vec<Event>, String> {
    let smf = Smf::parse(bytes).map_err(|e| e.to_string())?;
    let Timing::Metrical(ppq) = smf.header.timing else {
        return Err("SMPTE timing".into());
    };
    let unit = i64::from(ppq.as_int());
    if unit == 0 {
        return Err("Invalid MIDI resolution".into());
    }
    let mut notes = Vec::new();
    for track in smf.tracks {
        let mut active: HashMap<_, VecDeque<i64>> = HashMap::new();
        let mut tick = 0i64;
        for e in track {
            tick += i64::from(e.delta.as_int());
            let TrackEventKind::Midi { channel, message } = e.kind else {
                continue;
            };
            let (pitch, on) = match message {
                MidiMessage::NoteOn { key, vel } => (key.as_int(), vel.as_int() != 0),
                MidiMessage::NoteOff { key, .. } => (key.as_int(), false),
                _ => continue,
            };
            let time = (tick.checked_mul(PPQ).ok_or("MIDI time overflow")? + unit / 2) / unit;
            let queue = active.entry((channel, pitch)).or_default();
            if on {
                queue.push_back(time)
            } else {
                let start = queue.pop_front().ok_or("Unmatched MIDI release")?;
                notes.push((start, pitch, time - start));
            }
        }
        if active.values().any(|v| !v.is_empty()) {
            return Err("Unfinished MIDI note".into());
        }
    }
    if notes.is_empty() {
        return Err("No MIDI notes".into());
    }
    Ok(notes)
}

#[derive(Debug, Default)]
pub struct Comparison {
    pub expected: usize,
    pub actual: usize,
    pub attacks: usize,
    pub exact: usize,
    pub missing: Vec<Event>,
    pub extra: Vec<Event>,
}
pub fn compare(a: &[Event], b: &[Event]) -> Comparison {
    let mut c = Comparison {
        expected: a.len(),
        actual: b.len(),
        ..Default::default()
    };
    let mut counts = HashMap::new();
    let mut attacks = HashMap::new();
    for &(t, p, d) in b {
        *counts.entry((t, p, d)).or_insert(0usize) += 1;
        *attacks.entry((t, p)).or_insert(0usize) += 1;
    }
    for &(t, p, d) in a {
        if let Some(n) = attacks.get_mut(&(t, p)).filter(|n| **n > 0) {
            *n -= 1;
            c.attacks += 1;
        }
        if let Some(n) = counts.get_mut(&(t, p, d)).filter(|n| **n > 0) {
            *n -= 1;
            c.exact += 1;
        } else {
            c.missing.push((t, p, d));
        }
    }
    for (e, count) in counts {
        c.extra.extend(std::iter::repeat_n(e, count));
    }
    c.missing.sort_unstable();
    c.extra.sort_unstable();
    c
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn duplicate_notes_and_changed_releases_are_not_exact() {
        let a = [(0, 60, 480), (0, 60, 480), (960, 62, 120)];
        let b = [(960, 62, 100), (0, 60, 480), (480, 61, 480)];
        let c = compare(&a, &b);
        assert_eq!((c.attacks, c.exact), (2, 1));
        assert_eq!(c.missing, [(0, 60, 480), (960, 62, 120)]);
        assert_eq!(c.extra, [(480, 61, 480), (960, 62, 100)]);
    }
}

impl Pattern {
    pub fn original_lilypond(&self) -> Option<&str> {
        self.original_ly.as_deref()
    }
}
impl Comparison {
    pub fn matches_all(&self) -> bool {
        self.expected > 0 && self.expected == self.actual && self.exact == self.expected
    }
    pub fn summary(&self) -> String {
        format!(
            "{} / {} exact · {} attacks matched · {} rendered · {} missing · {} extra",
            self.exact,
            self.expected,
            self.attacks,
            self.actual,
            self.missing.len(),
            self.extra.len()
        )
    }
    pub fn details(&self, bar: i64) -> String {
        use std::fmt::Write;
        let mut message = self.summary();
        message.push_str(
            "\nChanged durations appear as a missing and an extra event. Ticks at 960 PPQ.\n",
        );
        for (label, notes) in [
            ("Expected only", &self.missing),
            ("Actual only", &self.extra),
        ] {
            for &(t, p, d) in notes {
                let _ = writeln!(
                    message,
                    "{label} · bar {} · tick {t} · MIDI {p} · duration {d}",
                    1 + t / bar.max(1)
                );
            }
        }
        message
    }
}
