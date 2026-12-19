//! Contexts allocate tracks. Simultaneous children share a start, sequential ones advance it.
use super::events::spelling;
use super::settings::clean;
use super::{Meter, PPQ, Reader, Voice, unquote};

impl<'a> Reader<'a> {
    pub(super) fn music(&mut self, v: &mut Voice, depth: u8) -> Result<(), String> {
        if depth >= 48 {
            return Err("Music nested too deeply".into());
        }
        let next = depth + 1;
        let word = self.take()?;
        // A binding such as voiceOne in Mutopia's Ricercare a 6 shadows
        // LilyPond's built-in stem directive. Resolve it before dispatch.
        if let Some(&start) = word
            .strip_prefix('\\')
            .and_then(|name| self.variables.get(name))
        {
            let resume = self.index;
            self.index = start;
            self.music(v, next)?;
            self.index = resume;
            return Ok(());
        }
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
                self.settings(word == "\\midi")?;
            }
            "\\clef" => {
                let clef = unquote(self.take()?);
                let staff = self.staff(v)?;
                if self.output.staves[staff].notes.is_empty() {
                    self.output.staves[staff].layout.guitar = clef == "treble_8";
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
            "\\tempo" => self.tempo(v.pos.round() as i64)?,
            "\\lyricmode" => {
                self.syllables()?;
            }
            "\\transpose" => {
                let from = super::events::interval(self.take()?, self.language)?;
                let to = super::events::interval(self.take()?, self.language)?;
                let previous = v.transpose;
                v.transpose += to - from;
                self.music(v, next)?;
                v.transpose = previous;
            }
            "\\shape" => {
                self.take()?;
                self.take()?;
            }
            "\\dynamicUp" => v.upward = true,
            "\\dynamicDown" | "\\dynamicNeutral" => v.upward = false,
            "\\breathe" => v.breath = true,
            "\\change" => {
                self.expect("Staff")?;
                self.expect("=")?;
                let name = unquote(self.take()?).to_ascii_lowercase();
                v.lower = Some(match name.as_str() {
                    "upper" | "up" | "right" | "rh" | "treble" => false,
                    "lower" | "down" | "left" | "lh" | "bass" => true,
                    _ => return Err("Unknown cross-staff destination".into()),
                });
            }
            "\\partcombine" | "\\partCombine" => {
                // The two inputs start together, even when one voice ends sooner.
                self.staff(v)?;
                let mut end = v.pos;
                for voice in [1, 2] {
                    let mut branch = v.clone();
                    branch.voice = voice;
                    branch.last_attack.clear();
                    branch.tied.clear();
                    branch.parallel_ties.clear();
                    self.music(&mut branch, next)?;
                    end = end.max(branch.pos);
                }
                v.pos = end;
            }
            "\\markup" => {
                self.index -= 1;
                self.value()?;
            }
            "\\mark" => {
                if !self.eat("\\default")? {
                    if self.peek() != "\\markup"
                        && !self.peek().starts_with('"')
                        && !self.peek().starts_with(|c: char| c.is_ascii_digit())
                    {
                        return Err("Unsupported rehearsal mark".into());
                    }
                    self.value()?;
                }
            }
            "^" | "_" | "-" if self.peek() == "\\markup" || self.peek().starts_with('"') => {
                self.value()?;
            }
            "\\tieUp" | "\\tieDown" | "\\tieNeutral" | "\\tupletUp" | "\\tupletDown"
            | "\\tupletNeutral" => {}
            w if w.starts_with("#(set-accidental-style ")
                || w.starts_with("#(set-default-paper-size ") => {}
            "\\slurDown" | "\\slurUp" | "\\slurNeutral" | "\\noBeam" => {}
            "\\slashedGrace" | "\\grace" | "\\acciaccatura" | "\\appoggiatura" => {
                self.grace(v, next)?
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
                let staff = &mut self.output.staves[staff];
                staff.fifths.get_or_insert(fifths as i8);
                staff
                    .layout
                    .timing
                    .key
                    .get_or_insert(((fifths as i8).clamp(-7, 7), mode == -3));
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
                let kind = self.take()?;
                if !matches!(kind, "unfold" | "volta") {
                    return Err("Unsupported repeat".into());
                }
                let count = self.number()?;
                if count > 1024 {
                    return Err("Too many repeats".into());
                }
                let start = self.index;
                let prev = (v.relative, v.duration);
                // Printed voltas occupy one pass plus their written endings, like LilyPond's default MIDI.
                let passes = if kind == "volta" { 1 } else { count };
                for _ in 0..passes {
                    self.index = start;
                    (v.relative, v.duration) = prev;
                    self.music(v, next)?;
                }
            }
            "\\alternative" => self.music(v, next)?,
            "\\skip" => self.event(v, word)?,
            "\\partial" => {
                let mut pickup = self.duration(PPQ as f64)?;
                if self.eat("*")? {
                    let (n, d) = self.fraction()?;
                    pickup *= n as f64 / d as f64;
                }
                if !(1.0..=(128 * PPQ) as f64).contains(&pickup) {
                    return Err("Invalid pickup".into());
                }
                let index = self.staff(v)?;
                self.output.staves[index].layout.pickup = pickup.round() as i64;
            }
            "\\override" | "\\set" | "\\revert" | "\\unset" => {
                let mut property = self.take()?;
                while matches!(self.peek(), "." | "-") {
                    self.take()?;
                    property = self.take()?;
                }
                if self.peek().starts_with("#'") {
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
            "\\voiceOne" | "\\voiceTwo" | "\\voiceThree" | "\\voiceFour" | "\\oneVoice" => {
                if v.voice > 0 {
                    v.voice = match word {
                        "\\voiceOne" => 1,
                        "\\voiceTwo" => 2,
                        "\\voiceThree" => 3,
                        "\\voiceFour" => 4,
                        _ => v.voice,
                    };
                }
            }
            "|"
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
            w if w.starts_with('\\') => return Err(format!("Unsupported LilyPond command {w}")),
            _ => self.event(v, word)?,
        }
        Ok(())
    }

    fn simultaneous(&mut self, v: &mut Voice, depth: u8) -> Result<(), String> {
        let mut end = v.pos;
        let mut incoming = std::mem::take(&mut v.parallel_ties);
        incoming.insert(0, std::mem::take(&mut v.tied));
        let mut continuation = Vec::new();
        let mut branch = 0;
        while !self.eat(">>")? {
            if self.eat("\\\\")? {
                continue;
            }
            let mut child = v.clone();
            // Preserve ties by branch across adjacent simultaneous blocks.
            child.tied = incoming.remove(&branch).unwrap_or_default();
            child.slur = None;
            child.pedal = None;
            child.hairpin = None;
            child.last_attack.clear();
            self.music(&mut child, depth)?;
            v.relative = child.relative;
            v.duration = child.duration;
            if v.staff.is_none() {
                v.staff = child.staff;
            }
            if child.staff == v.staff && !child.tied.is_empty() {
                continuation.push((branch, child.pos, child.tied));
            }
            branch += 1;
            end = end.max(child.pos);
        }
        for (index, at, ties) in continuation {
            if at.round() != end.round() {
                continue;
            }
            if index == 0 {
                v.tied = ties;
            } else {
                v.parallel_ties.insert(index, ties);
            }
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
            self.settings(false)?
        } else {
            String::new()
        };
        let mut child = v.clone();
        child.tied.clear();
        child.parallel_ties.clear();
        child.slur = None;
        child.hairpin = None;
        child.pedal = None;
        child.last_attack.clear();
        let mut named = None;
        match kind {
            "Lyrics" => return self.lyrics(v),
            "PianoStaff" | "GrandStaff" | "Staff" | "RhythmicStaff" | "TabStaff" => {
                let piano = matches!(kind, "PianoStaff" | "GrandStaff");
                if piano || !v.staff.is_some_and(|i| self.output.staves[i].piano) {
                    child.staff = None;
                    let index = self.staff(&mut child)?;
                    let staff = &mut self.output.staves[index];
                    staff.piano = piano;
                    staff.name = if label.is_empty() { clean(id) } else { label };
                } else if let Some(i) = v.staff {
                    let hands = &mut self.output.staves[i].hands;
                    child.lower = Some(*hands > 0);
                    *hands += 1;
                }
            }
            "Voice" | "TabVoice" => {
                let staff = self.staff(&mut child)?;
                if !id.is_empty() {
                    child.voice = (self.output.staves[staff].voices.len() + 1).min(255) as u8;
                    named = Some((staff, self.output.staves[staff].notes.len()));
                }
                v.staff = child.staff;
            }
            "StaffGroup" | "ChoirStaff" | "Score" => {}
            _ => return Err(format!("Unsupported LilyPond context {kind}")),
        }
        self.music(&mut child, depth)?;
        if let Some((i, start)) = named {
            let staff = &mut self.output.staves[i];
            staff.voices.insert(id.into(), start..staff.notes.len());
        }
        v.pos = child.pos;
        Ok(())
    }
}
