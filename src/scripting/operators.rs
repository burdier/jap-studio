//! Resolve only installed packages, then process a snapshot in chain order.
use super::{
    MidiEdit,
    actions::{MidiOptions, MidiTool},
    packages::PackageRegistry,
};
use crate::musical::{
    clip::MidiClip,
    model::{NoteId, Pattern},
    operators::Step,
};
use std::collections::{HashMap, HashSet};

pub fn validate_scope(
    original: &Pattern,
    selected: &[NoteId],
    edited: &Pattern,
) -> Result<(), String> {
    if edited.controls() != original.controls() {
        return Err("A note preset cannot change clip controllers".into());
    }
    if !selected.is_empty() && selected.len() < original.notes().len() {
        let ids: HashSet<_> = selected.iter().copied().collect();
        let result: HashMap<_, _> = edited.notes().iter().map(|n| (n.id, n)).collect();
        if original
            .notes()
            .iter()
            .any(|n| !ids.contains(&n.id) && result.get(&n.id).copied() != Some(n))
        {
            return Err("MIDI preset attempted to edit notes outside the selection".into());
        }
    }
    Ok(())
}

fn execute(
    step: &Step,
    registry: &PackageRegistry,
    input: &Pattern,
    selected: &[NoteId],
) -> Result<MidiEdit, String> {
    let options = MidiOptions {
        grid: step.grid,
        amount: step.amount,
        scale_root: step.root,
        scale_intervals: step.intervals,
        ..Default::default()
    };
    let edit = if let Some(id) = step.tool.strip_prefix(':') {
        let tool = MidiTool::from_command(id).ok_or("Unknown MIDI action")?;
        super::edit_builtin(tool, input, selected, options)?
    } else {
        let package = registry
            .get(&step.tool)
            .ok_or_else(|| format!("Missing Lua tool · {}", step.tool))?;
        let parameters = &package.descriptor().parameters;
        if parameters.len() != step.arguments.len() {
            return Err("Lua parameters changed".into());
        }
        let args = parameters
            .iter()
            .map(|parameter| {
                step.arguments
                    .iter()
                    .find(|(k, _)| *k == parameter.key)
                    .map(|(_, v)| v.clone())
                    .ok_or("Lua parameter changed")
            })
            .collect::<Result<Vec<_>, _>>()?;
        package
            .invoke(&args)
            .and_then(|tool| tool.edit_midi(input, selected, options))
            .map_err(|e| e.to_string())?
    };
    validate_scope(input, selected, &edit.pattern)?;
    Ok(edit)
}

fn run(clip: &MidiClip, registry: &PackageRegistry) -> Result<(Pattern, HashSet<NoteId>), String> {
    let mut pattern = clip.pattern.clone();
    let mut muted = clip.muted_notes.clone();
    let mut roots = HashMap::new();
    for step in clip.operators.steps().iter().filter(|s| s.enabled) {
        let mut selected = Vec::new();
        if !step.roots.is_empty() {
            let scope: HashSet<_> = step.roots.iter().copied().collect();
            selected.extend(
                pattern
                    .notes()
                    .iter()
                    .filter(|n| scope.contains(roots.get(&n.id).unwrap_or(&n.id)))
                    .map(|n| n.id),
            );
            // An empty selection means all notes in the Lua API. Never widen a deleted scope.
            if selected.is_empty() {
                continue;
            }
        }
        let edit = execute(step, registry, &pattern, &selected)
            .map_err(|e| format!("{} · {e}", step.title))?;
        for (child, parent) in edit.descendants {
            roots.insert(child, roots.get(&parent).copied().unwrap_or(parent));
            if muted.contains(&parent) {
                muted.insert(child);
            }
        }
        pattern = edit.pattern;
    }
    Ok((pattern, muted))
}

/// Prepare off the realtime and UI threads. A failed chain stays editable, dry and unprintable.
pub fn prepare(clip: &mut MidiClip, registry: &PackageRegistry) {
    if !clip.operators.pending(clip, registry.generation()) {
        return;
    }
    let result = run(clip, registry);
    clip.operators.prepare(
        registry.generation(),
        clip.pattern.clone(),
        clip.muted_notes.clone(),
        result,
    );
}
