//! Reading tempo, metadata and markup without executing Scheme.
use super::{PPQ, Reader, Tempo, unquote};
impl Reader<'_> {
    pub(super) fn tempo(&mut self, at: i64) -> Result<(), String> {
        if self.peek() == "\\markup" {
            let text = self.value()?;
            self.output.swing |= text
                .split_whitespace()
                .any(|w| w.eq_ignore_ascii_case("swing"));
        } else if self.peek().starts_with('"') || self.peek().starts_with(char::is_uppercase) {
            let label = unquote(self.take()?);
            self.output.swing |= label
                .split_whitespace()
                .any(|s| s.eq_ignore_ascii_case("swing"));
        }
        if self.peek().starts_with(|c: char| c.is_ascii_digit()) {
            let unit = self.duration(PPQ as f64)?;
            self.expect("=")?;
            let tempo =
                Tempo::new(self.number()? as f64 * unit / PPQ as f64).map_err(|e| e.to_string())?;
            if at == 0 {
                self.output.tempo = Some(tempo);
            } else {
                self.output.tempo.get_or_insert_default();
                self.output
                    .changes
                    .insert(at, (tempo.bpm() * 1000.).round() as u32);
                if self.output.changes.len() > 4096 {
                    return Err("Too many tempo changes".into());
                }
            }
        }
        Ok(())
    }

    pub(super) fn value(&mut self) -> Result<String, String> {
        if self.eat("\\markup")? {
            loop {
                match self.peek() {
                    "\\whiteout" | "\\bold" | "\\italic" | "\\small" | "\\center-column"
                    | "\\center-align" | "\\huge" | "\\large" | "\\tiny" | "\\musicglyph"
                    | "\\normal-text" | "\\finger" | "\\tied-lyric" | "\\sans" | "\\box"
                    | "\\teeny" | "\\upright" => {
                        self.take()?;
                    }
                    "\\override" | "\\fontsize" | "\\raise" | "\\lower" | "\\hspace" => {
                        self.take()?;
                        self.scalar()?;
                    }
                    _ => break,
                }
            }
            if self.peek() == "{" {
                let mut name = String::new();
                self.expect("{")?;
                let mut nesting = 1;
                while nesting > 0 {
                    match self.take()? {
                        "{" => nesting += 1,
                        "}" => nesting -= 1,
                        word if !word.starts_with('\\') && name.len() < 128 => {
                            if !name.is_empty() {
                                name.push(' ');
                            }
                            name.push_str(unquote(word));
                        }
                        _ => {}
                    }
                }
                return Ok(clean(&name));
            }
        }
        self.scalar()
    }
    fn scalar(&mut self) -> Result<String, String> {
        if self.eat("#")? && self.eat("'")? {
            self.expect("(")?;
            let mut level = 1;
            while level > 0 {
                match self.take()? {
                    "(" => level += 1,
                    ")" => level -= 1,
                    _ => {}
                }
            }
            return Ok(String::new());
        }
        self.eat("#'")?;
        let word = self.take()?;
        if word
            .trim_start_matches(['#', '-', '\''])
            .parse::<u32>()
            .is_ok()
            && self.peek() == "."
            && self
                .tokens
                .get(self.index + 1)
                .is_some_and(|t| t.word.parse::<u32>().is_ok())
        {
            self.take()?;
            self.take()?;
        }
        if word.starts_with(char::is_alphabetic) && self.peek() == "." {
            self.take()?;
        }
        if word.starts_with("#'old") && self.eat("/")? {
            self.number()?;
        }
        Ok(clean(unquote(word)))
    }

    pub(super) fn settings(&mut self, midi: bool) -> Result<String, String> {
        self.expect("{")?;
        let mut nesting = 1;
        let mut label = String::new();
        while nesting > 0 {
            match self.take()? {
                "{" => nesting += 1,
                "}" => nesting -= 1,
                "\\transposition" if midi && nesting == 1 => {
                    self.output.midi_shift =
                        super::events::interval(self.take()?, self.language)? - 12;
                }
                "tempoWholesPerMinute" if midi && self.eat("=")? => {
                    // Older editions encode a rational tempo as a literal moment.
                    // Never evaluate expressions, even in a MIDI-only block.
                    if let Some(args) = self
                        .peek()
                        .strip_prefix("#(ly:make-moment ")
                        .and_then(|s| s.strip_suffix(')'))
                    {
                        self.take()?;
                        let mut numbers = args.split_whitespace();
                        if let (Some(n), Some(d), None) =
                            (numbers.next(), numbers.next(), numbers.next())
                            && let (Ok(n), Ok(d)) = (n.parse::<u32>(), d.parse::<u32>())
                            && d != 0
                            && let Ok(t) = Tempo::new(4. * f64::from(n) / f64::from(d))
                        {
                            self.output.tempo.get_or_insert(t);
                        }
                    }
                }
                "\\tempo" if midi && nesting == 1 => self.tempo(0)?,
                key @ ("instrumentName" | "midiInstrument") if nesting == 1 && self.eat("=")? => {
                    let value = self.value()?;
                    if key == "instrumentName" || label.is_empty() {
                        label = value;
                    }
                }
                _ => {}
            }
        }
        Ok(label)
    }
}

pub(super) fn clean(word: &str) -> String {
    word.chars().filter(|c| !c.is_control()).take(80).collect()
}
