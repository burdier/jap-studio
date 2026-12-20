//! Pitch spelling, durations and voice-local ties. Round absolute boundaries, not intervals.
use super::{InstrumentId, NoteEvent, NoteId, PPQ, Reader, Tick, Voice};
use crate::musical::notation::FINGERS;

pub(super) fn spelling(word: &str, language: &str) -> Result<(i32, i32, i32), String> {
    let name = word.trim_end_matches(['\'', ',']);
    let octave = word[name.len()..]
        .chars()
        .map(|c| if c == '\'' { 1 } else { -1 })
        .sum();
    let solfege = matches!(language, "italiano" | "espanol" | "español" | "français");
    let names = if solfege {
        ["do", "re", "mi", "fa", "sol", "la", "si"]
    } else {
        ["c", "d", "e", "f", "g", "a", "b"]
    };
    let name = match (language, name) {
        ("deutsch", "b") => "bes",
        ("deutsch", s) if s.starts_with('h') => {
            let (_, a, _) = spelling(&format!("b{}", &s[1..]), "nederlands")?;
            return Ok((6, a, octave));
        }
        ("français", "ré") => "re",
        _ => name,
    };
    let invalid = || {
        format!(
            "Expected a pitch, found {}",
            word.chars().take(48).collect::<String>()
        )
    };
    let step = names
        .iter()
        .position(|&n| name.starts_with(n))
        .ok_or_else(invalid)?;
    let suffix = &name[names[step].len()..];
    let alter = match suffix {
        "" => 0,
        "es" | "f" | "b" => -1,
        "eses" | "ff" | "bb" => -2,
        "ses" if matches!(step, 2 | 5) && !solfege => -2,
        "s" if !solfege && language != "english" && matches!(step, 2 | 5) => -1,
        "is" | "s" | "d" | "k" => 1,
        "isis" | "ss" | "dd" | "kk" => 2,
        _ => return Err(invalid()),
    };
    Ok((step as i32, alter, octave))
}

pub(super) fn interval(word: &str, language: &str) -> Result<i32, String> {
    let (step, alter, oct) = spelling(word, language)?;
    Ok(oct * 12 + [0, 2, 4, 5, 7, 9, 11][step as usize] + alter)
}

fn pitch(v: &mut Voice, word: &str, language: &str) -> Result<(u8, bool), String> {
    let (step, alter, oct) = spelling(word, language)?;
    // Harmonics transpose the spelling before relative octave selection.
    let scale = [0, 2, 4, 5, 7, 9, 11];
    let target = step + v.harmonic.0;
    let alter = alter + scale[step as usize] + v.harmonic.1
        - 12 * target.div_euclid(7)
        - scale[target.rem_euclid(7) as usize];
    let step = target.rem_euclid(7);
    let oct = oct + target.div_euclid(7);
    let pos = match v.relative {
        Some(last) => last + (step - last + 3).rem_euclid(7) - 3,
        None => v.octave * 7 + step,
    } + oct * 7;
    if v.relative.is_some() {
        v.relative = Some(pos);
    }
    let midi = v.transpose + pos.div_euclid(7) * 12 + [0, 2, 4, 5, 7, 9, 11][step as usize] + alter;
    if !(0..=127).contains(&midi) {
        return Err("Pitch outside MIDI range".into());
    }
    Ok((midi as u8, alter < 0))
}

impl Reader<'_> {
    fn read_pitch(&mut self, v: &mut Voice, word: &str) -> Result<(u8, bool), String> {
        let (p, flat) = pitch(v, word, self.language)?;
        if self.eat("=")? {
            while matches!(self.peek(), "'" | ",") {
                self.take()?;
            }
        }
        let mut octave = 0;
        while matches!(self.peek(), "'" | ",") {
            octave += if self.take()? == "'" { 1 } else { -1 };
        }
        if let Some(last) = &mut v.relative {
            *last += 7 * octave;
        }
        let shifted = i32::from(p) + octave * 12;
        if !(0..=127).contains(&shifted) {
            return Err("Pitch outside MIDI range".into());
        }
        Ok((shifted as u8, flat))
    }
    pub(super) fn duration(&mut self, previous: f64) -> Result<f64, String> {
        let mut ticks = if self.peek().starts_with(|c: char| c.is_ascii_digit()) {
            let d = self.number()?;
            if !d.is_power_of_two() || d > 1024 {
                return Err("Invalid note duration".into());
            }
            (PPQ * 4) as f64 / d as f64
        } else if self.eat("\\breve")? {
            (PPQ * 8) as f64
        } else if self.eat("\\longa")? {
            (PPQ * 16) as f64
        } else {
            return Ok(previous);
        };
        let mut extra = ticks;
        while self.eat(".")? {
            extra *= 0.5;
            ticks += extra;
        }
        Ok(ticks)
    }

    pub(super) fn event(&mut self, v: &mut Voice, word: &str) -> Result<(), String> {
        let mut keys = Vec::new();
        let mut tied_keys = Vec::new();
        let mut fingers = Vec::new();
        let mut hairpin = None;
        if word == "<" {
            let mut first = None;
            while !self.eat(">")? {
                if self.peek() == "-"
                    && self
                        .tokens
                        .get(self.index + 1)
                        .is_some_and(|t| t.word == ">")
                {
                    self.take()?;
                    self.take()?;
                    continue;
                }
                if keys.len() >= 128 {
                    return Err("Too many notes in chord".into());
                }
                if matches!(self.peek(), "-" | "^" | "_")
                    && self
                        .tokens
                        .get(self.index + 1)
                        .is_some_and(|t| t.word == "~" || t.word.starts_with('\\'))
                {
                    self.take()?;
                }
                if self
                    .peek()
                    .strip_prefix('\\')
                    .and_then(|k| self.variables.get(k))
                    .is_some_and(|&j| self.tokens[j].word == "\\rightHandFinger")
                {
                    self.take()?;
                    continue;
                }
                if matches!(self.peek(), "-" | "^" | "_")
                    && self
                        .tokens
                        .get(self.index + 1)
                        .is_some_and(|t| t.word.parse::<u8>().is_ok())
                {
                    self.take()?;
                    if let Ok(n @ 1..=5) = self.take()?.parse::<usize>() {
                        fingers.push((keys.len().saturating_sub(1), FINGERS[n - 1]));
                    }
                    continue;
                }
                if matches!(self.peek(), "\\>" | "\\<" | "\\!") {
                    hairpin = Some(self.take()?);
                    continue;
                }
                if self.eat("~")? {
                    tied_keys.push(keys.len().checked_sub(1).ok_or("Tie before chord pitch")?);
                    continue;
                }
                if self.eat("\\finger")? || self.peek() == "\\markup" {
                    self.value()?;
                    continue;
                }
                if matches!(self.peek(), "\\sf" | "\\p" | "\\f") {
                    let w = self.take()?;
                    self.script(v, w)?;
                    continue;
                }
                if matches!(
                    self.peek(),
                    ")" | "("
                        | "\\staccato"
                        | "\\fermata"
                        | "\\prall"
                        | "\\mordent"
                        | "\\trill"
                        | "\\arpeggio"
                ) {
                    self.take()?;
                    continue;
                }
                if matches!(
                    self.peek(),
                    "[" | "]"
                        | "\\open"
                        | "\\parenthesize"
                        | "\\0"
                        | "\\tweak"
                        | "\\1"
                        | "\\2"
                        | "\\3"
                        | "\\4"
                        | "\\5"
                        | "\\6"
                ) {
                    let cmd = self.take()?;
                    if cmd == "\\tweak" {
                        self.tweak()?;
                    }
                    continue;
                }
                let note = self.take()?;
                keys.push(self.read_pitch(v, note)?);
                if keys.len() == 1 {
                    first = v.relative;
                }
                while matches!(self.peek(), "!" | "?") {
                    self.take()?;
                }
                while matches!(self.peek(), "-" | "^" | "_")
                    && self.tokens.get(self.index + 1).is_some_and(|t| {
                        matches!(t.word, "0" | "1" | "2" | "3" | "4" | "5" | "." | "!")
                    })
                {
                    self.take()?;
                    if let Ok(n @ 1..=5) = self.take()?.parse::<usize>() {
                        fingers.push((keys.len() - 1, FINGERS[n - 1]));
                    }
                }
            }
            if keys.is_empty() {
                return Ok(());
            }
            v.relative = first;
        } else if word == "q" {
            if v.previous.is_empty() {
                return Err("No previous chord to repeat".into());
            }
            keys.clone_from(&v.previous);
        } else if !matches!(word, "r" | "R" | "s" | "\\skip") {
            keys.push(self.read_pitch(v, word)?);
            while matches!(self.peek(), "!" | "?") {
                self.take()?;
            }
        }
        v.duration = self.duration(v.duration)?;
        if self.eat("\\rest")? {
            keys.clear();
        }
        if !v.chords && self.eat(":")? && self.peek().starts_with(|c: char| c.is_ascii_digit()) {
            self.duration(0.)?;
        }
        if !keys.is_empty() {
            v.previous.clone_from(&keys);
        }
        let mut length = v.duration;
        while self.eat("*")? {
            if keys.is_empty() && self.eat("0")? {
                length = 0.;
            } else {
                length *= self.number()? as f64;
            }
            if self.eat("/")? {
                length /= self.number()? as f64;
            }
        }
        if length == 0. && keys.is_empty() {
            return Ok(());
        }
        if self.eat("\\rest")? {
            keys.clear();
        }
        if v.chords && keys.len() == 1 {
            keys = self.harmony(keys[0])?;
        }
        v.duration = length;
        length *= v.scale;
        let start = v.pos.round() as i64;
        v.pos += length;
        let end = v.pos.round() as i64;
        if end <= start || end > 1_000_000 * PPQ {
            return Err("Duration outside arrangement range".into());
        }
        self.output.length = self.output.length.max(end);
        self.notes += keys.len();
        if self.notes > 300_000 {
            return Err("Too many notes in score".into());
        }
        let index = self.staff(v)?;
        let staff = &mut self.output.staves[index];
        let mut chord = Vec::with_capacity(keys.len());
        for (key, flat) in keys {
            let key = (i32::from(key) + staff.sounding_shift.unwrap_or(0))
                .try_into()
                .ok()
                .filter(|p: &u8| *p <= 127)
                .ok_or("Sounding pitch outside MIDI range")?;
            let i = if let Some(slot) = v.tied.iter().position(|&i| staff.notes[i].pitch == key) {
                let i = v.tied.swap_remove(slot);
                let note = &mut staff.notes[i];
                note.duration = Tick(end - note.start.0);
                i
            } else {
                let i = staff.notes.len();
                staff.notes.push(NoteEvent {
                    id: NoteId(i as u64 + 1),
                    instrument: InstrumentId(0),
                    start: Tick(start),
                    duration: Tick(end - start),
                    pitch: key,
                    velocity: v.velocity,
                    expression: crate::musical::note_expression::NoteExpression {
                        prefer_flat: flat,
                        ..Default::default()
                    },
                    pitch_curve: Default::default(),
                });
                i
            };
            if v.lower.is_some() || v.breath || v.upward || v.voice > 0 {
                let mark = staff.source.entry(staff.notes[i].id).or_default();
                mark.voice = v.voice;
                mark.lower = v.lower;
                mark.breath |= v.breath;
                mark.upward |= v.upward;
            }
            chord.push(i);
        }
        if !chord.is_empty() {
            v.breath = false;
        }
        if let (Some(sign), Some(&i)) = (hairpin, chord.first()) {
            let head = staff.notes[i].id;
            staff.end_hairpin(v, head);
            if sign != "\\!" {
                v.hairpin = Some((head, sign == "\\<"));
            }
        }
        v.last_attack.clone_from(&chord);
        v.tied.clear();
        v.parallel_ties.clear();
        for (k, mark) in fingers {
            if let Some(&i) = chord.get(k) {
                staff
                    .marks
                    .entry(staff.notes[i].id)
                    .or_default()
                    .signs
                    .set(mark, true);
            }
        }
        v.tied = tied_keys
            .into_iter()
            .filter_map(|k| chord.get(k).copied())
            .collect();
        self.post_events(v, index, chord)
    }

    /// LilyPond gives grace notes 9/40 of their nominal length before the beat.
    /// Match the default 384-tick MIDI output without advancing the enclosing voice.
    pub(super) fn grace(&mut self, v: &mut Voice, depth: u8) -> Result<(), String> {
        let index = self.staff(v)?;
        let first = self.output.staves[index].notes.len();
        let old_length = self.output.length;
        let mut grace = v.clone();
        grace.tied.clear();
        grace.parallel_ties.clear();
        grace.last_attack.clear();
        grace.pos = 0.;
        self.music(&mut grace, depth)?;
        if grace.staff != Some(index) || grace.pos <= 0. {
            return Err("Invalid grace group".into());
        }
        self.output.length = old_length.max(v.pos.round() as i64);
        v.relative = grace.relative;
        v.duration = grace.duration;
        let staff = &mut self.output.staves[index];
        let notes = &mut staff.notes;
        let offset = |t: f64| ((v.pos + (t - grace.pos) * 9. / 40.) * 0.4).floor() as i64;
        let start = ((offset(0.) * 5 + 1) / 2).max(0);
        if v.pos == 0. {
            if grace.pos > 128. * PPQ as f64 {
                return Err("Grace group too long".into());
            }
            self.output.lead = self.output.lead.max((grace.pos * 0.09).floor() as i64);
        }
        for &i in &v.last_attack {
            let n = &mut notes[i];
            if n.start.0 + n.duration.0 == v.pos.round() as i64 {
                n.duration = Tick((start - n.start.0).max(1));
            }
        }
        for n in &mut notes[first..] {
            let len = n.duration.0;
            if len > 0 && PPQ * 4 % len == 0 && (PPQ * 4 / len) <= 128 {
                let denom = (PPQ * 4 / len) as u16;
                if denom.is_power_of_two() {
                    staff.source.entry(n.id).or_default().grace = denom;
                }
            }
            let midi_tick = offset(n.start.0 as f64);
            let pos = ((midi_tick * 5 + 1) / 2).max(0);
            let duration = (n.duration.0 as f64 * 9. / 40. * 0.4).floor() as i64;
            if v.pos == 0. {
                // Hold pre-beat events in signed 384 PPQ units until all staves are known.
                let before = ((grace.pos - n.start.0 as f64) * 0.09).floor() as i64;
                if before > 0 {
                    n.start = Tick(-before);
                    n.duration = Tick(duration.max(1));
                    continue;
                }
            }
            n.start = Tick(pos);
            n.duration = Tick((((midi_tick + duration) * 5 + 1) / 2 - pos).max(1));
        }
        Ok(())
    }
}
