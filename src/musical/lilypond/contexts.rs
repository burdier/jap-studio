use super::{Reader, Voice, settings::clean, unquote};
impl Reader<'_> {
    pub(super) fn simultaneous(
        &mut self,
        v: &mut Voice,
        depth: u8,
        close: &str,
    ) -> Result<(), String> {
        let mut end = v.pos;
        let mut incoming = std::mem::take(&mut v.parallel_ties);
        incoming.insert(0, std::mem::take(&mut v.tied));
        let mut continuation = Vec::new();
        let mut branch = 0;
        let mut first_relative = None;
        while !self.eat(close)? {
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
            if branch == 0 {
                first_relative = v.relative;
            }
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
        if self.old_relative && branch > 0 {
            v.relative = first_relative;
        }
        v.pos = end;
        Ok(())
    }

    pub(super) fn context(&mut self, v: &mut Voice, depth: u8, reuse: bool) -> Result<(), String> {
        let kind = unquote(self.take()?);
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
            "Lyrics" => {
                if self.eat("\\lyricsto")? {
                    return self.lyrics(v, true);
                }
                return self.lyrics(v, false);
            }
            "ChordNames" => {
                child.staff = None;
                self.staff(&mut child)?;
            }
            "PianoStaff" | "GrandStaff" | "Staff" | "RhythmicStaff" | "TabStaff" => {
                let piano = matches!(kind, "PianoStaff" | "GrandStaff");
                let existing = (!id.is_empty() && reuse)
                    .then(|| self.output.staves.iter().position(|s| s.context_id == id))
                    .flatten();
                if let Some(i) = existing {
                    child.staff = Some(i);
                } else if piano || !v.staff.is_some_and(|i| self.output.staves[i].piano) {
                    child.staff = None;
                    let index = self.staff(&mut child)?;
                    let staff = &mut self.output.staves[index];
                    staff.piano = piano;
                    staff.context_id = id.to_owned();
                    staff.name = if label.is_empty() { clean(id) } else { label };
                } else if let Some(i) = v.staff {
                    let hands = &mut self.output.staves[i].hands;
                    child.lower = Some(*hands > 0);
                    *hands += 1;
                }
            }
            "Voice" | "voice" | "TabVoice" | "CueVoice" => {
                let staff = self.staff(&mut child)?;
                if !id.is_empty() {
                    child.voice = (self.output.staves[staff].voices.len() + 1).min(255) as u8;
                    named = Some((staff, self.output.staves[staff].notes.len()));
                }
                v.staff = child.staff;
            }
            "FiguredBass" | "Dynamics" => {
                child.staff = None;
            }
            "StaffGroup" | "SemiChoirStaff" | "ChoirStaff" | "Score" => {}
            _ => return Err(format!("Unsupported LilyPond context {kind}")),
        }
        self.music(&mut child, depth)?;
        if let Some((i, start)) = named {
            let staff = &mut self.output.staves[i];
            staff.voices.insert(id.into(), start..staff.notes.len());
        }
        if reuse && kind == "Staff" && v.staff.is_none() && child.pos == v.pos {
            v.staff = child.staff;
        }
        if matches!(kind, "Voice" | "voice" | "TabVoice" | "CueVoice") {
            v.relative = child.relative;
            v.duration = child.duration;
        }
        v.pos = child.pos;
        Ok(())
    }
}
