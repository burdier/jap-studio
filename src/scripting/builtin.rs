//! Built-in note tools: same Lua scripts, reduced input, and controls untouched.
use super::{
    MidiEdit,
    actions::{MidiOptions, MidiTool},
    edit_midi,
    output::MAX_NOTES,
};
use crate::musical::model::{NoteId, Pattern};
use std::collections::HashSet;

/// Built-in scripts only edit selected notes and do not inspect controls.
/// File-based scripts retain the full API via `edit_midi`.
pub fn edit_builtin(
    tool: MidiTool,
    pattern: &Pattern,
    selected: &[NoteId],
    options: MidiOptions,
) -> Result<MidiEdit, String> {
    if pattern.notes().len() > MAX_NOTES {
        return Err("Too many notes".into());
    }
    let ids: HashSet<_> = selected.iter().copied().collect();
    let affected = |id: &NoteId| ids.is_empty() || ids.contains(id);
    let notes = pattern
        .notes()
        .iter()
        .filter(|n| affected(&n.id))
        .cloned()
        .collect();
    // Preserve the full pattern's counter: splits never reuse omitted IDs.
    let input = Pattern::restore_with_next_id(pattern.length(), notes, pattern.next_id())
        .map_err(|e| e.to_string())?;
    // With no controls and no omitted notes, there is no context to rebuild.
    if input.notes().len() == pattern.notes().len() && pattern.controls().points().is_empty() {
        return edit_midi(tool.source(), pattern, &[], options);
    }
    let mut edit = edit_midi(tool.source(), &input, &[], options)?;
    edit.restore_context(pattern)?;
    Ok(edit)
}

/// Only the known subdivision script may run inline within the UI event.
/// Cost is bounded BEFORE Lua by input size, controls, and produced splits.
/// This fast path does not apply to user code or other tools.
pub fn inline_subdivision(pattern: &Pattern, selected: &[NoteId], options: MidiOptions) -> bool {
    if selected.is_empty()
        || selected.len() > 16
        || pattern.notes().len() > 4096
        || pattern.controls().points().len() > 8192
    {
        return false;
    }
    let step = options.grid.ticks().0;
    let mut segments = 0;
    for note in pattern
        .notes()
        .iter()
        .filter(|note| selected.contains(&note.id))
    {
        let end = note.start.0 + note.duration.0;
        // Number of interior boundaries. Do not iterate over all of them to decide.
        segments += (end - 1) / step - note.start.0 / step + 1;
        if segments > 128 {
            return false;
        }
    }
    segments > 0
}
