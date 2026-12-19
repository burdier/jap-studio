//! Lyrics attach to note identities on the named voice and never create a sounding part.
use super::{Reader, Voice, unquote};
use crate::musical::notation::SourceMark;

impl Reader<'_> {
    pub(super) fn syllables(&mut self) -> Result<Vec<String>, String> {
        self.expect("{")?;
        let mut result = Vec::new();
        while !self.eat("}")? {
            let word = self.take()?;
            match word {
                "\\set" => {
                    self.take()?;
                    self.expect("=")?;
                    self.take()?;
                }
                "-" | "|" => {}
                "_" => result.push(String::new()),
                w if w.starts_with('\\') || w.starts_with('#') || w == "{" => {
                    return Err("Unsupported lyric expression".into());
                }
                _ => result.push(SourceMark::lyric(unquote(word))?),
            }
        }
        Ok(result)
    }

    pub(super) fn lyrics(&mut self, v: &Voice) -> Result<(), String> {
        self.expect("\\lyricsto")?;
        let id = unquote(self.take()?);
        let start = if self.peek().starts_with('\\') && self.peek() != "\\lyricmode" {
            let name = &self.take()?[1..];
            let index = *self.variables.get(name).ok_or("Unknown lyric variable")?;
            Some(std::mem::replace(&mut self.index, index))
        } else {
            None
        };
        self.eat("\\lyricmode")?;
        let text = self.syllables()?;
        if let Some(resume) = start {
            self.index = resume;
        }
        let staff = v
            .staff
            .filter(|&i| self.output.staves[i].voices.contains_key(id))
            .or_else(|| {
                self.output
                    .staves
                    .iter()
                    .rposition(|s| s.voices.contains_key(id))
            })
            .ok_or("Unknown voice for lyrics")?;
        let staff = &mut self.output.staves[staff];
        let range = staff.voices[id].clone();
        let mut last = None;
        let mut lyrics = text.into_iter();
        for note in &staff.notes[range] {
            if last == Some(note.start) {
                continue;
            }
            last = Some(note.start);
            let Some(syllable) = lyrics.next() else {
                break;
            };
            if !syllable.is_empty() {
                staff.source.entry(note.id).or_default().syllable = syllable;
            }
        }
        Ok(())
    }
}
