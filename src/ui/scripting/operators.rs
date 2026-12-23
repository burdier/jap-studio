//! Transactional, clip-local MIDI FX and the only two print destinations.
use super::{DawApp, MidiOptions, MidiScope, MidiTool, ScriptSource};
use elevate::{
    musical::{
        clip::ClipId,
        operators::{Operators, Step},
    },
    scripting::{operators::prepare, packages::ToolInvocation},
};
use gpui::{AppContext, Context, Task};
use std::time::{Duration, Instant};

#[derive(Default)]
pub(in crate::ui) struct MidiFxState {
    pub print: Option<ClipId>,
    pub dirty: bool,
    checked: Option<Instant>,
    worker: Option<Task<()>>,
}

#[derive(Clone, Copy, Debug)]
pub(in crate::ui) enum Edit {
    Toggle(usize),
    Move(usize, usize),
    Remove(usize),
    Bypass,
    ChoosePrint,
    Cancel,
    Copy,
    Replace,
}

impl DawApp {
    pub(in crate::ui) fn chain_invocation(&mut self, tool: ToolInvocation, cx: &mut Context<Self>) {
        let name = tool.package().descriptor().name.clone();
        self.ensure_piano_roll();
        self.append_operator(ScriptSource::Tool(tool), self.midi_tool_options(), name, cx);
    }
    pub(super) fn append_operator(
        &mut self,
        source: ScriptSource,
        options: MidiOptions,
        title: String,
        cx: &mut Context<Self>,
    ) {
        if !matches!(
            self.midi_preset_scope(),
            MidiScope::Clip | MidiScope::Selection(_)
        ) {
            self.status_message = self.tr("explorer.stale").into();
            return;
        }
        let (tool, arguments) = match source {
            ScriptSource::Tool(inv) => (
                inv.package().descriptor().id.clone(),
                inv.operator_arguments(),
            ),
            ScriptSource::Builtin(t) => {
                let cmd = match t {
                    MidiTool::ClampScale => ":midi.scale.clamp",
                    MidiTool::Humanize => ":midi.humanize",
                    MidiTool::Swing => ":midi.swing",
                    MidiTool::Gate => ":midi.gate",
                    _ => return,
                };
                (cmd.to_owned(), vec![])
            }
            ScriptSource::File(_) => return,
        };
        let clip = self.timeline.midi_clip.as_ref().unwrap();
        let mut steps = clip.operators.steps().to_vec();
        steps.push(Step {
            title: title.clone(),
            tool,
            arguments,
            enabled: true,
            roots: self.piano_roll.selected_notes.clone(),
            grid: options.grid,
            amount: options.amount,
            root: options.scale_root,
            intervals: options.scale_intervals,
        });
        self.set_operators(steps, false, format!("MIDI FX · {title}"), cx);
    }
    fn set_operators(
        &mut self,
        steps: Vec<Step>,
        bypass: bool,
        label: String,
        cx: &mut Context<Self>,
    ) {
        let rack = match Operators::new(steps, bypass) {
            Ok(rack) => rack,
            Err(e) => {
                self.status_message = e;
                cx.notify();
                return;
            }
        };
        self.commit_history_now("");
        let Some(clip) = self.timeline.midi_clip.as_mut() else {
            return;
        };
        let active = rack.active();
        clip.operators = rack;
        self.lua_tools.fx.print = None;
        self.timeline.mark_history_dirty();
        self.commit_history_now(label.clone());
        self.status_message = label;
        self.piano_roll.hint = self.tr("mfx.source").into();
        self.lua_tools.fx.dirty = true;
        if !active {
            self.publish_clip_edit();
        }
        self.sync_midi_fx(cx);
        self.sync_windows(cx);
        cx.notify();
    }

    pub(in crate::ui) fn edit_midi_fx(&mut self, id: ClipId, edit: Edit, cx: &mut Context<Self>) {
        let Some(clip) = self.timeline.midi_clip.as_ref().filter(|c| c.id == id) else {
            return;
        };
        if clip.props.locked || self.piano_roll.drag.is_some() || self.timeline.is_dragging_clip() {
            self.status_message = self.tr("explorer.stale").into();
            return;
        }
        let mut steps = clip.operators.steps().to_vec();
        let mut bypass = clip.operators.bypassed();
        match edit {
            Edit::Toggle(i) if i < steps.len() => steps[i].enabled = !steps[i].enabled,
            Edit::Remove(i) if i < steps.len() => {
                steps.remove(i);
            }
            Edit::Move(a, b) if a < steps.len() && b < steps.len() => steps.swap(a, b),
            Edit::Bypass => bypass = !bypass,
            Edit::Cancel => {
                self.lua_tools.fx.print = None;
                return;
            }
            Edit::ChoosePrint if clip.operators.result(clip).is_some() => {
                self.lua_tools.fx.print = Some(id);
                return;
            }
            Edit::Copy | Edit::Replace if self.lua_tools.fx.print == Some(id) => {
                if clip
                    .operators
                    .pending(clip, self.lua_tools.registry.generation())
                    || clip.operators.result(clip).is_none()
                {
                    return;
                }
                let copy = matches!(edit, Edit::Copy);
                let label = self.tr(if copy { "mfx.copy" } else { "mfx.replace" });
                self.commit_history_now("");
                if copy {
                    if let Err(e) = self.insert_printed_midi_copy(id, label) {
                        self.status_message = e;
                        return;
                    }
                    self.open_piano_roll();
                } else {
                    if let Err(e) = self.timeline.midi_clip.as_mut().unwrap().print_operators() {
                        self.status_message = e;
                        return;
                    }
                    self.timeline.mark_history_dirty();
                    self.publish_clip_edit();
                    self.commit_history_now(label);
                }
                self.lua_tools.fx.print = None;
                self.status_message = format!("{label} · {}", self.tr("explorer.applied"));
                self.piano_roll.hint = self.status_message.clone();
                self.sync_windows(cx);
                return;
            }
            _ => return,
        }
        self.set_operators(steps, bypass, "MIDI FX".into(), cx);
    }

    // Source edits mark the rack dirty. A low-frequency check also covers project
    // installation and history restoration, without comparing patterns each frame.
    pub(in crate::ui) fn sync_midi_fx(&mut self, cx: &mut Context<Self>) {
        let fx = &mut self.lua_tools.fx;
        if fx.print.is_some_and(|id| {
            self.timeline
                .midi_clip
                .as_ref()
                .is_none_or(|c| c.id != id || c.operators.steps().is_empty())
        }) {
            fx.print = None;
        }
        if fx.worker.is_some() || self.piano_roll.drag.is_some() {
            return;
        }
        if !fx.dirty
            && fx
                .checked
                .is_some_and(|t| t.elapsed() < Duration::from_millis(400))
        {
            return;
        }
        fx.checked = Some(Instant::now());
        fx.dirty = false;
        let generation = self.lua_tools.registry.generation();
        let Some(mut input) = self
            .timeline
            .midi_clips()
            .find(|c| c.operators.pending(c, generation))
            .cloned()
        else {
            return;
        };
        let registry = self.lua_tools.registry.clone();
        let work = cx.background_spawn(async move {
            prepare(&mut input, &registry);
            input
        });
        fx.worker = Some(cx.spawn(async move |this, cx| {
            let output = work.await;
            let _ = this.update(cx, |this, cx| {
                this.lua_tools.fx.worker = None;
                this.lua_tools.fx.dirty = true;
                let valid = this.lua_tools.registry.generation() == generation
                    && this
                        .timeline
                        .midi_clips_mut()
                        .find(|c| {
                            c.id == output.id
                                && c.pattern == output.pattern
                                && c.muted_notes == output.muted_notes
                                && c.operators == output.operators
                        })
                        .is_some_and(|c| {
                            c.operators = output.operators.clone();
                            true
                        });
                if valid {
                    if let Some(error) = output.operators.error(&output) {
                        this.status_message = format!("MIDI FX · {error}");
                    }
                    this.publish_clip_edit();
                }
                this.sync_windows(cx);
                cx.notify();
            });
        }));
    }
}
