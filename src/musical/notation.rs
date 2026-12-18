//! Project a MIDI clip into LilyPond without quantizing the recorded performance.
use super::{
    model::{NoteEvent, NoteId, Pattern},
    note_expression::Articulation,
    time::{Meter, PPQ},
};
use std::fmt::Write;

const UNIT: i64 = PPQ / 32; // 128th note
const WHOLE: i64 = 4 * PPQ;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Score {
    pub meter: Meter,
    pub bass: bool,
    pub first: i64,
    pub end: i64,
    notes: Vec<WrittenNote>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct WrittenNote {
    id: NoteId,
    start: i64,
    end: i64,
    pitch: u8,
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

pub fn staff_step(pitch: u8) -> i32 {
    i32::from(pitch / 12) * 7 + [0, 0, 1, 1, 2, 3, 3, 4, 4, 5, 5, 6][usize::from(pitch % 12)]
}

pub fn midi_pitch(step: i32, accidental: i32) -> u8 {
    let octave = step.div_euclid(7);
    let natural = [0, 2, 4, 5, 7, 9, 11][step.rem_euclid(7) as usize];
    (octave * 12 + natural + accidental).clamp(0, 127) as u8
}

fn name(pitch: u8) -> String {
    let base = [
        "c", "cis", "d", "dis", "e", "f", "fis", "g", "gis", "a", "ais", "b",
    ][usize::from(pitch % 12)];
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
    /// A single bar for the interactive editor, or all bars for printing.
    pub fn new(pattern: &Pattern, meter: Meter, bass: bool, bar: Option<i64>) -> Self {
        let length = meter.ticks_per_bar();
        let last = (pattern.length().0 - 1) / length;
        let first = bar.unwrap_or(0).clamp(0, last) * length;
        let end = if bar.is_some() {
            first + length
        } else {
            (last + 1) * length
        };
        let snap = |tick: i64| ((tick + UNIT / 2) / UNIT) * UNIT;
        let mut notes = Vec::new();
        for n in pattern.notes() {
            let start = snap(n.start.0).min((pattern.length().0 - 1) / UNIT * UNIT);
            if start >= end {
                continue;
            }
            let finish = snap(n.start.0 + n.duration.0).max(start + UNIT);
            if finish <= first {
                continue;
            }
            notes.push(WrittenNote::from_midi(n, start, finish));
        }
        notes.sort_by_key(|n| (n.start, n.end, n.pitch, n.id));
        Self {
            meter,
            bass,
            first,
            end,
            notes,
        }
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
        out.push_str("}\n\\new Staff {\n");
        if interactive {
            out.push_str("\\override Staff.StaffSymbol.output-attributes = #'((id . \"staff\"))\n");
        }
        let clef = if self.bass { "bass" } else { "treble" };
        writeln!(out, "\\clef {clef} \\time {} <<", self.meter.label()).unwrap();
        let voices = self.voices()?;
        for (index, voice) in voices.iter().enumerate() {
            out.push_str("\\new Voice { ");
            if voices.len() > 1 {
                out.push_str(
                    [
                        "\\voiceOne ",
                        "\\voiceTwo ",
                        "\\voiceThree ",
                        "\\voiceFour ",
                    ][index],
                );
            }
            let mut cursor = self.first;
            for chord in voice {
                let head = chord[0];
                let start = head.start.max(self.first);
                write_span(&mut out, cursor, start, bar, &[], index == 0, interactive);
                cursor = head.end.min(self.end);
                write_span(&mut out, start, cursor, bar, chord, index == 0, interactive);
            }
            write_span(
                &mut out,
                cursor,
                self.end,
                bar,
                &[],
                index == 0,
                interactive,
            );
            out.push_str("}\n");
        }
        if interactive {
            // Tiny markers provide exact screen coordinates even over empty rests.
            out.push_str("\\new Voice { \\override TextScript.Y-offset = #0 \\override TextScript.X-offset = #0 \\override TextScript.extra-spacing-width = #'(+inf.0 . -inf.0)\n");
            for tick in (0..bar).step_by((PPQ / 4) as usize) {
                writeln!(out,"s16-\\tweak output-attributes #'((id . \"t{tick}\")) ^\\markup \\draw-circle #0.001 #0.001 ##t").unwrap();
            }
            out.push_str("}\n");
        }
        out.push_str(">> }\n");
        Ok(out)
    }

    fn voices(&self) -> Result<Vec<Vec<Vec<&WrittenNote>>>, String> {
        let mut voices: Vec<Vec<Vec<&WrittenNote>>> = vec![vec![]];
        for note in &self.notes {
            if let Some(chord) =
                voices
                    .iter_mut()
                    .filter_map(|voice| voice.last_mut())
                    .find(|chord| {
                        let head = chord[0];
                        head.start == note.start
                            && head.end == note.end
                            && head.articulation == note.articulation
                            && head.dynamic == note.dynamic
                            && !chord.iter().any(|n| n.pitch == note.pitch)
                    })
            {
                chord.push(note);
            } else if let Some(voice) = voices
                .iter_mut()
                .find(|voice| voice.last().is_none_or(|chord| chord[0].end <= note.start))
            {
                voice.push(vec![note]);
            } else if voices.len() < 4 {
                voices.push(vec![vec![note]]);
            } else {
                return Err("More than four independent voices in this staff".into());
            }
        }
        Ok(voices)
    }
}

impl WrittenNote {
    fn from_midi(n: &NoteEvent, start: i64, end: i64) -> Self {
        Self {
            id: n.id,
            start,
            end,
            pitch: n.pitch,
            articulation: n.expression.articulation,
            dynamic: n.expression.show_dynamic.then(|| dynamic(n.velocity)),
        }
    }
}

fn write_span(
    out: &mut String,
    mut tick: i64,
    end: i64,
    bar: i64,
    chord: &[&WrittenNote],
    primary: bool,
    interactive: bool,
) {
    while tick < end {
        let remaining = (end - tick).min(bar - tick % bar);
        let mut denominator = 1;
        while WHOLE / denominator > remaining {
            denominator *= 2;
        }
        let ticks = WHOLE / denominator;
        let dotted = ticks >= UNIT * 2 && ticks * 3 / 2 <= remaining;
        let duration = if dotted { ticks * 3 / 2 } else { ticks };
        if chord.is_empty() {
            out.push(if primary { 'r' } else { 's' });
        } else {
            if chord.len() > 1 {
                out.push('<');
            }
            for n in chord {
                if interactive {
                    write!(
                        out,
                        "\\tweak output-attributes #'((id . \"n{}-{tick}\")) ",
                        n.id.0
                    )
                    .unwrap();
                }
                out.push_str(&name(n.pitch));
                if chord.len() > 1 {
                    out.push(' ');
                }
            }
            if chord.len() > 1 {
                out.push('>');
            }
        }
        write!(out, "{denominator}").unwrap();
        if dotted {
            out.push('.');
        }
        if let Some(head) = chord.first() {
            if head.start == tick {
                out.push_str(match head.articulation {
                    Articulation::Normal => "",
                    Articulation::Staccato => "-.",
                    Articulation::Accent => "->",
                });
                if let Some(mark) = head.dynamic {
                    write!(out, "\\{mark}").unwrap();
                }
            }
            if tick + duration < end {
                out.push('~');
            }
        }
        out.push(' ');
        tick += duration;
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
        let bar = Score::new(&pattern, Meter::default(), false, Some(1))
            .lilypond(true)
            .unwrap();
        for n in pattern.notes() {
            assert!(bar.contains(&format!("\"n{}-{}", n.id.0, 4 * PPQ)));
        }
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
