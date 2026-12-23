//! Editable data: no voices, samples, devices, or screen coordinates.
use super::time::Tick;
use std::collections::HashSet;
use std::fmt;
use std::sync::atomic::{AtomicU32, Ordering};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct InstrumentId(pub u32);
static NEXT_INSTRUMENT_ID: AtomicU32 = AtomicU32::new(1000);

impl InstrumentId {
    pub fn reserve_restored(id: Self) -> Result<(), String> {
        let next = id.0.checked_add(1).ok_or("Instrument ID exhausted")?;
        NEXT_INSTRUMENT_ID.fetch_max(next, Ordering::Relaxed);
        Ok(())
    }

    pub fn fresh() -> Self {
        loop {
            let id = NEXT_INSTRUMENT_ID
                .try_update(Ordering::Relaxed, Ordering::Relaxed, |id| id.checked_add(1))
                .expect("Instrument IDs exhausted");
            if super::edit_ids::accepts(id.into()) {
                return Self(id);
            }
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NoteId(pub u64);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteEvent {
    pub id: NoteId,
    pub instrument: InstrumentId,
    pub start: Tick,
    pub duration: Tick,
    pub pitch: u8,
    pub velocity: u8,
    pub expression: super::note_expression::NoteExpression,
    pub pitch_curve: super::pitch_curve::PitchCurve,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditError {
    InvalidLength,
    NotesBeyondEnd,
    InvalidNote,
    UnknownNote,
    IdsExhausted,
}
impl fmt::Display for EditError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NotesBeyondEnd => "Length would leave notes or controls outside the clip; move or remove those events first",
            Self::InvalidLength => "Pattern must have positive length",
            Self::InvalidNote => "Invalid note: check position, duration, pitch, and velocity",
            Self::UnknownNote => "Note does not exist",
            Self::IdsExhausted => "No note identifiers remaining",
        })
    }
}
impl std::error::Error for EditError {}

/// A pattern allows multiple notes on the same tick. IDs are local and never reused.
/// Editing may allocate; perform outside the audio callback.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pattern {
    pub(crate) original_ly: Option<std::sync::Arc<str>>,
    pub(crate) meter_changes: Vec<(i64, super::time::Meter)>,
    pub(crate) tempo_changes: Vec<(i64, u32)>,
    pub(crate) source_layout: super::notation::SourceLayout,
    pub(crate) source_marks: std::collections::BTreeMap<NoteId, super::notation::SourceMark>,
    pub(super) score_marks: std::collections::BTreeMap<NoteId, super::notation::ScoreMark>,
    pub(super) automation: super::automation::Automation,
    length: Tick,
    pub(super) notes: Vec<NoteEvent>,
    next_id: u64,
}

impl Pattern {
    /// Restores notes with their original IDs; preserves the next free ID.
    pub fn restore(length: Tick, notes: Vec<NoteEvent>) -> Result<Self, EditError> {
        let next_id = notes
            .iter()
            .map(|note| note.id.0)
            .max()
            .unwrap_or(0)
            .checked_add(1)
            .ok_or(EditError::IdsExhausted)?;
        Self::restore_with_next_id(length, notes, next_id)
    }
    pub fn restore_with_next_id(
        length: Tick,
        mut notes: Vec<NoteEvent>,
        next_id: u64,
    ) -> Result<Self, EditError> {
        if length.0 <= 0 || next_id == 0 {
            return Err(EditError::InvalidLength);
        }
        let mut ids = HashSet::new();
        for note in &notes {
            let end = note
                .start
                .0
                .checked_add(note.duration.0)
                .ok_or(EditError::InvalidNote)?;
            if note.id.0 == 0
                || note.id.0 >= next_id
                || !ids.insert(note.id)
                || note.start.0 < 0
                || note.duration.0 <= 0
                || end > length.0
                || !note.expression.valid()
                || note.pitch > 127
                || !(1..=127).contains(&note.velocity)
            {
                return Err(EditError::InvalidNote);
            }
        }
        notes.sort_by_key(|note| note.start);
        Ok(Self {
            original_ly: None,
            meter_changes: Vec::new(),
            tempo_changes: Vec::new(),
            source_marks: Default::default(),
            source_layout: Default::default(),
            score_marks: Default::default(),
            automation: Default::default(),
            length,
            notes,
            next_id,
        })
    }
    pub fn next_id(&self) -> u64 {
        self.next_id
    }
    pub fn new(length: Tick) -> Result<Self, EditError> {
        if length.0 <= 0 {
            return Err(EditError::InvalidLength);
        }
        Ok(Self {
            original_ly: None,
            meter_changes: Vec::new(),
            tempo_changes: Vec::new(),
            source_marks: Default::default(),
            source_layout: Default::default(),
            score_marks: Default::default(),
            automation: Default::default(),
            length,
            notes: Vec::new(),
            next_id: 1,
        })
    }
    /// Changes the end without deleting or trimming notes or reusing their IDs.
    pub fn resize(&mut self, length: Tick) -> Result<(), EditError> {
        if length.0 <= 0 {
            return Err(EditError::InvalidLength);
        }
        if self
            .notes
            .iter()
            .any(|note| note.start.0 + note.duration.0 > length.0)
            || self
                .controls()
                .points()
                .iter()
                .any(|point| point.at >= length)
        {
            return Err(EditError::NotesBeyondEnd);
        }
        self.length = length;
        Ok(())
    }

    pub fn length(&self) -> Tick {
        self.length
    }
    pub fn notes(&self) -> &[NoteEvent] {
        &self.notes
    }

    /// Playback snapshot with substituted pitches; preserves IDs, timing,
    /// expression, automation, and the next free ID of the editable pattern.
    pub fn with_note_pitches(&self, pitches: &[(NoteId, u8)]) -> Result<Self, EditError> {
        let mut copy = self.clone();
        for &(id, pitch) in pitches {
            if pitch > 127 {
                return Err(EditError::InvalidNote);
            }
            let note = copy
                .notes
                .iter_mut()
                .find(|note| note.id == id)
                .ok_or(EditError::UnknownNote)?;
            note.pitch = pitch;
        }
        Ok(copy)
    }

    pub fn add_note(
        &mut self,
        instrument: InstrumentId,
        start: Tick,
        duration: Tick,
        pitch: u8,
        velocity: u8,
    ) -> Result<NoteId, EditError> {
        let end = start
            .0
            .checked_add(duration.0)
            .ok_or(EditError::InvalidNote)?;
        if start.0 < 0
            || duration.0 <= 0
            || end > self.length.0
            || pitch > 127
            || !(1..=127).contains(&velocity)
        {
            return Err(EditError::InvalidNote);
        }
        let id = NoteId(super::edit_ids::next(self.next_id).ok_or(EditError::IdsExhausted)?);
        let next = id.0.checked_add(1).ok_or(EditError::IdsExhausted)?;
        let index = self.notes.partition_point(|note| note.start <= start);
        self.notes.insert(
            index,
            NoteEvent {
                id,
                instrument,
                start,
                duration,
                pitch,
                velocity,
                expression: Default::default(),
                pitch_curve: Default::default(),
            },
        );
        self.next_id = next;
        Ok(id)
    }
    /// Splits a note while preserving its original ID and expression on both halves.
    pub fn split_note(&mut self, id: NoteId, at: Tick) -> Result<NoteId, EditError> {
        let index = self
            .notes
            .iter()
            .position(|note| note.id == id)
            .ok_or(EditError::UnknownNote)?;
        let note = &self.notes[index];
        if at <= note.start || at.0 >= note.start.0 + note.duration.0 {
            return Err(EditError::InvalidNote);
        }
        let new_id = super::edit_ids::next(self.next_id).ok_or(EditError::IdsExhausted)?;
        let next_id = new_id.checked_add(1).ok_or(EditError::IdsExhausted)?;
        let first_duration = at.0 - note.start.0;
        let mut second = note.clone();
        second.id = NoteId(new_id);
        second.start = at;
        second.duration = Tick(note.duration.0 - first_duration);
        second.pitch_curve =
            note.pitch_curve
                .window(first_duration, second.duration.0, note.duration.0);
        let first = &mut self.notes[index];
        first.pitch_curve = first
            .pitch_curve
            .window(0, first_duration, first.duration.0);
        first.duration = Tick(first_duration);
        let insert_at = self.notes.partition_point(|note| note.start <= at);
        let id = second.id;
        self.notes.insert(insert_at, second);
        self.next_id = next_id;
        Ok(id)
    }

    pub fn remove_note(&mut self, id: NoteId) -> Result<(), EditError> {
        let index = self
            .notes
            .iter()
            .position(|note| note.id == id)
            .ok_or(EditError::UnknownNote)?;
        self.notes.remove(index);
        self.retain_score_marks();
        Ok(())
    }
    pub fn set_velocity(&mut self, id: NoteId, velocity: u8) -> Result<(), EditError> {
        if !(1..=127).contains(&velocity) {
            return Err(EditError::InvalidNote);
        }
        let note = self
            .notes
            .iter_mut()
            .find(|note| note.id == id)
            .ok_or(EditError::UnknownNote)?;
        note.velocity = velocity;
        Ok(())
    }
}
