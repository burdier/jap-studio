//! Pitch spelling, durations and voice-local ties. Round absolute boundaries, not intervals.
use super::{InstrumentId, NoteEvent, NoteId, PPQ, Reader, Staff, Tick, Voice};
use crate::musical::notation::{FINGERS, ORNAMENTS, Sign, TOUCH, VOLUME};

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
        if word == "<" {
            let mut first = None;
            while !self.eat(">")? {
                if keys.len() >= 128 {
                    return Err("Too many notes in chord".into());
                }
                keys.push(pitch(v, self.take()?, self.language)?);
                if keys.len() == 1 {
                    first = v.relative;
                }
                while matches!(self.peek(), "!" | "?") {
                    self.take()?;
                }
                if matches!(self.peek(), "-" | "^" | "_")
                    && self
                        .tokens
                        .get(self.index + 1)
                        .is_some_and(|t| matches!(t.word, "1" | "2" | "3" | "4" | "5"))
                {
                    self.take()?;
                    self.take()?;
                }
            }
            if keys.is_empty() {
                return Err("Empty chord".into());
            }
            v.relative = first;
        } else if word == "q" {
            if v.previous.is_empty() {
                return Err("No previous chord to repeat".into());
            }
            keys.clone_from(&v.previous);
        } else if !matches!(word, "r" | "R" | "s" | "\\skip") {
            keys.push(pitch(v, word, self.language)?);
            while matches!(self.peek(), "!" | "?") {
                self.take()?;
            }
        }
        v.duration = self.duration(v.duration)?;
        if self.eat("\\rest")? {
            keys.clear();
        }
        if !keys.is_empty() {
            v.previous.clone_from(&keys);
        }
        let mut length = v.duration * v.scale;
        while self.eat("*")? {
            length *= self.number()? as f64;
            if self.eat("/")? {
                length /= self.number()? as f64;
            }
        }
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
        v.last_attack.clone_from(&chord);
        v.tied.clear();
        v.parallel_ties.clear();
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
        let staff = &mut self.output.staves[index];
        let notes = &mut staff.notes;
        let offset = |t: f64| ((v.pos + (t - grace.pos) * 9. / 40.) * 0.4).floor() as i64;
        let start = (offset(0.) * 5 / 2).max(0);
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
            let pos = (midi_tick * 5 / 2).max(0);
            let duration = (n.duration.0 as f64 * 9. / 40. * 0.4).floor() as i64;
            n.start = Tick(pos);
            n.duration = Tick(((midi_tick + duration) * 5 / 2 - pos).max(1));
        }
        Ok(())
    }

    fn post_events(
        &mut self,
        v: &mut Voice,
        index: usize,
        chord: Vec<usize>,
    ) -> Result<(), String> {
        let mut tie = false;
        let Some(&first) = chord.first() else {
            while matches!(self.peek(), "[" | "]" | "\\fermata") {
                self.take()?;
            }
            return Ok(());
        };
        let head = self.output.staves[index].notes[first].id;
        loop {
            let word = self.peek();
            let staff = &mut self.output.staves[index];
            match word {
                "~" => tie = true,
                "[" | "]" | "\\(" | "\\)" => {}
                "(" => v.slur = Some(head),
                ")" => {
                    if let Some(from) = v.slur.take().filter(|&id| id != head) {
                        staff.marks.entry(from).or_default().slur_to = Some(head);
                    }
                }
                "\\<" | "\\>" | "\\!" => {
                    staff.end_hairpin(v, head);
                    if word != "\\!" {
                        v.hairpin = Some((head, word == "\\<"));
                    }
                }
                "\\sustainOn" => v.pedal = Some(head),
                "\\sustainOff" => {
                    if let Some(from) = v.pedal.take().filter(|&id| id != head) {
                        staff.marks.entry(from).or_default().pedal_to = Some(head);
                    }
                }
                "-" | "^" | "_" => {
                    self.take()?;
                    let mark = match self.peek() {
                        "." => Sign::Staccato,
                        "!" => Sign::Staccatissimo,
                        "-" => Sign::Tenuto,
                        "_" => Sign::Portato,
                        ">" => Sign::Accent,
                        "^" => Sign::Marcato,
                        "1" | "2" | "3" | "4" | "5" => {
                            FINGERS[(self.peek().as_bytes()[0] - b'1') as usize]
                        }
                        w if w.starts_with('\\') || matches!(w, "(" | ")" | "~") => continue,
                        w if w.starts_with('"') => {
                            self.take()?;
                            continue;
                        }
                        _ => return Err("Unsupported articulation".into()),
                    };
                    self.output.staves[index]
                        .marks
                        .entry(head)
                        .or_default()
                        .signs
                        .set(mark, true);
                }
                w if w.starts_with('\\') => {
                    let Some(mark) = TOUCH
                        .iter()
                        .chain(ORNAMENTS)
                        .chain(VOLUME)
                        .copied()
                        .chain([Sign::Fermata, Sign::Arpeggio])
                        .find(|sign| sign.command() == w)
                    else {
                        break;
                    };
                    if let Some(pos) = VOLUME.iter().position(|&s| s == mark) {
                        staff.end_hairpin(v, head);
                        v.velocity = [20, 32, 48, 64, 80, 100, 120, 127, 112, 88][pos];
                        for &i in &chord {
                            staff.notes[i].velocity = v.velocity;
                        }
                    }
                    staff.marks.entry(head).or_default().signs.set(mark, true);
                }
                _ => break,
            }
            self.take()?;
        }
        if tie {
            v.tied = chord;
        }
        Ok(())
    }
}

impl Staff {
    fn end_hairpin(&mut self, v: &mut Voice, head: NoteId) {
        if let Some((from, up)) = v.hairpin.take().filter(|&(id, _)| id != head) {
            self.marks.entry(from).or_default().swell = Some((head, up));
        }
    }
}
