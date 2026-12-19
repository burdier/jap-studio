//! A closed set of LilyPond post-events. Project files never supply LilyPond source.
use super::{Articulation, NoteId, WrittenNote};
use std::fmt::Write;

// Bit positions are part of the project format. Append new signs, never reorder them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Sign {
    Staccato,
    Staccatissimo,
    Tenuto,
    Portato,
    Accent,
    Marcato,
    Trill,
    Mordent,
    Prall,
    Turn,
    InvertedTurn,
    Fermata,
    Arpeggio,
    One,
    Two,
    Three,
    Four,
    Five,
    Ppp,
    Pp,
    P,
    Mp,
    Mf,
    F,
    Ff,
    Fff,
    Sfz,
    Fp,
}

use Sign::*;

pub const TOUCH: &[Sign] = &[Staccato, Staccatissimo, Tenuto, Portato, Accent, Marcato];
pub const ORNAMENTS: &[Sign] = &[Trill, Mordent, Prall, Turn, InvertedTurn];
pub const FINGERS: &[Sign] = &[One, Two, Three, Four, Five];
pub const VOLUME: &[Sign] = &[Ppp, Pp, P, Mp, Mf, F, Ff, Fff, Sfz, Fp];

impl Sign {
    pub fn command(self) -> &'static str {
        match self {
            Staccato => "\\staccato",
            Staccatissimo => "\\staccatissimo",
            Tenuto => "\\tenuto",
            Portato => "\\portato",
            Accent => "\\accent",
            Marcato => "\\marcato",
            Trill => "\\trill",
            Mordent => "\\mordent",
            Prall => "\\prall",
            Turn => "\\turn",
            InvertedTurn => "\\reverseturn",
            Fermata => "\\fermata",
            Arpeggio => "\\arpeggio",
            One => "-1",
            Two => "-2",
            Three => "-3",
            Four => "-4",
            Five => "-5",
            Ppp => "\\ppp",
            Pp => "\\pp",
            P => "\\p",
            Mp => "\\mp",
            Mf => "\\mf",
            F => "\\f",
            Ff => "\\ff",
            Fff => "\\fff",
            Sfz => "\\sfz",
            Fp => "\\fp",
        }
    }

    fn bit(self) -> u32 {
        1 << (self as u8)
    }
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Signs(u32);

impl Signs {
    pub fn contains(self, sign: Sign) -> bool {
        self.0 & sign.bit() != 0
    }
    pub(crate) fn bits(self) -> i64 {
        self.0.into()
    }
    pub(crate) fn restore(bits: i64) -> Result<Self, String> {
        let signs = Self(u32::try_from(bits).map_err(|_| "Invalid notation marks")?);
        if signs.0 >= Fp.bit() * 2
            || [TOUCH, ORNAMENTS, FINGERS, VOLUME]
                .iter()
                .any(|family| family.iter().filter(|&&s| signs.contains(s)).count() > 1)
        {
            return Err("Invalid notation marks".into());
        }
        Ok(signs)
    }
    pub(crate) fn set(&mut self, sign: Sign, on: bool) {
        for family in [TOUCH, ORNAMENTS, FINGERS, VOLUME] {
            if family.contains(&sign) {
                for other in family {
                    self.0 &= !other.bit();
                }
            }
        }
        if on {
            self.0 |= sign.bit();
        } else {
            self.0 &= !sign.bit();
        }
    }
    pub(super) fn finger(self) -> &'static str {
        self.pick(FINGERS).map_or("", Sign::command)
    }
    fn pick(self, group: &[Sign]) -> Option<Sign> {
        group.iter().copied().find(|&s| self.contains(s))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Line {
    Crescendo,
    Diminuendo,
    Pedal,
}

#[derive(Clone, Copy, Default)]
pub(super) struct Lines {
    pub swell: Option<(NoteId, bool)>,
    pub end_swell: bool,
    pub pedal: Option<NoteId>,
    pub end_pedal: bool,
}

pub(super) fn write_marks(out: &mut String, chord: &[&WrittenNote], lines: Lines) {
    let head = chord[0];
    let mut signs = Signs::default();
    for note in chord {
        signs.0 |= note.mark.signs.0;
    }
    if chord.len() == 1 {
        out.push_str(signs.finger());
    }
    if let Some(touch) = signs.pick(TOUCH) {
        if head.source.upward && touch == Sign::Accent {
            out.push('^');
        }
        out.push_str(touch.command());
    } else {
        out.push_str(match head.articulation {
            Articulation::Normal => "",
            Articulation::Staccato => "-.",
            Articulation::Accent => "->",
        });
    }
    if let Some(ornament) = signs.pick(ORNAMENTS) {
        out.push_str(ornament.command());
    }
    if signs.contains(Fermata) {
        out.push_str(Fermata.command());
    }
    if chord.len() > 1 && signs.contains(Arpeggio) {
        out.push_str(Arpeggio.command());
    }
    if let Some(dynamic) = signs.pick(VOLUME) {
        out.push_str(dynamic.command());
    } else if let Some(mark) = head.dynamic {
        write!(out, "\\{mark}").unwrap();
    } else if lines.end_swell {
        out.push_str("\\!");
    }
    if let Some((_, up)) = lines.swell {
        out.push_str(if up { "\\<" } else { "\\>" });
    }
    if lines.end_pedal {
        out.push_str("\\sustainOff");
    }
    if lines.pedal.is_some() {
        out.push_str("\\sustainOn");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::musical::{
        model::{InstrumentId, Pattern},
        notation::{Score, ScoreEdit, ScoreEditError},
        time::{Meter, PPQ, Tick},
    };
    #[test]
    fn engraved_symbols_follow_their_note_and_never_change_its_gate() {
        let mut p = Pattern::new(Tick(8 * PPQ)).unwrap();
        let mut ids = Vec::new();
        for (beat, pitch) in [(0, 60), (0, 64), (1, 67), (3, 65), (4, 62)] {
            ids.push(
                p.add_note(InstrumentId(1), Tick(beat * PPQ), Tick(PPQ), pitch, 75)
                    .unwrap(),
            );
        }
        let a = ids[0];
        let b = ids[2];
        let c = ids[4];
        let original = p.clone();
        let score = |p: &Pattern| Score::new(p, Meter::default(), false, None);
        assert_eq!(
            score(&p).edit(&p, &[b], ScoreEdit::Sign(Arpeggio)),
            Err(ScoreEditError::Chord)
        );
        for (id, sign) in [
            (a, One),
            (ids[1], Three),
            (a, Arpeggio),
            (a, P),
            (b, Staccato),
            (b, Tenuto),
            (b, Trill),
            (c, Fermata),
        ] {
            p = score(&p).edit(&p, &[id], ScoreEdit::Sign(sign)).unwrap();
        }
        for kind in [Line::Crescendo, Line::Pedal] {
            p = score(&p).edit(&p, &[c, a], ScoreEdit::Line(kind)).unwrap();
        }
        let full = score(&p).lilypond(false).unwrap();
        assert!(full.contains("<c'-1 e'-3 >4\\arpeggio\\p\\<\\sustainOn"));
        assert!(full.contains("g'4\\tenuto\\trill"));
        assert!(full.contains("d'4\\fermata\\!\\sustainOff"));
        let short = Score::new(&p, Meter::default(), false, Some((0, 1)))
            .lilypond(true)
            .unwrap();
        assert!(!short.contains("\\sustainOn") && !short.contains("\\<"));
        let interactive = score(&p).lilypond(true).unwrap();
        for mark in [
            "\\arpeggio",
            "\\tenuto",
            "\\trill",
            "\\fermata",
            "\\sustainOn",
            "\\sustainOff",
            "\\<",
            "\\!",
        ] {
            assert_eq!(interactive.matches(mark).count(), 1);
        }
        assert_eq!(p.notes(), original.notes());
        assert_eq!(
            score(&p).edit(&p, &ids, ScoreEdit::Reset).unwrap(),
            original
        );
        p.remove_note(c).unwrap();
        assert_eq!(p.score_mark(a).swell, None);
        assert_eq!(p.score_mark(a).pedal_to, None);
    }
}
