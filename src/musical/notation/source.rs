//! Per-note engraving information. Only plain syllables and typed properties reach the writer.
use super::{NoteId, Pattern, Piano, WrittenNote};
use std::fmt::Write;

#[derive(Default, Debug, PartialEq, Eq, Clone)]
pub(crate) struct SourceMark {
    pub voice: u8,
    pub grace: u16,
    pub lower: Option<bool>,
    pub syllable: String,
    pub breath: bool,
    pub upward: bool,
}

#[derive(Default, Debug, PartialEq, Eq, Clone, Copy)]
pub(crate) struct SourceLayout {
    pub timing: super::ImportTiming,
    pub fifths: i8,
    pub guitar: bool,
    pub pickup: i64,
}

impl SourceLayout {
    pub(super) fn key(self) -> &'static str {
        [
            "ces", "ges", "des", "aes", "ees", "bes", "f", "c", "g", "d", "a", "e", "b", "fis",
            "cis",
        ][(self.fifths.clamp(-7, 7) + 7) as usize]
    }
}

impl SourceMark {
    pub(crate) fn lyric(text: &str) -> Result<String, String> {
        if text.len() > 128
            || text
                .chars()
                .any(|c| c.is_control() || matches!(c, '\\' | '"'))
        {
            return Err("Invalid lyric text".into());
        }
        Ok(text.into())
    }
}

impl Pattern {
    pub fn score_lyric(&self, id: NoteId) -> Option<&str> {
        self.source_marks
            .get(&id)
            .map(|m| m.syllable.as_str())
            .filter(|s| !s.is_empty())
    }

    pub fn use_pitch_split(&mut self) {
        self.source_marks.retain(|_, m| {
            m.lower = None;
            *m != SourceMark::default()
        });
    }
}

impl WrittenNote {
    pub(super) fn lower(&self, p: Piano) -> bool {
        if !p.simplify
            && let Some(lower) = self.source.lower
        {
            lower
        } else {
            self.pitch < p.split
        }
    }
}

pub(super) fn vocal(voice: &[Vec<&WrittenNote>]) -> bool {
    voice
        .iter()
        .flatten()
        .any(|note| !note.source.syllable.is_empty())
}

pub(super) fn write_lyrics(out: &mut String, id: &str, voice: &[Vec<&WrittenNote>], first: i64) {
    write!(
        out,
        "\\new Lyrics \\lyricsto \"{id}\" {{ \\set ignoreMelismata = ##t "
    )
    .unwrap();
    for chord in voice {
        let lyric = chord
            .iter()
            .find(|n| n.start >= first && !n.source.syllable.is_empty());
        if let Some(note) = lyric {
            write!(out, "\"{}\" ", note.source.syllable).unwrap();
        } else {
            out.push_str("_ ");
        }
    }
    out.push_str("}\n");
}
