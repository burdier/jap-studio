//! Repeat a span of bars in the selected pattern, with a single history entry.
use super::PatternEditor;
use elevate::musical::{
    drums::DrumPatternId,
    model::{InstrumentId, NoteEvent, NoteId},
    time::{Meter, Tick},
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::ui) struct RepeatBars {
    pub pattern: DrumPatternId,
    pub piece: Option<InstrumentId>,
    pub first: usize, // one-based
    pub bars: usize,
    pub copies: usize,
    pub replace: bool,
}

impl RepeatBars {
    pub fn range(self) -> (usize, usize) {
        let start = self.first + self.bars;
        (start, start + self.copies * self.bars - 1)
    }

    fn includes(self, n: &NoteEvent) -> bool {
        self.piece.is_none_or(|id| n.instrument == id)
    }

    pub fn occupied(self, editor: &PatternEditor, meter: Meter) -> usize {
        let (from, to) = self.range();
        let bar = meter.ticks_per_bar();
        let ticks = (from as i64 - 1) * bar..to as i64 * bar;
        editor
            .pattern()
            .notes()
            .iter()
            .filter(|n| self.includes(n) && ticks.contains(&n.start.0))
            .count()
    }
}

impl PatternEditor {
    pub(in crate::ui) fn repeat_bars(
        &mut self,
        request: RepeatBars,
        meter: Meter,
    ) -> Result<&'static str, String> {
        let count = self.step_total_bars(meter);
        if request.pattern != self.session.active
            || !(1..=count).contains(&request.first)
            || !(1..=count + 1 - request.first).contains(&request.bars)
            || !(1..=127).contains(&request.copies)
        {
            return Err("Select a valid range of bars in this pattern".into());
        }
        let bar = meter.ticks_per_bar();
        let first = (request.first as i64 - 1) * bar;
        let span = request.bars as i64 * bar;
        let start = first + span;
        let end = start + span * request.copies as i64;
        let source = self.pattern();
        let source_notes = source
            .notes()
            .iter()
            .filter(|n| request.includes(n) && (first..start).contains(&n.start.0));
        let hits = source_notes.clone().count();
        if hits == 0 {
            return Err("No notes in the source bars".into());
        }
        if !request.replace && request.occupied(self, meter) > 0 {
            return Err("Destination contains notes. Confirm replacement first.".into());
        }
        let mut next = self.session.clone();
        next.set_active_meter(meter);
        if end > source.length().0 {
            next.resize_active(Tick(end))?;
        }
        let mut notes = source.notes().to_vec();
        notes.retain(|n| !request.includes(n) || !(start..end).contains(&n.start.0));
        if hits * request.copies + notes.len() > 65536 {
            return Err("Too many hits in one pattern".into());
        }
        let mut id = source.next_id();
        for n in source_notes {
            for i in 1..=request.copies {
                let mut copy = n.clone();
                copy.id = NoteId(id);
                id = id.checked_add(1).ok_or("No note IDs remaining")?;
                copy.start.0 += span * i as i64;
                copy.duration.0 = copy
                    .duration
                    .0
                    .min(end.max(source.length().0) - copy.start.0);
                notes.push(copy);
            }
        }
        let pattern = &mut next.active_pattern_mut().notes;
        *pattern = pattern.with_notes(notes, id).map_err(|e| e.to_string())?;
        self.session = next;
        self.roll.reset_selection();
        self.options = None;
        self.repeat = None;
        self.roll.viewport.zoom = 1.;
        self.roll.viewport.first_beat = 0.;
        Ok("Pattern repeated")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::pattern_editor::PatternAction;

    #[test]
    fn repeat_extends_in_meter_and_protects_other_pieces_and_existing_hits() {
        let mut e = PatternEditor::default();
        let meter = Meter::new(6, 8).unwrap();
        let bar = meter.ticks_per_bar();
        let kick = e.session.kit.add_sample("kick.wav".into()).unwrap();
        let snare = e.session.kit.add_sample("snare.wav".into()).unwrap();
        e.session.resize_active(Tick(3 * bar)).unwrap();
        let notes = &mut e.session.active_pattern_mut().notes;
        notes
            .add_note(kick, Tick(bar + 15), Tick(75), 39, 85)
            .unwrap();
        notes
            .add_note(snare, Tick(bar + 15), Tick(98), 54, 73)
            .unwrap();
        notes
            .add_note(kick, Tick(2 * bar + 100), Tick(90), 42, 59)
            .unwrap();
        notes
            .add_note(snare, Tick(2 * bar + 90), Tick(80), 56, 63)
            .unwrap();
        let r = RepeatBars {
            pattern: e.session.active,
            piece: Some(kick),
            first: 2,
            bars: 1,
            copies: 3,
            replace: false,
        };
        let original = e.pattern().clone();
        assert_eq!(r.occupied(&e, meter), 1);
        assert!(e.apply(PatternAction::Repeat(r), meter).is_err());
        assert_eq!(&original, e.pattern());
        e.apply(
            PatternAction::Repeat(RepeatBars { replace: true, ..r }),
            meter,
        )
        .unwrap();
        assert_eq!(e.pattern().length().0, 5 * bar);
        assert_eq!(e.pattern().notes().len(), 6);
        for n in original.notes().iter().filter(|n| n.instrument == snare) {
            assert!(e.pattern().notes().contains(n));
        }
        for i in 1..5 {
            assert!(e.pattern().notes().iter().any(|n| n.instrument == kick
                && n.start.0 == i * bar + 15
                && n.pitch == 39
                && n.duration.0 == 75
                && n.velocity == 85));
        }
        let prev = e.pattern().clone();
        assert!(
            e.repeat_bars(
                RepeatBars {
                    first: 1,
                    bars: 5,
                    copies: 127,
                    piece: None,
                    ..r
                },
                meter
            )
            .is_err()
        );
        assert_eq!(e.pattern(), &prev);
        e.repeat_bars(
            RepeatBars {
                first: 1,
                bars: 5,
                copies: 1,
                piece: None,
                ..r
            },
            meter,
        )
        .unwrap();
        assert_eq!(e.pattern().length().0, 10 * bar);
        assert_eq!(e.pattern().notes().len(), 12);
        for n in prev.notes() {
            assert!(
                e.pattern()
                    .notes()
                    .iter()
                    .any(|m| m.instrument == n.instrument
                        && m.start.0 == n.start.0 + 5 * bar
                        && m.id != n.id
                        && n.expression == m.expression)
            );
        }
    }
}
