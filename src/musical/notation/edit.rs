//! Notation changes are project edits. MIDI timing, pitch, dynamics, controls
//! and note identities remain exactly as recorded.
use super::{Line, NoteId, Pattern, Score, Sign, Signs, UNIT, rhythm};

/// Notation only. The scheduler and MIDI writers always use the original note event.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ScoreMark {
    /// Zero follows the transcription. Other values are in written ticks.
    pub ticks: u16,
    pub tie: Tie,
    pub slur_to: Option<NoteId>,
    pub signs: Signs,
    pub swell: Option<(NoteId, bool)>,
    pub pedal_to: Option<NoteId>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tie {
    #[default]
    Auto,
    Separate,
    Split,
    To(NoteId),
}

impl Pattern {
    pub fn score_mark(&self, id: NoteId) -> ScoreMark {
        self.score_marks.get(&id).copied().unwrap_or_default()
    }

    pub(crate) fn set_score_mark(&mut self, id: NoteId, mark: ScoreMark) {
        if mark == ScoreMark::default() {
            self.score_marks.remove(&id);
        } else {
            self.score_marks.insert(id, mark);
        }
    }

    pub(crate) fn retain_score_marks(&mut self) {
        if self.score_marks.is_empty() && self.source_marks.is_empty() {
            return;
        }
        let ids: std::collections::HashSet<_> = self.notes.iter().map(|n| n.id).collect();
        self.source_marks.retain(|id, _| ids.contains(id));
        self.score_marks.retain(|id, mark| {
            if matches!(mark.tie,Tie::To(to) if !ids.contains(&to)) {
                mark.tie = Tie::Auto;
            }
            mark.slur_to = mark.slur_to.filter(|to| ids.contains(to));
            mark.swell = mark.swell.filter(|(to, _)| ids.contains(to));
            mark.pedal_to = mark.pedal_to.filter(|to| ids.contains(to));
            ids.contains(id) && *mark != ScoreMark::default()
        });
    }
}

#[derive(Clone, Copy, Debug)]
pub enum ScoreEdit {
    Duration(i64),
    Sign(Sign),
    Line(Line),
    Tie,
    Slur,
    Reset,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScoreEditError {
    Selection,
    Line,
    Chord,
    Duration,
    Tie,
    Slur,
}

impl Score {
    /// Link validation uses the same voice allocation as the engraver.
    /// Edits are made on the complete score so a page turn cannot clip a tie.
    pub fn edit(
        &self,
        pattern: &Pattern,
        ids: &[NoteId],
        edit: ScoreEdit,
    ) -> Result<Pattern, ScoreEditError> {
        let mut selected: Vec<_> = self.notes.iter().filter(|n| ids.contains(&n.id)).collect();
        if selected.is_empty() || selected.len() != ids.len() || self.first != 0 {
            return Err(ScoreEditError::Selection);
        }
        selected.sort_by_key(|n| n.start);
        let first = selected[0];
        let mut target = first.mark;
        let mut check = None;
        match edit {
            ScoreEdit::Duration(ticks) => {
                if ticks < UNIT
                    || ticks % UNIT != 0
                    || ticks > u16::MAX as i64
                    || selected.iter().any(|n| n.start + ticks > self.end)
                {
                    return Err(ScoreEditError::Duration);
                }
            }
            ScoreEdit::Sign(Sign::Arpeggio) => {
                let bass = self.piano.map_or(self.bass, |p| first.lower(p));
                if !self
                    .voices(bass)
                    .iter()
                    .flatten()
                    .any(|chord| chord.len() > 1 && chord.iter().any(|n| n.id == first.id))
                {
                    return Err(ScoreEditError::Chord);
                }
            }
            ScoreEdit::Line(kind) => {
                let last = selected.last().unwrap();
                let current = match kind {
                    Line::Pedal => target.pedal_to,
                    _ => target
                        .swell
                        .filter(|(_, up)| *up == (kind == Line::Crescendo))
                        .map(|(id, _)| id),
                };
                let end = if current.is_some() && (selected.len() == 1 || current == Some(last.id))
                {
                    None
                } else if last.start > first.start {
                    check = Some(edit);
                    Some(last.id)
                } else {
                    return Err(ScoreEditError::Line);
                };
                if kind == Line::Pedal {
                    target.pedal_to = end;
                } else {
                    target.swell = end.map(|id| (id, kind == Line::Crescendo));
                }
            }
            ScoreEdit::Reset | ScoreEdit::Sign(_) => {}
            ScoreEdit::Tie if selected.len() == 1 => {
                target.tie = match target.tie {
                    Tie::Auto if rhythm::automatic_tie(self.meter, first) => Tie::Separate,
                    Tie::Auto if first.end - first.start >= 2 * UNIT => Tie::Split,
                    Tie::Auto => return Err(ScoreEditError::Duration),
                    _ => Tie::Auto,
                };
            }
            ScoreEdit::Tie => {
                let [a, b] = selected.as_slice() else {
                    return Err(ScoreEditError::Tie);
                };
                if a.mark.tie == Tie::To(b.id) {
                    target.tie = Tie::Auto;
                } else {
                    if a.end != b.start || a.pitch != b.pitch {
                        return Err(ScoreEditError::Tie);
                    }
                    target.tie = Tie::To(b.id);
                    check = Some(edit);
                }
            }
            ScoreEdit::Slur => {
                if target.slur_to.is_some()
                    && (selected.len() == 1 || selected.last().map(|n| n.id) == target.slur_to)
                {
                    target.slur_to = None;
                } else {
                    let [a, b] = selected.as_slice() else {
                        return Err(ScoreEditError::Slur);
                    };
                    if a.start >= b.start {
                        return Err(ScoreEditError::Slur);
                    }
                    target.slur_to = Some(b.id);
                    check = Some(edit);
                }
            }
        }
        let mut result = pattern.clone();
        match edit {
            ScoreEdit::Sign(sign) => {
                let on = !first.mark.signs.contains(sign);
                for &id in ids {
                    let mut mark = result.score_mark(id);
                    mark.signs.set(sign, on);
                    result.set_score_mark(id, mark);
                }
            }
            ScoreEdit::Duration(ticks) => {
                for &id in ids {
                    let mut mark = result.score_mark(id);
                    mark.ticks = ticks as u16;
                    mark.tie = Tie::Auto;
                    result.set_score_mark(id, mark);
                }
            }
            ScoreEdit::Reset => {
                result.score_marks.retain(|id, mark| {
                    mark.swell = mark.swell.filter(|(to, _)| !ids.contains(to));
                    mark.pedal_to = mark.pedal_to.filter(|to| !ids.contains(to));
                    if mark.slur_to.is_some_and(|id| ids.contains(&id)) {
                        mark.slur_to = None;
                    }
                    if matches!(mark.tie, Tie::To(id) if ids.contains(&id)) {
                        mark.tie = Tie::Auto;
                    }
                    !ids.contains(id) && *mark != ScoreMark::default()
                });
            }
            ScoreEdit::Tie | ScoreEdit::Slur | ScoreEdit::Line(_) => {
                result.set_score_mark(first.id, target)
            }
        }
        if let Some(link) = check {
            let score = Score::read(
                &result,
                self.meter,
                None,
                super::Reading {
                    bass: self.bass,
                    piano: self.piano,
                    performance: self.performance,
                    ..Default::default()
                },
            );
            let bass = self.piano.map_or(self.bass, |p| first.lower(p));
            let voices = score.voices(bass);
            if !voices
                .iter()
                .any(|voice| rhythm::resolved(voice, first.id, link))
            {
                return Err(match link {
                    ScoreEdit::Slur => ScoreEditError::Slur,
                    ScoreEdit::Tie => ScoreEditError::Tie,
                    _ => ScoreEditError::Line,
                });
            }
        }
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::musical::{
        model::InstrumentId,
        notation::Piano,
        scheduler::PreparedPattern,
        time::{Meter, PPQ, Tick, TimeBase},
    };

    #[test]
    fn cantabile_across_a_barline_preserves_the_recording_and_respects_edited_values() {
        let meter = Meter::new(3, 4).unwrap();
        let mut pattern = Pattern::new(Tick(9 * PPQ)).unwrap();
        for i in 0..6 {
            pattern
                .add_note(InstrumentId(1), Tick(i * PPQ), Tick(710), 48, 75)
                .unwrap();
        }
        let a = pattern
            .add_note(InstrumentId(1), Tick(0), Tick(720), 68, 80)
            .unwrap();
        let b = pattern
            .add_note(InstrumentId(1), Tick(487), Tick(970), 75, 90)
            .unwrap();
        pattern
            .add_note(InstrumentId(1), Tick(6 * PPQ), Tick(480), 72, 82)
            .unwrap();
        let mut piano = Piano::analyze(&pattern);
        piano.fifths = -3;
        let project = |p: &Pattern| Score::project(p, meter, false, None, Some(piano));
        let full = project(&pattern);
        assert!(full.lilypond(false).unwrap().contains("8~ ees''2~ ees''2."));
        let page = Score::project(&pattern, meter, false, Some((1, 1)), Some(piano))
            .lilypond(true)
            .unwrap();
        assert!(page.contains(&format!("n{}-2880", b.0)));
        assert!(page.contains("2.\\repeatTie"));
        let unlinked = full.edit(&pattern, &[b], ScoreEdit::Tie).unwrap();
        assert!(!project(&unlinked).lilypond(false).unwrap().contains('~'));
        let edited = full
            .edit(&pattern, &[b], ScoreEdit::Duration(PPQ * 3 / 2))
            .unwrap();
        let phrased = project(&edited)
            .edit(&edited, &[b, a], ScoreEdit::Slur)
            .unwrap();
        let source = project(&phrased).lilypond(false).unwrap();
        assert!(source.contains("8(") && source.contains("4.)"));
        assert_eq!(pattern.notes(), phrased.notes());
        let events = |p: &Pattern| {
            PreparedPattern::compile(p, TimeBase::new(48000, 120.).unwrap())
                .unwrap()
                .all_events()
                .collect::<Vec<_>>()
        };
        assert_eq!(events(&pattern), events(&phrased));
        assert_eq!(
            project(&phrased)
                .edit(&phrased, &[b], ScoreEdit::Reset)
                .unwrap(),
            pattern
        );
    }

    #[test]
    fn ties_connect_only_matching_consecutive_heads_and_do_not_survive_deleted_targets() {
        let mut p = Pattern::new(Tick(4 * PPQ)).unwrap();
        let mut ids = Vec::new();
        for (i, pitch) in [60, 60, 62].into_iter().enumerate() {
            ids.push(
                p.add_note(InstrumentId(1), Tick(i as i64 * PPQ), Tick(PPQ), pitch, 85)
                    .unwrap(),
            );
        }
        let score = |p: &Pattern| Score::new(p, Meter::default(), false, None);
        assert_eq!(
            score(&p).edit(&p, &ids[1..], ScoreEdit::Tie),
            Err(ScoreEditError::Tie)
        );
        let split = score(&p).edit(&p, &ids[..1], ScoreEdit::Tie).unwrap();
        assert!(score(&split).lilypond(false).unwrap().contains("c'8~ c'8"));
        let mut tied = score(&p).edit(&p, &ids[..2], ScoreEdit::Tie).unwrap();
        assert!(score(&tied).lilypond(false).unwrap().contains("c'4~ c'4"));
        assert_eq!(
            score(&tied).edit(&tied, &ids[..2], ScoreEdit::Tie).unwrap(),
            p
        );
        tied.remove_note(ids[1]).unwrap();
        assert_eq!(tied.score_mark(ids[0]), ScoreMark::default());
    }
}
