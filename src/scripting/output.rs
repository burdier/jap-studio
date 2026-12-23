//! Result validation and bounded expansion of cuts/notes requested by Lua.
use crate::musical::{
    clip::MidiClip,
    model::{NoteEvent, NoteId, Pattern},
    time::Tick,
};
use mlua::Table;
use std::collections::HashSet;

pub const MAX_NOTES: usize = 16_384;

pub struct MidiEdit {
    pub pattern: Pattern,
    /// (new ID, source note), for cuts and generated notes.
    pub(super) descendants: Vec<(NoteId, NoteId)>,
    unselected_descendants: HashSet<NoteId>,
}

impl MidiEdit {
    /// Re-incorporates omitted notes without changing the order of simultaneous notes/chords.
    /// Iterating in the original order also preserves stability on a no-op.
    pub(super) fn restore_context(&mut self, original: &Pattern) -> Result<(), String> {
        let len = original.notes().len() + self.descendants.len();
        if len > MAX_NOTES {
            return Err("Result exceeds 16384 notes".into());
        }
        let edited: std::collections::HashMap<_, _> =
            self.pattern.notes().iter().map(|n| (n.id, n)).collect();
        let mut children: std::collections::HashMap<NoteId, Vec<NoteId>> = Default::default();
        for (new, parent) in &self.descendants {
            children.entry(*parent).or_default().push(*new);
        }
        let mut notes = Vec::with_capacity(len);
        for note in original.notes() {
            notes.push(edited.get(&note.id).copied().unwrap_or(note).clone());
            if let Some(ids) = children.get(&note.id) {
                notes.extend(ids.iter().map(|id| edited[id].clone()));
            }
        }
        self.pattern = original
            .with_notes(notes, self.pattern.next_id())
            .map_err(|e| e.to_string())?;
        Ok(())
    }
    /// The host checks identity and snapshot before applying. Current mute state
    /// is inherited without overwriting a mute change that occurred while the worker was running.
    pub fn apply(self, clip: &mut MidiClip, selection: &mut Vec<NoteId>) {
        let selected: std::collections::HashSet<_> = selection.iter().copied().collect();
        for (new, original) in self.descendants {
            if clip.muted_notes.contains(&original) {
                clip.muted_notes.insert(new);
            }
            if selected.contains(&original) && !self.unselected_descendants.contains(&new) {
                selection.push(new);
            }
        }
        clip.replace_pattern(self.pattern);
    }
}

pub(super) fn decode(notes: Table, pattern: &Pattern) -> Result<MidiEdit, String> {
    if super::arrays::length(&notes, MAX_NOTES)? != pattern.notes().len() {
        return Err("Use note.cuts to subdivide; do not add or remove rows from notes".into());
    }
    let mut changed = Vec::with_capacity(pattern.notes().len());
    let mut descendants = Vec::new();
    let mut next_id = pattern.next_id();
    for (index, original) in pattern.notes().iter().enumerate() {
        let row: Table = notes.raw_get(index + 1).map_err(|e| e.to_string())?;
        let id: u64 = row.raw_get("id").map_err(|e| e.to_string())?;
        if id != original.id.0 {
            return Err("Script cannot change a note's identity".into());
        }
        let mut note = original.clone();
        note.start = Tick(row.raw_get("start").map_err(|e| e.to_string())?);
        note.duration = Tick(row.raw_get("duration").map_err(|e| e.to_string())?);
        note.pitch = row.raw_get("pitch").map_err(|e| e.to_string())?;
        note.velocity = row.raw_get("velocity").map_err(|e| e.to_string())?;
        note.expression.release_velocity = row
            .raw_get::<Option<u8>>("release_velocity")
            .map_err(|e| e.to_string())?
            .unwrap_or(original.expression.release_velocity);
        note.expression.pan = row
            .raw_get::<Option<i8>>("pan")
            .map_err(|e| e.to_string())?
            .unwrap_or(original.expression.pan);
        note.expression.probability = row
            .raw_get::<Option<u8>>("probability")
            .map_err(|e| e.to_string())?
            .unwrap_or(original.expression.probability);
        let end = note
            .start
            .0
            .checked_add(note.duration.0)
            .ok_or("Invalid note end")?;
        if note.start.0 < 0 || note.duration.0 <= 0 || end > pattern.length().0 {
            return Err("Invalid note position or duration".into());
        }
        let cuts: Option<Table> = row.raw_get("cuts").map_err(|e| e.to_string())?;
        let count = cuts
            .as_ref()
            .map(|cuts| super::arrays::length(cuts, MAX_NOTES))
            .transpose()?
            .unwrap_or(0);
        if count >= MAX_NOTES || changed.len() + count + 1 > MAX_NOTES {
            return Err("Result exceeds 16384 notes".into());
        }
        let source_start = note.start.0;
        let source_duration = note.duration.0;
        let source_curve = note.pitch_curve.clone();
        if let Some(cuts) = cuts {
            for index in 1..=count {
                let cut: i64 = cuts.raw_get(index).map_err(|e| e.to_string())?;
                if cut <= note.start.0 || cut >= end {
                    return Err("Cuts must be strictly increasing and inside the note".into());
                }
                let length = cut - note.start.0;
                let mut segment = note.clone();
                segment.duration = Tick(length);
                segment.pitch_curve =
                    source_curve.window(note.start.0 - source_start, length, source_duration);
                changed.push(segment);
                let id = NoteId(next_id);
                next_id = next_id.checked_add(1).ok_or("No note IDs remaining")?;
                descendants.push((id, original.id));
                note.id = id;
                note.start = Tick(cut);
            }
        }
        note.duration = Tick(end - note.start.0);
        note.pitch_curve = source_curve.window(
            note.start.0 - source_start,
            note.duration.0,
            source_duration,
        );
        changed.push(note);
    }
    let pattern = pattern
        .with_notes(changed, next_id)
        .map_err(|e| e.to_string())?;
    Ok(MidiEdit {
        pattern,
        descendants,
        unselected_descendants: HashSet::new(),
    })
}

/// Appends rows requested by packages. Lua provides musical values and a
/// selected source; the host preserves instrument/expression and assigns the ID.
pub(super) fn append_generated(
    rows: Table,
    original: &Pattern,
    selected: &[NoteId],
    edit: &mut MidiEdit,
) -> Result<(), String> {
    let count = super::arrays::length(&rows, MAX_NOTES)?;
    if edit.pattern.notes().len().saturating_add(count) > MAX_NOTES {
        return Err("Result exceeds 16384 notes".into());
    }
    if count == 0 {
        return Ok(());
    }

    let mut notes = edit.pattern.notes().to_vec();
    let mut next_id = edit.pattern.next_id();
    for index in 1..=count {
        let row: Table = rows.raw_get(index).map_err(|e| e.to_string())?;
        let source_id = NoteId(row.raw_get("source_id").map_err(|e| e.to_string())?);
        let _source = original
            .notes()
            .iter()
            .find(|note| note.id == source_id)
            .ok_or("source_id must refer to an existing note")?;
        if !selected.is_empty() && !selected.contains(&source_id) {
            return Err("Notes can only be generated from the selection".into());
        }

        let mut note: NoteEvent = edit
            .pattern
            .notes()
            .iter()
            .find(|note| note.id == source_id)
            .cloned()
            .ok_or("Source note not found in result")?;
        note.id = NoteId(next_id);
        next_id = next_id.checked_add(1).ok_or("No note IDs remaining")?;
        note.start = Tick(row.raw_get("start").map_err(|e| e.to_string())?);
        note.duration = Tick(row.raw_get("duration").map_err(|e| e.to_string())?);
        note.pitch = row.raw_get("pitch").map_err(|e| e.to_string())?;
        let end = note
            .start
            .0
            .checked_add(note.duration.0)
            .ok_or("Invalid note end")?;
        if note.start.0 < 0 || note.duration.0 <= 0 || end > original.length().0 || note.pitch > 127
        {
            return Err("Invalid position, duration, or pitch for generated note".into());
        }
        let select: Option<bool> = row.raw_get("selected").map_err(|e| e.to_string())?;
        if !select.unwrap_or(false) {
            edit.unselected_descendants.insert(note.id);
        }
        edit.descendants.push((note.id, source_id));
        notes.push(note);
    }
    edit.pattern = edit
        .pattern
        .with_notes(notes, next_id)
        .map_err(|e| e.to_string())?;
    Ok(())
}
