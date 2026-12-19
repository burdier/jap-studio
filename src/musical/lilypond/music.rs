//! Contexts allocate tracks. Simultaneous children share a start, sequential ones advance it.
use super::events::spelling;
use super::{Meter, PPQ, Reader, Tempo, Voice, unquote};

impl<'a> Reader<'a> {
    pub(super) fn music(&mut self, v: &mut Voice, depth: u8) -> Result<(), String> {
        if depth >= 48 {
            return Err("Music nested too deeply".into());
        }
        let next = depth + 1;
        let word = self.take()?;
        match word {
            "{" => {
                while !self.eat("}")? {
                    self.music(v, next)?;
                }
            }
            "<<" => self.simultaneous(v, next)?,
            "\\new" | "\\context" => self.context(v, next)?,
            "\\score" | "\\book" | "\\bookpart" | "\\absolute" | "\\sequential" | "\\notemode" => {
                self.music(v, next)?
            }
            "\\version" | "\\bar" | "\\barNumberCheck" => {
                self.take()?;
            }
            "\\language" => {
                self.language = unquote(self.take()?);
                if !matches!(
                    self.language,
                    "nederlands"
                        | "english"
                        | "deutsch"
                        | "italiano"
                        | "espanol"
                        | "español"
                        | "français"
                ) {
                    return Err(format!("Unsupported pitch language: {}", self.language));
                }
            }
            "\\header" | "\\paper" | "\\layout" | "\\midi" => {
                self.settings()?;
            }
            "\\clef" => {
                let clef = unquote(self.take()?);
                let staff = self.staff(v)?;
                if self.output.staves[staff].notes.is_empty() {
                    self.output.staves[staff].bass = clef.starts_with("bass") || clef == "F";
                }
            }
            "\\time" => {
                let (n, d) = self.fraction()?;
                let meter = Meter::new(n.try_into().unwrap_or(0), d.try_into().unwrap_or(0))
                    .map_err(|e| e.to_string())?;
                if self.output.meter.is_some_and(|old| old != meter) {
                    return Err("Changing time signatures are not supported".into());
                }
                self.output.meter = Some(meter);
            }
            "\\tempo" => {
                if self.peek().starts_with('"') {
                    self.take()?;
                }
                if self.peek().starts_with(|c: char| c.is_ascii_digit()) {
                    let unit = self.duration(PPQ as f64)?;
                    self.expect("=")?;
                    let tempo = Tempo::new(self.number()? as f64 * unit / PPQ as f64)
                        .map_err(|e| e.to_string())?;
                    if self.output.tempo.is_some_and(|old| old != tempo) {
                        return Err("Changing tempos are not supported".into());
                    }
                    self.output.tempo = Some(tempo);
                }
            }
            "\\key" => {
                let (step, alter, _) = spelling(self.take()?, self.language)?;
                let mode = match self.take()? {
                    "\\major" | "\\ionian" => 0,
                    "\\minor" | "\\aeolian" => -3,
                    "\\dorian" => -2,
                    "\\phrygian" => -4,
                    "\\lydian" => 1,
                    "\\mixolydian" => -1,
                    "\\locrian" => -5,
                    _ => return Err("Unknown key mode".into()),
                };
                let staff = self.staff(v)?;
                let fifths = [0, 2, 4, -1, 1, 3, 5][step as usize] + alter * 7 + mode;
                self.output.staves[staff].fifths.get_or_insert(fifths as i8);
            }
            "\\relative" | "\\fixed" => {
                let (previous, octave) = (v.relative, v.octave);
                let anchor = if matches!(self.peek(), "{" | "<<") || self.peek().starts_with('\\') {
                    (3, 0, 0)
                } else {
                    spelling(self.take()?, self.language)?
                };
                v.octave = 4 + anchor.2;
                v.relative = (word == "\\relative").then_some(v.octave * 7 + anchor.0);
                self.music(v, next)?;
                v.relative = previous;
                v.octave = octave;
            }
            "\\tuplet" | "\\times" | "\\scaleDurations" => {
                let (num, den) = self.fraction()?;
                let old = v.scale;
                if word == "\\tuplet" {
                    self.duration(PPQ as f64)?;
                    v.scale *= den as f64 / num as f64;
                } else {
                    v.scale *= num as f64 / den as f64;
                }
                self.music(v, next)?;
                v.scale = old;
            }
            "\\repeat" => {
                if !matches!(self.take()?, "unfold" | "volta") {
                    return Err("Unsupported repeat".into());
                }
                let count = self.number()?;
                if count > 1024 {
                    return Err("Too many repeats".into());
                }
                let start = self.index;
                let prev = (v.relative, v.duration);
                for _ in 0..count {
                    self.index = start;
                    (v.relative, v.duration) = prev;
                    self.music(v, next)?;
                }
            }
            "\\skip" => self.event(v, word)?,
            "\\partial" => {
                self.duration(PPQ as f64)?;
            }
            "\\override" | "\\set" | "\\revert" | "\\unset" => {
                let mut property = self.take()?;
                while matches!(self.peek(), "." | "-") {
                    self.take()?;
                    property = self.take()?;
                }
                if matches!(word, "\\set" | "\\override") {
                    self.expect("=")?;
                    let value = self.value()?;
                    if matches!(property, "instrumentName" | "midiInstrument") {
                        let id = self.staff(v)?;
                        let staff = &mut self.output.staves[id];
                        if !staff.piano && (property == "instrumentName" || staff.name.is_empty()) {
                            staff.name = value;
                        }
                    }
                }
            }
            "|"
            | "\\voiceOne"
            | "\\voiceTwo"
            | "\\voiceThree"
            | "\\voiceFour"
            | "\\oneVoice"
            | "\\break"
            | "\\noBreak"
            | "\\pageBreak"
            | "\\numericTimeSignature"
            | "\\defaultTimeSignature"
            | "\\autoBeamOff"
            | "\\autoBeamOn"
            | "\\stemUp"
            | "\\stemDown"
            | "\\stemNeutral"
            | "\\once" => {}
            w if w.starts_with("#(set-global-staff-size ") => {}
            w if w.starts_with('\\') => {
                let Some(&start) = self.variables.get(&w[1..]) else {
                    return Err(format!("Unsupported LilyPond command {w}"));
                };
                let resume = self.index;
                self.index = start;
                self.music(v, next)?;
                self.index = resume;
            }
            _ => self.event(v, word)?,
        }
        Ok(())
    }

    fn simultaneous(&mut self, v: &mut Voice, depth: u8) -> Result<(), String> {
        let mut end = v.pos;
        while !self.eat(">>")? {
            if self.eat("\\\\")? {
                continue;
            }
            let mut child = v.clone();
            child.tied.clear();
            child.slur = None;
            child.pedal = None;
            child.hairpin = None;
            self.music(&mut child, depth)?;
            if v.staff.is_none() {
                v.staff = child.staff;
            }
            end = end.max(child.pos);
        }
        v.pos = end;
        Ok(())
    }

    fn context(&mut self, v: &mut Voice, depth: u8) -> Result<(), String> {
        let kind = self.take()?;
        let id = if self.eat("=")? {
            unquote(self.take()?)
        } else {
            ""
        };
        let label = if self.eat("\\with")? {
            self.settings()?
        } else {
            String::new()
        };
        let mut child = v.clone();
        child.tied.clear();
        child.slur = None;
        child.hairpin = None;
        child.pedal = None;
        match kind {
            "PianoStaff" | "GrandStaff" | "Staff" | "RhythmicStaff" | "TabStaff" => {
                let piano = matches!(kind, "PianoStaff" | "GrandStaff");
                if piano || !v.staff.is_some_and(|i| self.output.staves[i].piano) {
                    child.staff = None;
                    let index = self.staff(&mut child)?;
                    let staff = &mut self.output.staves[index];
                    staff.piano = piano;
                    staff.name = if label.is_empty() { clean(id) } else { label };
                }
            }
            "Voice" | "TabVoice" => {
                self.staff(&mut child)?;
                v.staff = child.staff;
            }
            "StaffGroup" | "ChoirStaff" | "Score" => {}
            _ => return Err(format!("Unsupported LilyPond context {kind}")),
        }
        self.music(&mut child, depth)?;
        v.pos = child.pos;
        Ok(())
    }

    fn value(&mut self) -> Result<String, String> {
        if self.eat("\\markup")? {
            while matches!(
                self.peek(),
                "\\bold" | "\\italic" | "\\small" | "\\center-column" | "\\center-align"
            ) {
                self.take()?;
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
        Ok(clean(unquote(self.take()?)))
    }

    fn settings(&mut self) -> Result<String, String> {
        self.expect("{")?;
        let mut nesting = 1;
        let mut label = String::new();
        while nesting > 0 {
            match self.take()? {
                "{" => nesting += 1,
                "}" => nesting -= 1,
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

fn clean(word: &str) -> String {
    word.chars().filter(|c| !c.is_control()).take(80).collect()
}
