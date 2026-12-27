//! UI script adapter: captures a snapshot, runs in the background, and applies by ID.
use super::DawApp;
use elevate::musical::model::{NoteId, Pattern};
use elevate::scripting::actions::{MidiOptions, MidiTool};
use elevate::scripting::{
    MidiScriptTarget,
    packages::{PackagePhase, ToolInvocation},
};
use gpui::{AppContext, Context};
use std::{io::Read, path::PathBuf};
mod commands;
mod harmony;
pub(in crate::ui) mod operators;
mod presets;
pub(in crate::ui) use presets::{MidiPreset, MidiScope};

enum ScriptSource {
    Builtin(MidiTool),
    File(PathBuf),
    Tool(ToolInvocation),
}

impl ScriptSource {
    // Third-party packages receive every note for context. A preset must
    // respect the scope promised in the Explorer even if its Lua forgets to
    // check note.selected. Reject the entire edit before it reaches the UI.
    fn run_preset(
        self,
        original: &Pattern,
        selected: &[NoteId],
        options: MidiOptions,
    ) -> Result<elevate::scripting::MidiEdit, String> {
        let edit = self.run(original, selected, options)?;
        Self::validate_preset_scope(original, selected, &edit.pattern)?;
        Ok(edit)
    }

    fn validate_preset_scope(
        original: &Pattern,
        selected: &[NoteId],
        edited: &Pattern,
    ) -> Result<(), String> {
        if selected.is_empty() {
            return Ok(());
        }
        if edited.controls() != original.controls() {
            return Err("A note preset cannot change clip controllers".into());
        }
        if selected.len() < original.notes().len() {
            let ids: std::collections::HashSet<_> = selected.iter().copied().collect();
            let result: std::collections::HashMap<_, _> =
                edited.notes().iter().map(|note| (note.id, note)).collect();
            if original
                .notes()
                .iter()
                .any(|note| !ids.contains(&note.id) && result.get(&note.id).copied() != Some(note))
            {
                return Err("MIDI preset attempted to edit notes outside the selection".into());
            }
        }
        Ok(())
    }

    fn run(
        self,
        original: &Pattern,
        selected: &[NoteId],
        options: MidiOptions,
    ) -> Result<elevate::scripting::MidiEdit, String> {
        let source = match self {
            ScriptSource::Tool(invocation) => {
                return invocation
                    .edit_midi(original, selected, options)
                    .map_err(|e| e.to_string());
            }
            ScriptSource::Builtin(tool) => {
                return elevate::scripting::edit_builtin(tool, original, selected, options);
            }
            ScriptSource::File(path) => {
                let file = std::fs::File::open(&path).map_err(|error| error.to_string())?;
                let mut text = String::new();
                file.take(256 * 1024 + 1)
                    .read_to_string(&mut text)
                    .map_err(|error| error.to_string())?;
                if text.len() > 256 * 1024 {
                    return Err("Lua script exceeds 256 KiB".into());
                }
                text
            }
        };
        elevate::scripting::edit_midi(&source, original, selected, options)
    }
}

impl DawApp {
    pub(super) fn start_tool_invocation(
        &mut self,
        invocation: ToolInvocation,
        cx: &mut Context<Self>,
    ) {
        self.start_midi_script(ScriptSource::Tool(invocation), self.midi_tool_options(), cx);
    }

    fn midi_tool_options(&self) -> MidiOptions {
        let scale = self.piano_roll.pitch_scale();
        MidiOptions {
            grid: self.piano_roll.resolution,
            scale_root: scale.root,
            scale_intervals: scale.intervals,
            ..Default::default()
        }
    }

    fn start_midi_script(
        &mut self,
        source: ScriptSource,
        options: MidiOptions,
        cx: &mut Context<Self>,
    ) {
        self.start_script_for_notes(
            source,
            options,
            self.piano_roll.selected_notes.clone(),
            None,
            cx,
        );
    }

    pub(in crate::ui) fn quantize_notes(
        &mut self,
        options: MidiOptions,
        selected: Vec<NoteId>,
        cx: &mut Context<Self>,
    ) {
        self.start_script_for_notes(
            ScriptSource::Builtin(MidiTool::Quantize),
            options,
            selected,
            None,
            cx,
        );
    }

    fn start_script_for_notes(
        &mut self,
        source: ScriptSource,
        options: MidiOptions,
        selected: Vec<NoteId>,
        preset_title: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let quantizing = matches!(&source, ScriptSource::Builtin(MidiTool::Quantize));
        let mut source = source;
        let package_alias = match &source {
            ScriptSource::Builtin(MidiTool::Accent) => {
                Some(("hay.midi.accent", vec!["12".to_owned()]))
            }
            ScriptSource::Builtin(MidiTool::Subdivide) => Some(("hay.midi.subdivide", vec![])),
            _ => None,
        };
        if let Some((id, arguments)) = package_alias
            && let Some(package) = self.lua_tools.registry.get(id)
        {
            match package.invoke(&arguments) {
                Ok(invocation) => source = ScriptSource::Tool(invocation),
                Err(error) => {
                    self.status_message = error.to_string();
                    return;
                }
            }
        }
        let require_selection = matches!(&source, ScriptSource::Builtin(MidiTool::Subdivide))
            || matches!(
                &source,
                ScriptSource::Tool(invocation)
                    if matches!(
                        invocation.package().descriptor().id.as_str(),
                        "hay.midi.subdivide"
                            | "hay.midi.note_midi_to_chord"
                            | "hay.midi.chord_utility"
                    )
            );
        let package = match &source {
            ScriptSource::Tool(invocation) => Some(invocation.package().clone()),
            _ => None,
        };
        let input_error = |reason: &str| {
            package.as_ref().map_or_else(
                || reason.to_string(),
                |p| {
                    p.error(PackagePhase::Arguments, "context", reason)
                        .to_string()
                },
            )
        };
        if self.script_task.is_some() {
            self.status_message = input_error("A Lua script is already running");
            return;
        }
        let Some(clip) = self.timeline.midi_clip.as_ref() else {
            self.status_message = input_error("Open a MIDI clip to run the script");
            return;
        };
        if clip.props.locked {
            self.status_message = input_error("MIDI clip is locked");
            return;
        }
        if self.piano_roll.drag.is_some() {
            self.status_message = input_error("Finish dragging before editing with Lua");
            return;
        }
        if preset_title.is_none()
            && require_selection
            && !clip.notes().iter().any(|note| selected.contains(&note.id))
        {
            self.piano_roll.hint = if matches!(
                &source,
                ScriptSource::Tool(invocation)
                    if matches!(
                        invocation.package().descriptor().id.as_str(),
                        "hay.midi.note_midi_to_chord" | "hay.midi.chord_utility"
                    )
            ) {
                "Select root notes to create chords".into()
            } else {
                "Select notes to subdivide".into()
            };
            self.status_message = self.piano_roll.hint.clone();
            return;
        }
        if let ScriptSource::Builtin(MidiTool::Subdivide) = source
            && elevate::scripting::inline_subdivision(&clip.pattern, &selected, options)
        {
            let result = elevate::scripting::edit_builtin(
                MidiTool::Subdivide,
                &clip.pattern,
                &selected,
                options,
            );
            self.apply_midi_script_result(result);
            cx.notify();
            return;
        }
        let target = MidiScriptTarget::capture(clip);
        let original = clip.pattern.clone();
        self.status_message = "Running Lua on MIDI clip…".into();
        let expected_selection = preset_title.as_ref().map(|_| selected.clone());
        let is_preset = preset_title.is_some();
        let work = cx.background_spawn(async move {
            if is_preset {
                source.run_preset(&original, &selected, options)
            } else {
                source.run(&original, &selected, options)
            }
        });
        self.script_task = Some(cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                this.script_task = None;
                if let Some(expected) = expected_selection
                    && (this.piano_roll.selected_notes != expected
                        || !matches!(
                            this.midi_preset_scope(),
                            MidiScope::Clip | MidiScope::Selection(_)
                        ))
                {
                    this.piano_roll.hint = this.tr("explorer.stale").into();
                    this.status_message = this.piano_roll.hint.clone();
                    cx.notify();
                    return;
                }
                let current = this.timeline.midi_clip.as_ref();
                if let Err(error) = target.validate(current, this.piano_roll.drag.is_some()) {
                    this.status_message = package.as_ref().map_or_else(
                        || format!("Lua: {error}"),
                        |p| p.error(PackagePhase::Stale, "clip", &error).to_string(),
                    );
                    cx.notify();
                    return;
                }
                let succeeded = result.is_ok();
                let quantized = quantizing && succeeded;
                let changed = (quantized || preset_title.is_some())
                    && result
                        .as_ref()
                        .is_ok_and(|edit| current.is_some_and(|clip| clip.pattern != edit.pattern));
                this.apply_midi_script_result(result);
                if changed {
                    if let Some(title) = &preset_title {
                        this.commit_history_now(format!("MIDI · {title}"));
                    } else {
                        this.commit_history_now("Quantize notes");
                    }
                }
                if let Some(title) = preset_title
                    && succeeded
                {
                    let status = if changed {
                        "explorer.applied"
                    } else {
                        "explorer.unchanged"
                    };
                    this.status_message = format!("{title} · {}", this.tr(status));
                    this.piano_roll.hint = this.status_message.clone();
                }
                if quantized {
                    this.piano_roll.hint = this
                        .tr(if changed {
                            "quantize.done"
                        } else {
                            "quantize.same"
                        })
                        .into();
                    this.status_message = this.piano_roll.hint.clone();
                }
                cx.notify();
            });
        }));
        cx.notify();
    }
    /// Shared commit path for immediate and worker execution, preserving IDs/mute/selection.
    fn apply_midi_script_result(&mut self, result: Result<elevate::scripting::MidiEdit, String>) {
        match result {
            Ok(edit) => {
                let count = edit.pattern.notes().len();
                let controls = edit.pattern.controls().points().len();
                if self
                    .timeline
                    .midi_clip
                    .as_ref()
                    .is_some_and(|clip| clip.pattern != edit.pattern)
                {
                    if let Some(clip) = self.timeline.midi_clip.as_mut() {
                        edit.apply(clip, &mut self.piano_roll.selected_notes);
                        if !clip
                            .pattern
                            .controls()
                            .points()
                            .iter()
                            .any(|p| Some(p.id) == self.piano_roll.selected_control)
                        {
                            self.piano_roll.selected_control = None;
                        }
                    }
                    self.publish_clip_edit();
                }
                self.piano_roll.hint =
                    format!("Lua · {count} notes and {controls} controls validated");
            }
            Err(error) => self.piano_roll.hint = format!("Lua: {error}"),
        }
        self.status_message = self.piano_roll.hint.clone();
    }
}
