//! Project a MIDI clip into LilyPond without quantizing the recorded performance.
use super::{
    model::{NoteEvent, NoteId, Pattern},
    note_expression::Articulation,
    time::{Meter, PPQ},
};
use std::fmt::Write;
mod edit;
pub use edit::{ScoreEdit, ScoreEditError, ScoreMark, Tie};
mod piano;
mod reading;
pub use reading::{Reading, ScoreSetup, SystemBars};
mod timing;
pub use timing::ImportTiming;
mod rhythm;
mod signs;
mod source;
pub use piano::Piano;
use rhythm::write_voice;
pub use signs::{FINGERS, Line, ORNAMENTS, Sign, Signs, TOUCH, VOLUME};
pub(crate) use source::{SourceLayout, SourceMark};

const UNIT: i64 = PPQ / 32; // 128th note
const WHOLE: i64 = 4 * PPQ;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Score {
    pub meter: Meter,
    pub bass: bool,
    pub piano: Option<Piano>,
    pub first: i64,
    pub end: i64,
    layout: SourceLayout,
    notes: Vec<WrittenNote>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct WrittenNote {
    id: NoteId,
    start: i64,
    end: i64,
    pitch: u8,
    raw: (i64, i64),
    flat: bool,
    mark: ScoreMark,
    source: SourceMark,
    articulation: Articulation,
    dynamic: Option<&'static str>,
}

pub const DYNAMICS: [(&str, u8); 6] = [
    ("pp", 32),
    ("p", 48),
    ("mp", 64),
    ("mf", 80),
    ("f", 100),
    ("ff", 120),
];

pub fn dynamic(velocity: u8) -> &'static str {
    DYNAMICS
        .iter()
        .min_by_key(|(_, v)| v.abs_diff(velocity))
        .unwrap()
        .0
}

pub fn staff_step(pitch: u8, flat: bool) -> i32 {
    let steps = if flat {
        [0, 1, 1, 2, 2, 3, 4, 4, 5, 5, 6, 6]
    } else {
        [0, 0, 1, 1, 2, 3, 3, 4, 4, 5, 5, 6]
    };
    i32::from(pitch / 12) * 7 + steps[usize::from(pitch % 12)]
}

pub fn midi_pitch(step: i32, accidental: i32) -> u8 {
    let octave = step.div_euclid(7);
    let natural = [0, 2, 4, 5, 7, 9, 11][step.rem_euclid(7) as usize];
    (octave * 12 + natural + accidental).clamp(0, 127) as u8
}

fn name(pitch: u8, flat: bool) -> String {
    let names = if flat {
        [
            "c", "des", "d", "ees", "e", "f", "ges", "g", "aes", "a", "bes", "b",
        ]
    } else {
        [
            "c", "cis", "d", "dis", "e", "f", "fis", "g", "gis", "a", "ais", "b",
        ]
    };
    let base = names[usize::from(pitch % 12)];
    let octaves = i32::from(pitch / 12) - 4;
    format!(
        "{base}{}",
        if octaves >= 0 {
            "'".repeat(octaves as usize)
        } else {
            ",".repeat((-octaves) as usize)
        }
    )
}

impl Score {
    pub fn guitar_clef(&self) -> bool {
        self.layout.guitar && self.piano.is_none() && !self.bass
    }
    /// Selection follows the same written attack as engraving, including attacks
    /// just before a barline that round onto the following downbeat.
    pub fn attack(tick: i64, piano: Option<Piano>) -> i64 {
        let unit = if piano.is_some_and(|p| p.simplify) {
            PPQ / 2
        } else {
            UNIT
        };
        let written = piano.map_or(tick, |p| p.written(tick));
        (written + unit / 2) / unit * unit
    }

    /// The editor specifies (first bar, bar count). Printing uses the entire clip.
    pub fn new(pattern: &Pattern, meter: Meter, bass: bool, window: Option<(i64, i64)>) -> Self {
        Self::project(pattern, meter, bass, window, None)
    }

    pub fn project(
        pattern: &Pattern,
        meter: Meter,
        bass: bool,
        window: Option<(i64, i64)>,
        piano: Option<Piano>,
    ) -> Self {
        let length = meter.ticks_per_bar();
        let written = |tick| piano.map_or(tick, |p| p.written(tick));
        let clip_end = written(pattern.length().0).max(1);
        let last = (clip_end - 1) / length;
        let (start_bar, count) = window.unwrap_or((0, last + 1));
        let start_bar = start_bar.clamp(0, last);
        let first = start_bar * length;
        let end = (start_bar + count.clamp(1, last + 1 - start_bar)) * length;
        let mut layout = pattern.source_layout;
        let pickup = layout.pickup;
        if !(UNIT..length).contains(&pickup) || pickup % UNIT != 0 {
            layout.pickup = 0;
        }
        let end = if layout.pickup > 0 && end >= clip_end {
            pickup + ((clip_end - pickup).max(0) + length - 1) / length * length
        } else {
            end
        };
        let clean = piano.filter(|p| p.simplify);
        let unit = if clean.is_some() { PPQ / 2 } else { UNIT };
        let snap = |tick| Self::attack(tick, piano);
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
            let finish = snap(n.start.0 + n.duration.0).max(start + unit);
            if clean.is_none() && (finish.max(written_end) <= first || start >= end) {
                continue;
            }
            let mut note = WrittenNote::from_midi(n, start, finish, mark);
            if let Some(mark) = pattern.source_marks.get(&n.id) {
                note.source = mark.clone();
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
        notes.retain(|n| n.end > first && n.start < end);
        notes.sort_by_key(|n| (n.start, n.end, n.pitch, n.id));
        Self {
            meter,
            bass,
            piano,
            first,
            end,
            layout,
            notes,
        }
    }

    /// Existing heads are safe to hit while LilyPond works on newly added notes.
    pub fn additions_to(&self, previous: &Self) -> Option<Vec<(i64, u8, bool)>> {
        if (self.first, self.end, self.meter, self.bass)
            != (previous.first, previous.end, previous.meter, previous.bass)
            || self.layout != previous.layout
            || self.piano != previous.piano
            || self.notes.len() <= previous.notes.len()
        {
            return None;
        }
        let mut old = previous.notes.iter().peekable();
        let mut added = Vec::new();
        for n in &self.notes {
            if old.peek().copied() == Some(n) {
                old.next();
            } else {
                added.push((n.start.max(self.first), n.pitch, n.flat));
            }
        }
        old.next().is_none().then_some(added)
    }

    pub fn lilypond(&self, interactive: bool) -> Result<String, String> {
        let bar = self.meter.ticks_per_bar();
        if (self.end - self.first) / bar > 2048 || self.notes.len() > 32768 {
            return Err("Score too large to engrave".into());
        }
        let mut out = String::from("\\version \"2.24.0\"\n\\paper { tagline = ##f indent = 0\\mm ");
        if interactive {
            out.push_str("line-width = 165\\mm ragged-right = ##f ");
        }
        out.push_str("}\n");
        if self.piano.is_some() {
            out.push_str("\\new PianoStaff <<\n");
            self.write_staff(&mut out, interactive, false);
            self.write_staff(&mut out, interactive, true);
            out.push_str(">>\n");
        } else {
            self.write_staff(&mut out, interactive, self.bass);
        }
        Ok(out)
    }

    fn write_staff(&self, out: &mut String, interactive: bool, bass: bool) {
        let lower = self.piano.is_some() && bass;
        out.push_str("\\new Staff {\n");
        if interactive {
            let id = if lower { "lower" } else { "staff" };
            writeln!(out,"\\autoLineBreaksOff\n\\override Staff.StaffSymbol.output-attributes = #'((id . \"{id}\"))").unwrap();
        }
        let meta = self.layout.timing;
        if !lower && self.first == 0 {
            let label = if meta.swing > 500 { "\"Swing\" " } else { "" };
            if let Some(bpm) = meta.bpm() {
                writeln!(out, "\\tempo {label}4 = {:.0}", bpm).unwrap();
            } else if meta.swing > 500 {
                out.push_str("\\tempo \"Swing\" ");
            }
        }
        if let Some((k, true)) = meta.key
            && self.piano.is_none_or(|p| p.fifths == k.clamp(-5, 5))
        {
            let key = [
                "aes", "ees", "bes", "f", "c", "g", "d", "a", "e", "b", "fis", "cis", "gis", "dis",
                "ais",
            ][(k + 7) as usize];
            writeln!(out, "\\key {key} \\minor").unwrap();
        } else if let Some(piano) = self.piano {
            writeln!(out, "\\key {} \\major", piano.key()).unwrap();
        } else if self.layout.fifths != 0 {
            writeln!(out, "\\key {} \\major", self.layout.key()).unwrap();
        }
        let clef = if bass {
            "bass"
        } else if self.piano.is_none() && self.layout.guitar {
            "\"treble_8\""
        } else {
            "treble"
        };
        write!(out, "\\clef {clef} \\time {} ", self.meter.label()).unwrap();
        if self.layout.pickup > 0 {
            write!(out, "\\partial 1*{}/{} ", self.layout.pickup, WHOLE).unwrap();
        }
        out.push_str("<<\n");
        let voices = self.voices(bass);
        for (index, voice) in voices.iter().enumerate() {
            let id = format!("melody{}{}", usize::from(lower), index);
            let lyrics = source::vocal(voice);
            if lyrics {
                write!(out, "\\new Voice = \"{id}\" {{ ").unwrap();
            } else {
                out.push_str("\\new Voice { ");
            }
            if voice.iter().flatten().any(|n| n.source.upward) {
                out.push_str("\\dynamicUp ");
            }
            if index == 0
                && voices.len() > 1
                && voice.first().is_some_and(|c| c[0].source.voice == 1)
            {
                out.push_str("\\voiceOne ");
            }
            if index > 0 {
                // LilyPond's voice styles alternate stem directions and displace each
                // successive pair of columns. Continue that pattern past voiceFour.
                out.push_str(if index % 2 == 0 {
                    "\\voiceOne "
                } else {
                    "\\voiceTwo "
                });
                if index >= 2 {
                    write!(
                        out,
                        "\\override NoteColumn.horizontal-shift = #{} ",
                        index / 2
                    )
                    .unwrap();
                }
            }
            write_voice(self, out, voice, &voices[1..], index == 0, interactive);
            out.push_str("}\n");
            if lyrics {
                source::write_lyrics(out, &id, voice, self.first);
            }
        }
        if interactive && !lower {
            // Tiny markers provide exact screen coordinates even over empty rests.
            out.push_str("\\new Voice { \\override TextScript.Y-offset = #0 \\override TextScript.X-offset = #0 \\override TextScript.extra-spacing-width = #'(-0.10 . 0.70)\n");
            for tick in (0..self.end - self.first).step_by((PPQ / 4) as usize) {
                writeln!(out,"s16-\\tweak output-attributes #'((id . \"t{tick}\")) ^\\markup \\draw-circle #0.001 #0.001 ##t").unwrap();
            }
            out.push_str("}\n");
        }
        out.push_str(">> }\n");
    }

    fn voices(&self, bass: bool) -> Vec<Vec<Vec<&WrittenNote>>> {
        let mut voices: Vec<Vec<Vec<&WrittenNote>>> = vec![vec![]];
        for note in &self.notes {
            if self.piano.is_some_and(|p| note.lower(p) != bass) {
                continue;
            }
            if let Some(chord) =
                voices
                    .iter_mut()
                    .filter_map(|voice| voice.last_mut())
                    .find(|chord| {
                        let head = chord[0];
                        head.source.voice == note.source.voice
                            && head.start == note.start
                            && head.end == note.end
                            && (head.mark.tie == Tie::Separate) == (note.mark.tie == Tie::Separate)
                            && (head.mark.tie == Tie::Split) == (note.mark.tie == Tie::Split)
                            && head.articulation == note.articulation
                            && head.dynamic == note.dynamic
                            && !chord.iter().any(|n| n.pitch == note.pitch)
                    })
            {
                chord.push(note);
            } else if let Some(voice) = voices.iter_mut().find(|voice| {
                voice.last().is_none_or(|chord| {
                    chord[0].source.voice == note.source.voice && chord[0].end <= note.start
                })
            }) {
                voice.push(vec![note]);
            } else {
                voices.push(vec![vec![note]]);
            }
        }
        voices
    }
}

impl WrittenNote {
    fn from_midi(n: &NoteEvent, start: i64, end: i64, mark: ScoreMark) -> Self {
        Self {
            id: n.id,
            start,
            end,
            pitch: n.pitch,
            raw: (n.start.0, n.duration.0),
            flat: n.expression.prefer_flat,
            mark,
            source: Default::default(),
            articulation: n.expression.articulation,
            dynamic: n.expression.show_dynamic.then(|| dynamic(n.velocity)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::musical::{
        model::InstrumentId,
        scheduler::{EventKind, PreparedPattern},
        time::{Tick, TimeBase},
    };

    #[test]
    fn notation_preserves_chords_ties_and_unquantized_performance() {
        let mut pattern = Pattern::new(Tick(8 * PPQ)).unwrap();
        for pitch in [60, 64, 67] {
            pattern
                .add_note(InstrumentId(1), Tick(3 * PPQ + 3), Tick(2 * PPQ), pitch, 90)
                .unwrap();
        }
        let score = Score::new(&pattern, Meter::default(), false, None);
        let text = score.lilypond(false).unwrap();
        assert!(text.contains("<c' e' g' >4~ <c' e' g' >4"));
        assert_eq!(pattern.notes()[0].start, Tick(3 * PPQ + 3));
        let bar = Score::new(&pattern, Meter::default(), false, Some((1, 1)))
            .lilypond(true)
            .unwrap();
        for n in pattern.notes() {
            assert!(bar.contains(&format!("\"n{}-{}", n.id.0, 4 * PPQ)));
        }
    }

    #[test]
    fn flats_share_the_same_midi_pitch_as_sharps() {
        let mut pattern = Pattern::new(Tick(4 * PPQ)).unwrap();
        for (start, flat) in [(0, true), (PPQ, false)] {
            let id = pattern
                .add_note(InstrumentId(1), Tick(start), Tick(PPQ), 61, 80)
                .unwrap();
            pattern.set_flat_spelling(id, flat).unwrap();
        }
        let text = Score::new(&pattern, Meter::default(), false, None)
            .lilypond(false)
            .unwrap();
        assert!(text.contains("des'4 cis'4"));
        assert_eq!(staff_step(61, true), staff_step(62, false));
        assert_eq!(staff_step(61, false), staff_step(60, false));
    }

    #[test]
    fn cached_heads_are_valid_only_for_pure_additions() {
        let mut pattern = Pattern::new(Tick(4 * PPQ)).unwrap();
        let id = pattern
            .add_note(InstrumentId(1), Tick(PPQ), Tick(PPQ), 61, 80)
            .unwrap();
        let preview =
            |pattern: &Pattern| Score::new(pattern, Meter::default(), false, Some((0, 1)));
        let before = preview(&pattern);
        pattern
            .add_note(InstrumentId(1), Tick(0), Tick(PPQ), 64, 80)
            .unwrap();
        assert_eq!(
            preview(&pattern).additions_to(&before),
            Some(vec![(0, 64, false)])
        );
        pattern.set_flat_spelling(id, true).unwrap();
        assert_eq!(preview(&pattern).additions_to(&before), None);
    }

    #[test]
    fn piano_reading_maps_early_attacks_to_the_correct_measure() {
        let mut pattern = Pattern::new(Tick(28 * PPQ)).unwrap();
        for i in 0..24 {
            for (pitch, offset, duration) in [(48, 0, 960), (55, 12, 540), (72, 5, 470)] {
                pattern
                    .add_note(
                        InstrumentId(1),
                        Tick(i * 1030 + offset),
                        Tick(duration),
                        pitch,
                        80,
                    )
                    .unwrap();
            }
        }
        let mut hands = Piano::analyze(&pattern);
        assert!(hands.pulse().abs_diff(1030) <= 2);
        let meter = Meter::new(3, 4).unwrap();
        let score = Score::project(&pattern, meter, false, Some((2, 2)), Some(hands));
        let note = &pattern.notes()[18];
        assert!(
            score
                .notes
                .iter()
                .any(|n| n.id == note.id && n.start == score.first)
        );
        assert_eq!(Score::attack(note.start.0 - 8, Some(hands)), score.first);
        assert!(hands.source(score.first).abs_diff(note.start.0) < 16);
        hands.simplify = false;
        assert_eq!(hands.written(note.start.0), note.start.0);
    }

    #[test]
    fn written_articulations_change_only_the_performance() {
        let mut pattern = Pattern::new(Tick(4 * PPQ)).unwrap();
        for t in [0, PPQ] {
            pattern
                .add_note(InstrumentId(1), Tick(t), Tick(PPQ), 60, 100)
                .unwrap();
        }
        pattern.notes[0].expression.articulation = Articulation::Staccato;
        pattern.notes[1].expression.articulation = Articulation::Accent;
        pattern.notes[1].expression.show_dynamic = true;
        let text = Score::new(&pattern, Meter::default(), false, None)
            .lilypond(false)
            .unwrap();
        assert!(text.contains("c'4-. c'4->\\f"));
        let prepared =
            PreparedPattern::compile(&pattern, TimeBase::new(48000, 120.).unwrap()).unwrap();
        let events: Vec<_> = prepared.all_events().collect();
        assert_eq!(events[1].0, 12000);
        assert_eq!(events[2].1.kind, EventKind::NoteOn { velocity: 116 });
        assert_eq!(pattern.notes()[0].duration, Tick(PPQ));
    }
}
