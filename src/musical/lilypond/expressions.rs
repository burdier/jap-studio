use super::{NoteId, Reader, Staff, Voice};
use crate::musical::notation::{FINGERS, ORNAMENTS, Sign, TOUCH, VOLUME};
impl Reader<'_> {
    pub(super) fn post_events(
        &mut self,
        v: &mut Voice,
        index: usize,
        chord: Vec<usize>,
    ) -> Result<(), String> {
        let mut tie = false;
        let Some(&first) = chord.first() else {
            loop {
                match self.peek() {
                    "[" | "]" | "\\fermata" | "\\(" | "\\)" => {
                        self.take()?;
                    }
                    "_" | "^" | "-"
                        if self.tokens.get(self.index + 1).is_some_and(|t| {
                            matches!(t.word, "\\(" | "\\)" | "\\markup") || t.word.starts_with('"')
                        }) =>
                    {
                        self.take()?;
                        self.value()?;
                    }
                    _ => break,
                }
            }
            return Ok(());
        };
        let head = self.output.staves[index].notes[first].id;
        if let Some(mark) = v.pending_dynamic.take() {
            self.output.staves[index]
                .marks
                .entry(head)
                .or_default()
                .signs
                .set(mark, true);
        }
        loop {
            let word = self.peek();
            if word == "\\markup" {
                self.value()?;
                continue;
            }
            if word == "\\tweak" {
                self.take()?;
                self.tweak()?;
                continue;
            }
            let word = super::scripts::alias(word);
            let staff = &mut self.output.staves[index];
            match word {
                "~" => tie = true,
                "[" | "]" | "\\(" | "\\)" | "\\noBeam" | "\\startTextSpan" | "\\stopTextSpan"
                | "\\cresc" | "\\dim" | "\\decresc" | "\\startTrillSpan" | "\\stopTrillSpan"
                | "\\repeatTie" | "\\espressivo" | "\\glissando" | "\\upbow" | "\\downbow" => {}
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
                        "0" | "+" => {
                            self.take()?;
                            continue;
                        }
                        "[" | "]" => continue,
                        "tr" => Sign::Trill,
                        "|" => Sign::Staccatissimo,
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
                        w if (w.len() > 1
                            && w.chars().all(char::is_alphabetic)
                            && super::events::spelling(w, self.language).is_err())
                            || w.starts_with("#(make-dynamic-script ")
                            || w.starts_with('"')
                            || (w.len() > 1 && w.bytes().all(|c| matches!(c, b'0'..=b'5'))) =>
                        {
                            self.take()?;
                            continue;
                        }
                        _ => return Err("Unsupported articulation".into()),
                    };
                    let signs = &mut self.output.staves[index]
                        .marks
                        .entry(head)
                        .or_default()
                        .signs;
                    if !matches!(mark, Sign::Accent | Sign::Marcato)
                        || !(signs.contains(Sign::Staccatissimo) || signs.contains(Sign::Staccato))
                    {
                        signs.set(mark, true);
                    }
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
        if !tie && v.tied.is_empty() {
            let staff = &mut self.output.staves[index];
            if let Some(mark) = staff.marks.get(&head) {
                // LilyPond script-init.ly. This is a new import, never a
                // destructive transform on an existing piano-roll performance.
                let signs = mark.signs;
                let at = staff.notes[first].start.0;
                let bpm = self.output.changes.range(..=at).next_back().map_or_else(
                    || self.output.tempo.map_or(60., |t| t.bpm()),
                    |(_, m)| *m as f64 / 1000.,
                );
                for &i in &chord {
                    let note = &mut staff.notes[i];
                    let written = note.duration.0;
                    let gate = if signs.contains(Sign::Staccato) {
                        (written / 2).min((bpm * 8.).round() as i64)
                    } else if signs.contains(Sign::Portato) {
                        written * 3 / 4
                    } else if signs.contains(Sign::Staccatissimo) {
                        (bpm * 2.).round() as i64
                    } else {
                        break;
                    };
                    if gate > 0 && gate < written {
                        let source = staff.source.entry(note.id).or_default();
                        source.written = written;
                        source.gate = gate;
                        note.duration.0 = gate;
                    }
                }
            }
        }
        if tie {
            v.tied = chord;
        }
        Ok(())
    }
}

impl Staff {
    pub(super) fn end_hairpin(&mut self, v: &mut Voice, head: NoteId) {
        if let Some((from, up)) = v.hairpin.take().filter(|&(id, _)| id != head) {
            self.marks.entry(from).or_default().swell = Some((head, up));
        }
    }
}
