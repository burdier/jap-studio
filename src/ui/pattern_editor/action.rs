//! Drum surface actions. Steps, Song, and roll edit the shared session.
use super::PatternEditor;
use elevate::devices::sampler::{CUTOFF, PITCH_DECAY, PITCH_ENV, RESONANCE, TUNE};
use elevate::devices::sampler::{DrumPadMode, PadFxPreset};
use elevate::musical::{
    drums::{DrumPatternId, DrumPlaybackSource, DrumSongCell},
    grid::NoteGrid,
    model::{EditError, InstrumentId, NoteEvent, NoteId},
    time::{Meter, Tick},
};

#[derive(Clone)]
pub(in crate::ui) enum PatternAction {
    Toggle {
        lane: usize,
        step: usize,
    },
    SplitStep {
        lane: usize,
        step: usize,
    },
    ClearStep {
        lane: usize,
        step: usize,
    },
    Velocity {
        lane: usize,
        step: usize,
        delta: i16,
    },
    StepProbability {
        lane: usize,
        step: usize,
        delta: i16,
    },
    StepPitch {
        lane: usize,
        step: usize,
        delta: i8,
    },
    Swing(i16),
    Select(DrumPatternId),
    NewPattern,
    DeletePattern(DrumPatternId),
    ClearPattern,
    Grid(NoteGrid),
    Bars(i64),
    Duplicate,
    SongCell(DrumSongCell),
    InsertNote {
        piece: InstrumentId,
        at: Tick,
        duration: Tick,
        pitch: u8,
    },
    MoveNote(NoteEvent),
    DeleteNote(NoteId),
    NoteVelocity {
        id: NoteId,
        value: u8,
    },
    SampleParam {
        piece: InstrumentId,
        param: usize,
        value: f32,
    },
    Filter(InstrumentId),
    CycleFilterMode(InstrumentId),
    ToggleReverse(InstrumentId),
    SetPadMode {
        piece: InstrumentId,
        mode: DrumPadMode,
    },
    ApplyPadFx {
        piece: InstrumentId,
        preset: PadFxPreset,
    },
    ApplyChopSettingsToKit(InstrumentId),
    FullSample(InstrumentId),
    RetriggerChoke(InstrumentId),
    Choke {
        piece: InstrumentId,
        delta: i32,
    },
    AddPiece(String),
    RemovePiece(usize),
    AddSample {
        piece: InstrumentId,
        path: String,
    },
    ReplaceSample {
        piece: InstrumentId,
        layer: usize,
        previous: String,
        path: String,
    },
    RemoveSample {
        piece: InstrumentId,
        layer: usize,
    },
    LayerOffset {
        piece: InstrumentId,
        layer: usize,
        value: u16,
    },
    CycleLayerOffsetMode {
        piece: InstrumentId,
        layer: usize,
    },
    PieceTimingOffset {
        piece: InstrumentId,
        value: i16,
    },
    CyclePieceTimingMode {
        piece: InstrumentId,
    },
    LayerVelocity {
        piece: InstrumentId,
        layer: usize,
        upper: bool,
        delta: i16,
    },
    UseSource(DrumPlaybackSource),
    FillLane {
        lane: usize,
        every: usize,
    },
    ClearLane(usize),
    InvertLane(usize),
    ShiftLane {
        lane: usize,
        steps: i64,
    },
    CopyLaneMidi(usize),
    PasteLaneMidi(usize),
    CloneLane {
        lane: usize,
        keep_layers: bool,
        copy_midi: bool,
    },
}

impl PatternEditor {
    #[cfg(feature = "p2p")]
    pub(super) fn action_step(
        &self,
        action: &PatternAction,
    ) -> Option<crate::collaboration::live::DrumStepPresence> {
        let (piece, at, pitch) = match action {
            PatternAction::Toggle { lane, step }
            | PatternAction::SplitStep { lane, step }
            | PatternAction::ClearStep { lane, step }
            | PatternAction::Velocity { lane, step, .. }
            | PatternAction::StepProbability { lane, step, .. }
            | PatternAction::StepPitch { lane, step, .. } => {
                let piece = self.session.kit.pieces.get(*lane)?;
                if *step >= self.step_count() {
                    return None;
                }
                (
                    piece.id,
                    Tick(*step as i64 * self.ticks_per_step()),
                    piece.base_note(),
                )
            }
            PatternAction::InsertNote {
                piece, at, pitch, ..
            } => (*piece, *at, *pitch),
            PatternAction::MoveNote(note) => (note.instrument, note.start, note.pitch),
            PatternAction::DeleteNote(id) | PatternAction::NoteVelocity { id, .. } => {
                let note = self.pattern().notes().iter().find(|n| n.id == *id)?;
                (note.instrument, note.start, note.pitch)
            }
            _ => return None,
        };
        Some(crate::collaboration::live::DrumStepPresence {
            pattern: self.session.active.0,
            piece: piece.0,
            tick: at.0,
            pitch,
        })
    }

    fn toggle(&mut self, lane: usize, step: usize) -> Result<&'static str, EditError> {
        let piece = self
            .session
            .kit
            .pieces
            .get(lane)
            .ok_or(EditError::InvalidNote)?;
        if step >= self.step_count() {
            return Err(EditError::InvalidNote);
        }
        let id = piece.id;
        let pitch = piece.base_note();
        let step_ticks = self.ticks_per_step();
        let start = Tick(step as i64 * step_ticks);
        let step_notes: Vec<_> = self.step_notes(lane, step).cloned().collect();
        let pattern = &mut self.session.active_pattern_mut().notes;
        let step_span = step_ticks.min(pattern.length().0 - start.0);
        if step_notes.is_empty() {
            pattern.add_note(id, start, Tick(step_span), pitch, 100)?;
            Ok("Note added · velocity 100")
        } else if step_notes.len() == 1 {
            for note in step_notes {
                pattern.remove_note(note.id)?;
            }
            Ok("Step cleared")
        } else {
            // Step back roll subdivision (8 → 4 → 2 → 1) before erasing.
            let velocity = step_notes[0].velocity;
            let note_pitch = step_notes[0].pitch;
            let next_count = (step_notes.len() / 2).max(1);
            for note in step_notes {
                pattern.remove_note(note.id)?;
            }
            let slice = (step_span / next_count as i64).max(1);
            for idx in 0..next_count {
                let at = Tick(start.0 + idx as i64 * slice);
                let dur = Tick(slice.min(pattern.length().0 - at.0).max(1));
                pattern.add_note(id, at, dur, note_pitch, velocity)?;
            }
            Ok("Subdivision reduced")
        }
    }

    fn split_step(&mut self, lane: usize, step: usize) -> Result<&'static str, String> {
        const MAX_HITS: usize = 8;
        let notes: Vec<_> = self.step_notes(lane, step).collect();
        let mut pending = notes.as_slice();
        let end_of_step = (step.min(self.step_count()) as i64 + 1) * self.ticks_per_step();
        let mut cuts = Vec::new();
        // All simultaneous notes share the same boundary of the next hit.
        let mut hits = 0;
        let mut added_hits = 0;
        while let Some(first) = pending.first() {
            let start = first.start.0;
            let next = pending.partition_point(|note| note.start.0 == start);
            let (simultaneous, rest) = pending.split_at(next);
            let end = rest.first().map_or(end_of_step, |note| note.start.0);
            let span = simultaneous
                .iter()
                .map(|note| note.duration.0)
                .fold(end - start, i64::min);
            hits += 1;
            if span >= 2 {
                let at = Tick(start + span / 2);
                cuts.extend(simultaneous.iter().map(|note| (note.id, at)));
                added_hits += 1;
            }
            pending = rest;
        }
        if hits + added_hits > MAX_HITS {
            return Err("This step supports a roll of up to 8 hits".into());
        }
        if cuts.is_empty() {
            return Err("No divisible hit on this step".into());
        }
        let pattern = &mut self.session.active_pattern_mut().notes;
        let mut updated = pattern.clone();
        for (id, at) in cuts {
            updated
                .split_note(id, at)
                .map_err(|error| error.to_string())?;
        }
        *pattern = updated;
        Ok("Hit subdivided")
    }

    fn clear_step(&mut self, lane: usize, step: usize) -> Result<&'static str, String> {
        let ids: Vec<_> = self.step_notes(lane, step).map(|note| note.id).collect();
        if ids.is_empty() {
            return Ok("Empty step");
        }
        let pattern = &mut self.session.active_pattern_mut().notes;
        for id in ids {
            pattern.remove_note(id).map_err(|error| error.to_string())?;
        }
        Ok("Step cleared")
    }

    pub(in crate::ui) fn apply(
        &mut self,
        action: PatternAction,
        meter: Meter,
    ) -> Result<&'static str, String> {
        match action {
            PatternAction::Toggle { lane, step } => {
                self.toggle(lane, step).map_err(|error| error.to_string())
            }
            PatternAction::SplitStep { lane, step } => self.split_step(lane, step),
            PatternAction::ClearStep { lane, step } => self.clear_step(lane, step),
            PatternAction::Velocity { lane, step, delta } => {
                let notes: Vec<_> = self
                    .step_notes(lane, step)
                    .map(|note| (note.id, note.velocity))
                    .collect();
                if notes.is_empty() {
                    return Err(EditError::UnknownNote.to_string());
                }
                let pattern = &mut self.session.active_pattern_mut().notes;
                for (id, velocity) in notes {
                    let velocity = (i32::from(velocity) + i32::from(delta)).clamp(1, 127) as u8;
                    pattern
                        .set_velocity(id, velocity)
                        .map_err(|error| error.to_string())?;
                }
                Ok("Velocity updated")
            }
            PatternAction::StepProbability { lane, step, delta } => {
                let ids: Vec<_> = self.step_notes(lane, step).map(|note| note.id).collect();
                if ids.is_empty() {
                    return Err(EditError::UnknownNote.to_string());
                }
                let pattern = &mut self.session.active_pattern_mut().notes;
                let mut notes = pattern.notes().to_vec();
                for note in &mut notes {
                    if ids.contains(&note.id) {
                        let next = (i32::from(note.expression.probability) + i32::from(delta))
                            .clamp(5, 100) as u8;
                        note.expression.probability = next;
                    }
                }
                *pattern = pattern
                    .with_notes(notes, pattern.next_id())
                    .map_err(|error| error.to_string())?;
                Ok("Probability updated")
            }
            PatternAction::StepPitch { lane, step, delta } => {
                let root = self
                    .session
                    .kit
                    .pieces
                    .get(lane)
                    .map(|p| p.base_note())
                    .ok_or_else(|| EditError::InvalidNote.to_string())?;
                let min_pitch = i32::from(root).saturating_sub(24).max(0);
                let max_pitch = (i32::from(root) + 24).min(127);
                let ids: Vec<_> = self.step_notes(lane, step).map(|note| note.id).collect();
                if ids.is_empty() {
                    return Err(EditError::UnknownNote.to_string());
                }
                let pattern = &mut self.session.active_pattern_mut().notes;
                let mut notes = pattern.notes().to_vec();
                for note in &mut notes {
                    if ids.contains(&note.id) {
                        let next = (i32::from(note.pitch) + i32::from(delta))
                            .clamp(min_pitch, max_pitch) as u8;
                        note.pitch = next;
                    }
                }
                *pattern = pattern
                    .with_notes(notes, pattern.next_id())
                    .map_err(|error| error.to_string())?;
                Ok("Step pitch updated")
            }
            PatternAction::Swing(delta) => {
                let pattern = self.session.active_pattern_mut();
                pattern.swing = if delta == i16::MIN {
                    0
                } else {
                    (i32::from(pattern.swing) + i32::from(delta)).clamp(
                        0,
                        i32::from(elevate::musical::drums::DrumPattern::MAX_SWING),
                    ) as u8
                };
                Ok("Pattern swing updated")
            }
            PatternAction::Select(id) => {
                self.session.select(id)?;
                Ok("Pattern selected")
            }
            PatternAction::NewPattern => {
                self.session.set_active_meter(meter);
                self.session.new_pattern()?;
                self.cursor_step = 0;
                Ok("Empty pattern created")
            }
            PatternAction::DeletePattern(id) => {
                self.session.delete_pattern(id)?;
                self.cursor_step = self.cursor_step.min(self.step_count().saturating_sub(1));
                Ok("Pattern deleted")
            }
            PatternAction::ClearPattern => {
                self.session.clear_active_pattern()?;
                self.roll.reset_selection();
                Ok("Pattern cleared")
            }
            PatternAction::Grid(grid) => {
                let cursor = self.cursor_step as i64 * self.ticks_per_step();
                self.session.active_pattern_mut().grid = grid;
                self.cursor_step = (cursor / grid.ticks().0) as usize;
                self.roll.snap = grid;
                Ok("Subdivision updated")
            }
            PatternAction::Bars(delta) => {
                self.session.set_active_meter(meter);
                let pattern = self.session.active_pattern();
                let length = pattern.notes.length().0 + delta * meter.ticks_per_bar();
                if length <= 0 {
                    return Err("Pattern length must be greater than zero".into());
                }
                self.session.resize_active(Tick(length))?;
                Ok("Pattern length updated")
            }
            PatternAction::Duplicate => {
                self.session.set_active_meter(meter);
                self.session.duplicate_active()?;
                Ok("Pattern duplicated")
            }
            PatternAction::SongCell(cell) => {
                let present = !self.session.song.contains(&cell);
                self.session.set_song_cell(cell, present)?;
                if present {
                    self.session.select(cell.pattern)?;
                }
                Ok(if present {
                    "Pattern added to Song"
                } else {
                    "Pattern removed from Song"
                })
            }
            PatternAction::InsertNote {
                piece,
                at,
                duration,
                pitch,
            } => {
                let notes = &mut self.session.active_pattern_mut().notes;
                let id = notes
                    .add_note(piece, at, duration, pitch, 100)
                    .map_err(|error| error.to_string())?;
                self.roll.selected = Some(id);
                Ok("Note inserted")
            }
            PatternAction::MoveNote(note) => {
                let pattern = &mut self.session.active_pattern_mut().notes;
                let mut notes = pattern.notes().to_vec();
                let current = notes
                    .iter_mut()
                    .find(|current| current.id == note.id)
                    .ok_or("Note no longer exists")?;
                *current = note;
                *pattern = pattern
                    .with_notes(notes, pattern.next_id())
                    .map_err(|error| error.to_string())?;
                Ok("Note edited")
            }
            PatternAction::DeleteNote(id) => {
                self.session
                    .active_pattern_mut()
                    .notes
                    .remove_note(id)
                    .map_err(|error| error.to_string())?;
                self.roll.selected = None;
                Ok("Note deleted")
            }
            PatternAction::NoteVelocity { id, value } => {
                self.session
                    .active_pattern_mut()
                    .notes
                    .set_velocity(id, value)
                    .map_err(|error| error.to_string())?;
                Ok("Velocity updated")
            }
            PatternAction::UseSource(source) => {
                self.session.source = source;
                Ok("Drum source selected")
            }
            PatternAction::AddPiece(path) => {
                self.session.kit.add_sample(path)?;
                let lane = self.session.kit.pieces.len() - 1;
                self.cursor_lane = lane;
                self.mpc.bank = (lane / super::MPC_PAD_COUNT).min(super::MPC_BANK_COUNT - 1);
                self.mpc.selected_pad = lane % super::MPC_PAD_COUNT;
                self.roll.piece = None;
                self.roll.reset_selection();
                self.mixer_open = false;
                self.steps_scroll.scroll_to_item(self.cursor_lane);
                Ok("Sample added to kit")
            }
            PatternAction::RemovePiece(lane) => {
                let removed = self.session.remove_piece(lane)?;
                if self.roll.piece == Some(removed) {
                    self.roll.piece = None;
                    self.roll.reset_selection();
                } else if self
                    .roll
                    .selected
                    .is_some_and(|id| !self.pattern().notes().iter().any(|note| note.id == id))
                {
                    self.roll.reset_selection();
                }
                if self.session.kit.pieces.is_empty() {
                    self.cursor_lane = 0;
                    self.inspector_open = false;
                    self.mixer_open = false;
                    self.options = None;
                } else {
                    self.cursor_lane = self
                        .cursor_lane
                        .min(self.session.kit.pieces.len().saturating_sub(1));
                }
                Ok("Piece removed from kit")
            }
            PatternAction::FillLane { lane, every } => self.fill_lane(lane, every),
            PatternAction::ClearLane(lane) => self.clear_lane(lane),
            PatternAction::InvertLane(lane) => self.invert_lane(lane),
            PatternAction::ShiftLane { lane, steps } => self.shift_lane(lane, steps),
            PatternAction::CopyLaneMidi(lane) => self.copy_lane_midi(lane),
            PatternAction::PasteLaneMidi(lane) => self.paste_lane_midi(lane),
            PatternAction::CloneLane {
                lane,
                keep_layers,
                copy_midi,
            } => self.clone_lane(lane, keep_layers, copy_midi),
            PatternAction::ApplyChopSettingsToKit(source_id) => {
                self.apply_chop_settings_to_kit(source_id)
            }
            action => self.apply_inspector(action),
        }
    }

    fn fill_lane(&mut self, lane: usize, every: usize) -> Result<&'static str, String> {
        let step_stride = every.max(1);
        let piece = self
            .session
            .kit
            .pieces
            .get(lane)
            .ok_or("Piece no longer exists")?;
        let id = piece.id;
        let pitch = piece.base_note();
        let steps = self.step_count();
        let step_ticks = self.ticks_per_step();
        let pattern = &mut self.session.active_pattern_mut().notes;
        let length = pattern.length().0;
        let mut notes: Vec<_> = pattern
            .notes()
            .iter()
            .filter(|note| note.instrument != id)
            .cloned()
            .collect();
        let mut next_id = pattern.next_id();
        for step in (0..steps).step_by(step_stride) {
            let start = step as i64 * step_ticks;
            if start >= length {
                break;
            }
            let duration = step_ticks.min(length - start);
            notes.push(NoteEvent {
                id: NoteId(next_id),
                instrument: id,
                start: Tick(start),
                duration: Tick(duration),
                pitch,
                velocity: 100,
                expression: Default::default(),
                pitch_curve: Default::default(),
            });
            next_id += 1;
        }
        *pattern = pattern
            .with_notes(notes, next_id)
            .map_err(|error| error.to_string())?;
        Ok("Row filled")
    }

    fn clear_lane(&mut self, lane: usize) -> Result<&'static str, String> {
        let id = self
            .session
            .kit
            .pieces
            .get(lane)
            .ok_or("Piece no longer exists")?
            .id;
        let pattern = &mut self.session.active_pattern_mut().notes;
        let notes: Vec<_> = pattern
            .notes()
            .iter()
            .filter(|note| note.instrument != id)
            .cloned()
            .collect();
        *pattern = pattern
            .with_notes(notes, pattern.next_id())
            .map_err(|error| error.to_string())?;
        Ok("Row cleared")
    }

    fn invert_lane(&mut self, lane: usize) -> Result<&'static str, String> {
        let piece = self
            .session
            .kit
            .pieces
            .get(lane)
            .ok_or("Piece no longer exists")?;
        let id = piece.id;
        let pitch = piece.base_note();
        let steps = self.step_count();
        let step_ticks = self.ticks_per_step();
        let occupied: Vec<bool> = (0..steps)
            .map(|step| self.step_notes(lane, step).next().is_some())
            .collect();
        let pattern = &mut self.session.active_pattern_mut().notes;
        let length = pattern.length().0;
        let mut notes: Vec<_> = pattern
            .notes()
            .iter()
            .filter(|note| note.instrument != id)
            .cloned()
            .collect();
        let mut next_id = pattern.next_id();
        for (step, has_note) in occupied.into_iter().enumerate() {
            if has_note {
                continue;
            }
            let start = step as i64 * step_ticks;
            if start >= length {
                break;
            }
            let duration = step_ticks.min(length - start);
            notes.push(NoteEvent {
                id: NoteId(next_id),
                instrument: id,
                start: Tick(start),
                duration: Tick(duration),
                pitch,
                velocity: 100,
                expression: Default::default(),
                pitch_curve: Default::default(),
            });
            next_id += 1;
        }
        *pattern = pattern
            .with_notes(notes, next_id)
            .map_err(|error| error.to_string())?;
        Ok("Steps inverted")
    }

    fn shift_lane(&mut self, lane: usize, steps: i64) -> Result<&'static str, String> {
        let id = self
            .session
            .kit
            .pieces
            .get(lane)
            .ok_or("Piece no longer exists")?
            .id;
        let offset = steps * self.ticks_per_step();
        let pattern = &mut self.session.active_pattern_mut().notes;
        let length = pattern.length().0;
        let mut notes = pattern.notes().to_vec();
        for note in &mut notes {
            if note.instrument == id {
                let start = (note.start.0 + offset).rem_euclid(length);
                note.start = Tick(start);
                note.duration = Tick(note.duration.0.min(length - start).max(1));
            }
        }
        *pattern = pattern
            .with_notes(notes, pattern.next_id())
            .map_err(|error| error.to_string())?;
        Ok("Row shifted")
    }

    fn copy_lane_midi(&mut self, lane: usize) -> Result<&'static str, String> {
        let piece = self
            .session
            .kit
            .pieces
            .get(lane)
            .ok_or("Piece no longer exists")?;
        let id = piece.id;
        let base_note = piece.base_note();
        let notes: Vec<_> = self
            .pattern()
            .notes()
            .iter()
            .filter(|note| note.instrument == id)
            .cloned()
            .collect();
        self.copied_lane = Some(super::CopiedLane { base_note, notes });
        Ok("Row MIDI copied")
    }

    fn paste_lane_midi(&mut self, lane: usize) -> Result<&'static str, String> {
        let copied = self.copied_lane.as_ref().ok_or("Copy a row's MIDI first")?;
        let piece = self
            .session
            .kit
            .pieces
            .get(lane)
            .ok_or("Piece no longer exists")?;
        let target_id = piece.id;
        let pitch_shift = i16::from(piece.base_note()) - i16::from(copied.base_note);
        let source_notes = copied.notes.clone();
        let pattern = &mut self.session.active_pattern_mut().notes;
        let length = pattern.length().0;
        let mut notes: Vec<_> = pattern
            .notes()
            .iter()
            .filter(|note| note.instrument != target_id)
            .cloned()
            .collect();
        let mut next_id = pattern.next_id();
        for mut note in source_notes {
            if note.start.0 >= length {
                continue;
            }
            note.id = NoteId(next_id);
            note.instrument = target_id;
            note.pitch = (i16::from(note.pitch) + pitch_shift).clamp(0, 127) as u8;
            note.duration = Tick(note.duration.0.min(length - note.start.0).max(1));
            notes.push(note);
            next_id += 1;
        }
        *pattern = pattern
            .with_notes(notes, next_id)
            .map_err(|error| error.to_string())?;
        Ok("MIDI pasted into row")
    }

    fn clone_lane(
        &mut self,
        lane: usize,
        keep_layers: bool,
        copy_midi: bool,
    ) -> Result<&'static str, String> {
        let source_id = self
            .session
            .kit
            .pieces
            .get(lane)
            .ok_or("Piece no longer exists")?
            .id;
        let new_id = self.session.kit.clone_piece(lane, keep_layers)?;
        if copy_midi {
            let pattern = &mut self.session.active_pattern_mut().notes;
            let mut notes = pattern.notes().to_vec();
            let mut next_id = pattern.next_id();
            let cloned: Vec<_> = notes
                .iter()
                .filter(|note| note.instrument == source_id)
                .cloned()
                .collect();
            for mut note in cloned {
                note.id = NoteId(next_id);
                note.instrument = new_id;
                notes.push(note);
                next_id += 1;
            }
            *pattern = pattern
                .with_notes(notes, next_id)
                .map_err(|error| error.to_string())?;
        }
        self.cursor_lane = lane + 1;
        self.steps_scroll.scroll_to_item(self.cursor_lane);
        Ok(match (keep_layers, copy_midi) {
            (false, true) => "Shadow clone created (MIDI only)",
            (true, true) => "Piece and pattern cloned",
            _ => "Instrument cloned",
        })
    }

    fn apply_chop_settings_to_kit(
        &mut self,
        source_id: InstrumentId,
    ) -> Result<&'static str, String> {
        let source = self
            .session
            .kit
            .pieces
            .iter()
            .find(|piece| piece.id == source_id)
            .ok_or("Piece no longer exists")?
            .clone();
        let src_path = source.layers.first().map(|layer| layer.source.clone());
        let has_siblings = src_path.as_ref().is_some_and(|path| {
            self.session
                .kit
                .pieces
                .iter()
                .filter(|piece| {
                    piece.id != source_id
                        && piece
                            .layers
                            .first()
                            .is_some_and(|layer| &layer.source == path)
                })
                .count()
                > 0
        });
        for piece in &mut self.session.kit.pieces {
            if piece.id == source_id {
                continue;
            }
            let same_source = !has_siblings
                || src_path.as_ref().is_some_and(|path| {
                    piece
                        .layers
                        .first()
                        .is_some_and(|layer| &layer.source == path)
                });
            if !same_source {
                continue;
            }
            let mode = source.sampler.pad_mode();
            piece.sampler.set_pad_mode(mode);
            piece.sampler.reverse = source.sampler.reverse;
            piece.sampler.filter = source.sampler.filter;
            piece.sampler.filter_mode = source.sampler.filter_mode;
            piece.sampler.choke = source.sampler.choke;
            piece.choke_group = source.choke_group;
            for param in [TUNE, CUTOFF, RESONANCE, PITCH_ENV, PITCH_DECAY] {
                piece.sampler.set(param, source.sampler.get(param));
            }
        }
        Ok(if has_siblings {
            "Applied pad mode & FX to all chops of this sample"
        } else {
            "Applied pad mode & FX to all kit pads"
        })
    }
}
