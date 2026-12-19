//! Select performance scores and schedule written or expanded repeat endings.
use super::{Reader, Token, Voice, unquote};
use std::ops::Range;

fn block(tokens: &[Token], start: usize) -> Result<Range<usize>, String> {
    if tokens.get(start).is_none_or(|t| t.word != "{") {
        return Err("Expected braced music".into());
    }
    let mut level = 0;
    for (i, t) in tokens.iter().enumerate().skip(start) {
        match t.word {
            "{" => level += 1,
            "}" => {
                level -= 1;
                if level == 0 {
                    return Ok(start..i + 1);
                }
            }
            _ => {}
        }
    }
    Err("Unclosed music block".into())
}

impl Reader<'_> {
    // Editions often have a separate print score and one unfolded MIDI score.
    // Only select a performance block when the choice is unambiguous.
    pub(super) fn select_performance(&mut self) -> Result<(), String> {
        let mut blocks = Vec::new();
        let mut i = 0;

        while i < self.tokens.len() {
            match self.tokens[i].word {
                "\\score" if self.tokens.get(i + 1).is_some_and(|t| t.word == "{") => {
                    let r = block(&self.tokens, i + 1)?;
                    let midi = self.tokens[r.clone()].iter().any(|t| t.word == "\\midi");
                    blocks.push((i..r.end, midi));
                    i = r.end;
                    continue;
                }
                _ => {}
            }
            i += 1;
        }
        if blocks.len() > 1 && blocks.iter().filter(|b| b.1).count() == 1 {
            let mut ranges = blocks.into_iter().filter(|b| !b.1).map(|b| b.0).peekable();
            let mut pos = 0;
            self.tokens.retain(|_| {
                if ranges.peek().is_some_and(|r| r.end <= pos) {
                    ranges.next();
                }
                pos += 1;
                !ranges.peek().is_some_and(|r| r.contains(&(pos - 1)))
            });
        }
        Ok(())
    }
    pub(super) fn repeat(&mut self, v: &mut Voice, depth: u8) -> Result<(), String> {
        let kind = unquote(self.take()?);
        if !matches!(kind, "unfold" | "volta" | "percent" | "tremolo") {
            return Err("Unsupported repeat".into());
        }
        let count = self.number()?;
        if count > 1024 {
            return Err("Too many repeats".into());
        }
        let start = self.index;
        let initial = (v.relative, v.duration);
        self.music(v, depth)?;
        if kind == "volta" && !v.unfold {
            return Ok(());
        }
        let mut endings = Vec::new();
        if self.eat("\\alternative")? {
            self.expect("{")?;
            while !self.eat("}")? {
                if endings.len() >= count as usize {
                    return Err("Excess repeat endings".into());
                }
                let range = block(&self.tokens, self.index)?;
                self.index = range.end;
                endings.push(range.start);
            }
        }
        let resume = self.index;
        let mut ending_state = (v.relative, v.duration);
        for pass in 0..count as usize {
            if pass > 0 {
                self.index = start;
                (v.relative, v.duration) = initial;
                self.music(v, depth)?;
            }
            if !endings.is_empty() {
                let which = pass.saturating_sub(count as usize - endings.len());
                self.index = endings[which];
                (v.relative, v.duration) = ending_state;
                self.music(v, depth)?;
                if pass >= count as usize - endings.len() {
                    ending_state = (v.relative, v.duration);
                }
            }
        }
        self.index = resume;
        Ok(())
    }
}

// Split alternating bars into named sequential expressions before resolving bindings.
// Only top-level bar checks delimit lanes. Braced subexpressions stay intact.
impl<'a> Reader<'a> {
    pub(super) fn parallel_music(&mut self) -> Result<(), String> {
        if !self.tokens.iter().any(|t| t.word == "\\parallelMusic") {
            return Ok(());
        }
        let mut result = Vec::new();
        while let Some(&token) = self.tokens.get(self.index) {
            self.take()?;
            if token.word != "\\parallelMusic" {
                result.push(token);
                continue;
            }
            let first = self.take()?;
            let names =
                if let Some(list) = first.strip_prefix("#'(").and_then(|s| s.strip_suffix(')')) {
                    list.split_whitespace().collect::<Vec<_>>()
                } else {
                    let mut names = vec![];
                    let mut name = first;
                    while let Some(part) = name.strip_suffix(',') {
                        names.push(part);
                        name = self.take()?;
                    }
                    names.push(name);
                    names
                };
            if !(2..=32).contains(&names.len())
                || names
                    .iter()
                    .any(|s| s.is_empty() || !s.chars().all(char::is_alphabetic))
            {
                return Err("Invalid parallel voice list".into());
            }
            // Resolve relative pitch in source order before distributing bars.
            let language = self.tokens[..self.index]
                .windows(2)
                .rev()
                .find(|p| p[0].word == "\\language")
                .map_or(self.language, |p| unquote(p[1].word));
            let mut relative = if self.eat("\\relative")? {
                let (step, _, octave) = super::events::spelling(self.take()?, language)?;
                Some(step + 7 * octave)
            } else {
                None
            };
            let mut chord = false;
            let mut first = None;
            let body = block(&self.tokens, self.index)?;
            let mut lanes = vec![Vec::new(); names.len()];
            let mut lane = 0;
            let mut level = 0;
            for &t in &self.tokens[body.start + 1..body.end - 1] {
                lanes[lane].push(t);
                if let Some(prev) = relative {
                    if t.word == "<" {
                        chord = true;
                        first = None;
                    } else if t.word == ">" {
                        chord = false;
                        relative = first.or(relative);
                    } else if let Ok((step, _, oct)) = super::events::spelling(t.word, language) {
                        let next = prev + (step - prev + 3).rem_euclid(7) - 3 + 7 * oct;
                        let shift = next.div_euclid(7) - oct;
                        if shift.abs() > 10 {
                            return Err("Pitch outside MIDI range".into());
                        }
                        let word = if shift < 0 { "," } else { "'" };
                        lanes[lane].extend(std::iter::repeat_n(
                            Token { word, ..t },
                            shift.unsigned_abs() as usize,
                        ));
                        relative = Some(next);
                        if chord {
                            first.get_or_insert(next);
                        }
                    }
                }
                match t.word {
                    "{" | "<<" => level += 1,
                    "}" | ">>" => level -= 1,
                    "|" if level == 0 => lane = (lane + 1) % names.len(),
                    _ => {}
                }
            }
            if lane != 0 || lanes.iter().any(|l| l.last().is_none_or(|t| t.word != "|")) {
                return Err("Incomplete parallel bar".into());
            }
            for (word, lane) in names.into_iter().zip(lanes) {
                result.push(Token { word, ..token });
                result.push(Token { word: "=", ..token });
                result.push(self.tokens[body.start]);
                result.extend(lane);
                result.push(Token { word: "}", ..token });
            }
            self.index = body.end;
        }
        self.tokens = result;
        self.index = 0;
        Ok(())
    }
    pub(super) fn tagged(&mut self, v: &mut Voice, depth: u8, command: &str) -> Result<(), String> {
        let tag = self.take()?.strip_prefix("#'").ok_or("Expected a tag")?;
        let tag = tag
            .strip_prefix('(')
            .and_then(|s| s.strip_suffix(')'))
            .unwrap_or(tag);
        if tag.is_empty()
            || tag.len() > 256
            || !tag.chars().all(|c| c.is_alphabetic() || c.is_whitespace())
        {
            return Err("Unsupported tag".into());
        }
        if command != "\\tag" {
            let previous = v.keep.replace((tag.into(), command == "\\keepWithTag"));
            self.music(v, depth)?;
            v.keep = previous;
        } else if v
            .keep
            .as_ref()
            .is_some_and(|(tags, keep)| tags.split_whitespace().any(|t| t == tag) != *keep)
        {
            // A cue can be an unbraced context. Consume its layout and
            // music without creating a sounding voice or advancing the clock.
            if self.eat("\\new")? {
                self.expect("CueVoice")?;
                if self.eat("\\relative")? && self.peek() != "{" {
                    self.take()?;
                }
            }
            self.settings(false)?;
        } else {
            self.music(v, depth)?;
        }
        Ok(())
    }
}
