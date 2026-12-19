//! Contexts allocate tracks. Simultaneous children share a start, sequential ones advance it.
use super::events::spelling;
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
        if let Some(mut start) = word
            .strip_prefix('\\')
            .and_then(|name| self.variables.get(name))
            .copied()
        {
            let resume = self.index;
            // Resolving a redefinition such as alto = { ... \alto } uses the previous binding.
            while let Some(&(previous, end)) = self.bindings.get(&start) {
                if resume > end {
                    break;
                }
                start = previous;
            }
            self.index = start;
            let previous = (v.duration, self.language);
            // Bare pitches inherit the written duration where a binding was defined.
            (v.duration, self.language) = *self
                .binding_context
                .get(&start)
                .ok_or("Unknown duration context")?;
            self.music(v, next)?;
            (v.duration, self.language) = previous;
            self.index = resume;
            return Ok(());
        }
        match word {
            "{" => {
                while !self.eat("}")? {
                    self.music(v, next)?;
                }
            }
            "<<" => self.simultaneous(v, next, ">>")?,
            "\\simultaneous" => {
                self.expect("{")?;
                self.simultaneous(v, next, "}")?
            }
            "\\new" | "\\context" => self.context(v, next, word == "\\context")?,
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
                let at = v.pos.round() as i64;
                if at == 0 {
                    let i=self.staff(v)?;
                    self.output.meter.get_or_insert(meter);
                    if self.output.staves[i].opening.replace(meter).is_some_and(|m|m!=meter) {
                        return Err("Conflicting opening meters".into());
                    }
                } else {
                    if self
                        .output
                        .meters
                        .insert(at, meter)
                        .is_some_and(|m| m != meter)
                    {
                        return Err("Conflicting simultaneous meters".into());
                    }
                    if self.output.meters.len() > 4096 {
                        return Err("Too many meter changes".into());
                    }
                }
            }
            "\\tempo" => self.tempo(v.pos.round() as i64)?,
            "\\lyricmode" | "\\lyrics" => {
                self.lyric_text(0)?;
            }
            "\\lyricsto" => self.lyrics(v, true)?,
            "\\addlyrics" => self.lyrics(v, false)?,
            "\\chordmode" | "\\chords" => {
                let old = v.chords;
                v.chords = true;
                self.music(v, next)?;
                v.chords = old;
            }
            "\\transposition" => {
                let shift = super::events::interval(self.take()?, self.language)? - 12;
                let index = self.staff(v)?;
                self.output.staves[index].sounding_shift = Some(shift);
            }
            "\\harmonicByFret"=>{
                let old=v.harmonic;
                v.harmonic=match self.take()?.trim_start_matches('#'){
                    "12"=>(7,12),"7"=>(11,19),"5"=>(14,24),_=>return Err("Unsupported harmonic fret".into())
                };
                self.music(v,next)?;
                v.harmonic=old;
            }
            "\\transpose" => {
                let from = super::events::interval(self.take()?, self.language)?;
                let target = self.take()?;
                let target = target
                    .strip_prefix('\\')
                    .and_then(|name| self.variables.get(name))
                    .map_or(target, |&i| self.tokens[i].word);
                let to = super::events::interval(target, self.language)?;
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
                    "upper" | "up" | "right" | "rh" | "treble" | "one" | "md" | "clef_de_sol"
                    | "rhtwo" | "rhone" | "rhstaff" | "trebleclef" | "derecha" | "staffu" => false,
                    "lower" | "down" | "left" | "lh" | "bass" | "two" | "mg" | "clef_de_fa"
                    | "lhtwo" | "lhone" | "lhstaff" | "bassclef" | "izquierda" | "staffd"
                    | "staffl" => true,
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
                        && !self.peek().starts_with(char::is_uppercase)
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
            "\\tuplet" | "\\times" | "\\scaleDurations" | "\\compressMusic" => {
                let (num, den) = if self.eat("#'")? {
                    self.expect("(")?;
                    let a = self.number()?;
                    self.expect(".")?;
                    let b = self.number()?;
                    self.expect(")")?;
                    (a, b)
                } else if let Some(pair) = self
                    .peek()
                    .strip_prefix("#'(")
                    .and_then(|w| w.strip_suffix(')'))
                {
                    self.take()?;
                    let (a, b) = pair.split_once('.').ok_or("Expected ratio")?;
                    let value = |s: &str| {
                        s.trim()
                            .parse::<u32>()
                            .ok()
                            .filter(|n| *n > 0)
                            .ok_or("Invalid scaling ratio")
                    };
                    (value(a)?, value(b)?)
                } else {
                    self.fraction()?
                };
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
            "\\keepWithTag" | "\\removeWithTag" | "\\tag" => self.tagged(v, next, word)?,
            "\\repeat" => self.repeat(v, next)?,
            "\\applyMusic" | "\\unfoldRepeats" => {
                if word == "\\applyMusic" {
                    self.expect("#unfold-repeats")?;
                }
                let old = v.unfold;
                v.unfold = true;
                self.music(v, next)?;
                v.unfold = old;
            }
            "\\after" => {
                // A delayed text-span or hairpin marker does not move the voice.
                if self.duration(0.)? <= 0. {
                    return Err("Expected delay".into());
                }
                if matches!(self.peek(), "^" | "_" | "-") {
                    self.take()?;
                }
                if self.eat("\\tweak")? {
                    self.tweak()?;
                }
                if !matches!(
                    self.take()?,
                    "\\stopTextSpan"
                        | "\\startTextSpan"
                        | "\\dim"
                        | "\\cresc"
                        | "\\!"
                        | "\\>"
                        | "\\<"
                ) {
                    return Err("Unsupported delayed event".into());
                }
                self.music(v, next)?;
            }
            "\\afterGrace" => {
                if self.peek().starts_with(|c: char| c.is_ascii_digit()) {
                    self.fraction()?;
                }
                self.music(v, next)?;
                self.grace(v, next)?;
            }
            "\\alternative" => self.music(v, next)?,
            "~" if !v.last_attack.is_empty() => v.tied.clone_from(&v.last_attack),
            "\\skip" => {
                // This command takes a duration argument. Unlike a spacer
                // rest (s), it does not change subsequent implicit figures.
                let saved=v.duration;
                self.event(v,word)?;
                v.duration=saved;
            }
            "\\partial" => {
                let mut pickup = self.duration(PPQ as f64)?;
                if self.eat("*")? {
                    pickup *= self.number()? as f64;
                    if self.eat("/")? {
                        pickup /= self.number()? as f64;
                    }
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
                if self.peek()=="#" && self.tokens.get(self.index+1).is_some_and(|t|t.word=="'"){self.take()?;self.take()?;property=self.take()?;}
                while self.peek().starts_with("#'") {
                    property = self.take()?;
                    if property == "#'" {
                        property = self.take()?;
                    }
                }
                if matches!(word, "\\set" | "\\override") {
                    self.expect("=")?;
                    let value = self.value()?;
                    if property == "beatStructure" {
                        while self.eat(",")? {
                            self.number()?;
                        }
                    }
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
            "\\figuremode" => {
                self.settings(false)?;
            }
            "#(ly:set-option 'old-relative)" => self.old_relative = true,
            _ if self.script(v, word)? => {}
            w if w.starts_with('\\') => return Err(format!("Unsupported LilyPond command {w}")),
            w if w.starts_with("#(")=>return Err("Unsupported Scheme expression. Import a self-contained score with the music written out.".into()),
            _ => self.event(v, word)?,
        }
        Ok(())
    }
}
