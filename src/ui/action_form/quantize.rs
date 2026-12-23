//! Freeze the note scope while the menu is open. The Lua tool owns timing edits.
use super::{ActionForm, DawApp};
use elevate::{
    musical::model::NoteId,
    scripting::{
        MidiScriptTarget,
        actions::{MidiOptions, MidiTool},
    },
};
use gpui::{Context, Window};

pub(in crate::ui) struct QuantizeForm {
    target: MidiScriptTarget,
    pub selected: Vec<NoteId>,
    pub total: usize,
    pub whole: bool,
}

impl DawApp {
    pub(in crate::ui) fn open_clip_quantize(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.ensure_piano_roll();
        self.apply_roll_action(crate::ui::piano_roll::RollAction::Quantize, window, cx);
        if let Some(target) = self
            .action_form
            .as_mut()
            .and_then(|form| form.quantize.as_mut())
        {
            target.whole = true;
        }
    }

    pub(super) fn init_quantize_form(&mut self, form: &mut ActionForm) -> bool {
        let Some(clip) = self
            .timeline
            .midi_clip
            .as_ref()
            .filter(|c| !c.notes().is_empty())
        else {
            self.piano_roll.hint = self.tr("quantize.empty").into();
            self.status_message = self.piano_roll.hint.clone();
            return false;
        };
        if clip.props.locked {
            self.status_message = self.tr("clip.locked").into();
            self.piano_roll.hint = self.status_message.clone();
            return false;
        }
        let selected = if self.piano_roll.open
            && self
                .piano_roll
                .opened_clip
                .as_ref()
                .is_some_and(|c| c.id == clip.id)
        {
            self.piano_roll.selected_notes.clone()
        } else {
            Vec::new()
        };
        form.title = self.tr("quantize.title").into();
        form.spec.description = self.tr("quantize.description").into();
        form.spec.parameters[1].label = self.tr("quantize.strength").into();
        form.quantize = Some(QuantizeForm {
            target: MidiScriptTarget::capture(clip),
            total: clip.notes().len(),
            whole: selected.is_empty(),
            selected,
        });
        true
    }

    pub(super) fn submit_quantize_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = &self.action_form else {
            return;
        };
        let Some(scope) = &form.quantize else { return };
        let parsed = scope
            .target
            .validate(
                self.timeline.midi_clip.as_ref(),
                self.piano_roll.drag.is_some(),
            )
            .and_then(|()| form.command(cx))
            .and_then(|command| elevate::actions::tokenize(&command))
            .and_then(|args| MidiTool::Quantize.options(&args[1..], MidiOptions::default()));
        match parsed {
            Ok(options) => {
                let selected = if scope.whole {
                    Vec::new()
                } else {
                    scope.selected.clone()
                };
                self.close_action_form(window, cx);
                self.quantize_notes(options, selected, cx);
                self.sync_windows(cx);
            }
            Err(error) => {
                if let Some(form) = &mut self.action_form {
                    form.error = Some(error);
                }
            }
        }
        cx.notify();
    }
}
