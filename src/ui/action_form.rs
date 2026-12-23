//! Declarative form: Kit control state and headless contract validation.
mod defaults;
mod export;
mod input;
mod quantize;
mod submit;

use super::{DawApp, components::parameter_field::ParameterField};
use elevate::{
    actions::{ActionSpec, OwnedActionSpec, ParameterValues},
    catalog::CatalogEntry,
    scripting::packages::PackageForm,
};
use gpui::{App, Context, FocusHandle, ScrollHandle, Subscription, Window, WindowId};
use std::collections::BTreeMap;

pub(in crate::ui) struct RackChange {
    pub id: elevate::musical::track::TrackId,
    pub preset: super::fx::library::Preset,
    pub revision: u64,
    pub track: String,
    pub count: usize,
}

pub(super) struct ActionForm {
    pub rack_change: Option<RackChange>,
    pub title: String,
    pub spec: OwnedActionSpec,
    pub fields: Vec<ParameterField>,
    pub error: Option<String>,
    pub scroll: ScrollHandle,
    pub focus: FocusHandle,
    pub window_id: WindowId,
    pub export: Option<export::ExportForm>,
    pub quantize: Option<quantize::QuantizeForm>,
    fx_target: Option<super::fx::FxTarget>,
    pub(in crate::ui) chain_tool: bool,
    tool: Option<PackageForm>,
    tool_target: Option<(
        elevate::scripting::MidiScriptTarget,
        Vec<elevate::musical::model::NoteId>,
    )>,
    return_focus: Option<FocusHandle>,
    _subscriptions: Vec<Subscription>,
}

impl ActionForm {
    fn new(
        title: String,
        spec: OwnedActionSpec,
        defaults: BTreeMap<&str, String>,
        window: &mut Window,
        cx: &mut Context<DawApp>,
    ) -> Self {
        let fields = spec
            .parameters
            .iter()
            .map(|parameter| {
                let initial = defaults
                    .get(parameter.key.as_str())
                    .cloned()
                    .unwrap_or_else(|| parameter.default.clone());
                ParameterField::new(parameter, initial, window, cx)
            })
            .collect::<Vec<_>>();
        let subscriptions = input::subscribe_fields(&fields, window, cx);
        Self {
            title,
            spec,
            fields,
            error: None,
            scroll: ScrollHandle::new(),
            focus: cx.focus_handle(),
            window_id: window.window_handle().window_id(),
            export: None,
            quantize: None,
            fx_target: None,
            rack_change: None,
            chain_tool: false,
            tool: None,
            tool_target: None,
            return_focus: window.focused(cx),
            _subscriptions: subscriptions,
        }
    }

    fn values(&self, cx: &App) -> Result<ParameterValues<String>, String> {
        self.spec
            .parameters
            .iter()
            .zip(&self.fields)
            .map(|(parameter, field)| {
                field
                    .value(parameter, cx)
                    .map(|value| (parameter.key.clone(), value))
            })
            .collect()
    }

    fn command(&self, cx: &App) -> Result<String, String> {
        let mut values = self.values(cx)?;
        if let Some(export) = &self.export {
            export.add_formats(&mut values)?;
        }
        self.spec.command_with(&values)
    }
}

impl DawApp {
    pub(in crate::ui) fn open_action_form(
        &mut self,
        entry: &'static CatalogEntry,
        spec: &'static ActionSpec,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let fx_target = if spec.command.starts_with("fx.") {
            self.fx
                .form_target
                .take()
                .or_else(|| self.selected_fx_target())
        } else {
            None
        };
        let mut defaults = self.action_defaults(spec.command, fx_target);
        let export = (spec.command == "export").then(|| self.init_export_form(&mut defaults));
        let mut title = entry.name.to_string();
        let mut form_spec = spec.to_owned();
        if spec.command == "fx.panel.label" {
            title = format!("Hay Comp · {}", self.tr("panel.label"));
            form_spec.description = self.tr("panel.label_tip").into();
            form_spec.parameters[0].label = self.tr("panel.label").into();
            form_spec.parameters[0].hint = self.tr("panel.label_hint").into();
        }
        let mut form = ActionForm::new(title, form_spec, defaults, window, cx);
        if spec.command == "midi.quantize" && !self.init_quantize_form(&mut form) {
            cx.notify();
            return;
        }
        if spec.command == "time.insert" {
            self.center_view = super::CenterView::Arrangement;
            let beat = self.timeline.edit_beat();
            let pos = self
                .timeline
                .meter
                .position_label(elevate::musical::time::Tick(
                    super::timeline::beats_to_ticks(beat),
                ));
            form.spec.description = format!(
                "Insert empty bars before cursor at {pos} ({} · {:.2} beats) — shifts clips, automation, markers, and loop.",
                self.timeline.meter.label(),
                beat
            );
        }
        form.fx_target = fx_target;
        form.export = export;
        self.show_action_form(form, window, cx);
    }

    pub(in crate::ui) fn confirm_rack_replacement(
        &mut self,
        id: elevate::musical::track::TrackId,
        preset: super::fx::library::Preset,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(track) = self.tracks.iter().find(|t| t.id == id) else {
            return;
        };
        let change = RackChange {
            id,
            preset,
            revision: self.track_revision,
            track: track.name.to_string(),
            count: track.chain.nodes().len(),
        };
        let spec = OwnedActionSpec {
            command: "fx.replace".into(),
            description: String::new(),
            parameters: vec![],
        };
        let mut form = ActionForm::new(
            self.tr("explorer.replace_fx").into(),
            spec,
            BTreeMap::new(),
            window,
            cx,
        );
        form.rack_change = Some(change);
        self.show_action_form(form, window, cx);
    }

    pub(in crate::ui) fn open_tool_action_form(
        &mut self,
        tool: PackageForm,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut form = ActionForm::new(
            tool.package().descriptor().name.clone(),
            tool.package().action_spec(),
            BTreeMap::new(),
            window,
            cx,
        );
        form.tool_target = self.timeline.midi_clip.as_ref().map(|clip| {
            (
                elevate::scripting::MidiScriptTarget::capture(clip),
                self.piano_roll.selected_notes.clone(),
            )
        });
        form.tool = Some(tool);
        self.show_action_form(form, window, cx);
    }

    fn show_action_form(&mut self, form: ActionForm, window: &mut Window, cx: &mut Context<Self>) {
        let released = self.controller.release_all();
        self.apply_midi(released);
        window.focus(&form.focus, cx);
        let first_input = match form.fields.get(if form.quantize.is_some() {
            form.field_index("strength")
        } else {
            0
        }) {
            Some(ParameterField::Input(input)) => Some(input.clone()),
            _ => None,
        };
        self.action_form = Some(form);
        if let Some(input) = first_input {
            input.update(cx, |input, cx| {
                input.focus(window, cx);
                input.select_all(window, cx);
            });
        } else {
            // Kit creates the checkbox/button focus handle on mount; focus after that first frame.
            let focus = self
                .action_form
                .as_ref()
                .expect("form created")
                .focus
                .clone();
            cx.on_next_frame(window, move |this, window, cx| {
                if this
                    .action_form
                    .as_ref()
                    .is_some_and(|form| form.focus == focus)
                    && focus.is_focused(window)
                {
                    window.focus_next(cx);
                }
            });
        }
        cx.notify();
    }

    pub(in crate::ui) fn close_action_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(form) = self.action_form.take() {
            window.focus(form.return_focus.as_ref().unwrap_or(&self.focus_handle), cx);
            cx.notify();
        }
    }
}
