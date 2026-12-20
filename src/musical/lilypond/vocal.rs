//! Read plain lyric text and attach one verse to note identities.
use super::{Reader, Voice, unquote};
use crate::musical::notation::SourceMark;

impl Reader<'_> {
    pub(super) fn lyric_text(&mut self, depth: u8) -> Result<Vec<String>, String> {
        self.verse(depth, None)
    }
    fn verse(&mut self, depth: u8, filter: Option<(&str, bool)>) -> Result<Vec<String>, String> {
        if depth >= 32 {
            return Err("Lyric nesting limit".into());
        }
        if self.eat("\\context")? || self.eat("\\new")? {
            self.expect("Lyrics")?;
            if self.eat("=")? {
                self.take()?;
            }
        }
        self.eat("\\lyrics")?;
        self.eat("\\lyricmode")?;
        if self.eat("<<")? {
            let mut text = Vec::new();
            while !self.eat(">>")? {
                let part = self.verse(depth + 1, filter)?;
                if text.is_empty() {
                    text = part;
                }
            }
            return Ok(text);
        }
        if !self.eat("{")? {
            let name = self.take()?.strip_prefix('\\').ok_or("Expected lyrics")?;
            let start = *self.variables.get(name).ok_or("Unknown lyric variable")?;
            let resume = std::mem::replace(&mut self.index, start);
            let result = self.verse(depth + 1, filter)?;
            self.index = resume;
            return Ok(result);
        }
        let mut result = Vec::new();
        while !self.eat("}")? {
            let word = self.take()?;
            match word {
                "\\partial" => {
                    self.duration(super::PPQ as f64)?;
                }
                w if w.bytes().all(|b| b.is_ascii_digit()) => {
                    self.index -= 1;
                    self.duration(super::PPQ as f64)?;
                }
                "." | "~" => {}
                "\\skip" => {
                    self.duration(super::PPQ as f64)?;
                    result.push(String::new());
                }
                "\\lyricmode" | "\\lyrics" => {
                    result.extend(self.verse(depth + 1, filter)?);
                }
                "\\keepWithTag" | "\\removeWithTag" => {
                    let tag = self.take()?;
                    result.extend(self.verse(depth + 1, Some((tag, word == "\\keepWithTag")))?);
                }
                "\\tag" => {
                    let tag = self.take()?;
                    if filter.is_some_and(|(wanted, keep)| (wanted == tag) != keep) {
                        self.settings(false)?;
                    }
                }
                "\\barNumberCheck" => {
                    self.take()?;
                }
                "\\once" | "-" | "|" | "[" | "]" => {}
                "\\set" | "\\override" => {
                    self.take()?;
                    while self.peek().starts_with("#'") || matches!(self.peek(), "." | "-") {
                        if matches!(self.take()?, "." | "-") {
                            self.take()?;
                        }
                    }
                    self.expect("=")?;
                    self.value()?;
                }
                "\\markup" => {
                    self.index -= 1;
                    self.value()?;
                    result.push(String::new());
                }
                "\\repeat" => {
                    self.expect("unfold")?;
                    let count = self.number()?;
                    let group = self.verse(depth + 1, filter)?;
                    if count > 1024 || group.len() * count as usize > 300000 {
                        return Err("Lyric expansion limit".into());
                    }
                    for _ in 0..count {
                        result.extend(group.iter().cloned());
                    }
                }
                "_" => result.push(String::new()),
                w if matches!(w, "{" | "\\new" | "\\context")
                    || w.strip_prefix('\\')
                        .is_some_and(|name| self.variables.contains_key(name)) =>
                {
                    self.index -= 1;
                    result.extend(self.verse(depth + 1, filter)?);
                }
                w if w.starts_with('\\') || w.starts_with('#') => {
                    return Err(format!("Unsupported lyric expression {w}"));
                }
                _ => result.push(SourceMark::lyric(unquote(word))?),
            }
            if result.len() > 300000 {
                return Err("Lyric expansion limit".into());
            }
        }
        Ok(result)
    }
    pub(super) fn lyrics(&mut self, v: &Voice, named: bool) -> Result<(), String> {
        let id = if named {
            Some(unquote(self.take()?))
        } else {
            None
        };
        if self.eat("\\new")? || self.eat("\\context")? {
            self.expect("Lyrics")?;
            if self.eat("=")? {
                self.take()?;
            }
            if self.eat("\\with")? {
                self.settings(false)?;
            }
        }
        let text = self.lyric_text(0)?;
        let target = if let Some(id) = id {
            v.staff
                .filter(|&i| self.output.staves[i].voices.contains_key(id))
                .or_else(|| {
                    self.output
                        .staves
                        .iter()
                        .rposition(|s| s.voices.contains_key(id))
                })
        } else {
            v.staff
                .or_else(|| self.output.staves.iter().rposition(|s| !s.notes.is_empty()))
        };
        // Definitions may precede the target, and some editions omit the vocal line.
        let Some(i) = target else { return Ok(()) };
        let staff = &mut self.output.staves[i];
        let range = id.map_or(0..staff.notes.len(), |id| staff.voices[id].clone());
        let mut last = None;
        let mut lyrics = text.into_iter();
        for note in &staff.notes[range] {
            if last == Some(note.start) {
                continue;
            }
            last = Some(note.start);
            let Some(syllable) = lyrics.next() else { break };
            if !syllable.is_empty() {
                let mark = staff.source.entry(note.id).or_default();
                if mark.syllable.is_empty() {
                    mark.syllable = syllable;
                }
            }
        }
        Ok(())
    }
}
