//! Connects TreeView events with the catalog, commands, and tracks by stable identity.
use super::{FxEvent, FxTarget, FxTree};
use crate::ui::{CenterView, DawApp, components::tree::TreeStyle};
use elevate::musical::{fx::FxEdit, track::TrackId};
use gpui::{AppContext, Context, Entity, Subscription, Window};

pub(in crate::ui) struct FxDock {
    pub view: Entity<FxTree>,
    pub analyzers: super::analyzers::Analyzers,
    pub width: f32,
    last_width: f32,
    focus_request: bool,
    track_ids: Vec<TrackId>,
    pub current: Option<FxTarget>,
    pub master_focus: bool,
    pub editor_track: Option<TrackId>,
    pub rack_tree_mode: bool,
    pub rack_container: Option<(TrackId, elevate::musical::fx::FxId)>,
    pub tejer: Option<FxTarget>,
    pub tejer_width: Option<f32>,
    pub cut_draft: Option<(elevate::musical::fx::FxId, u16)>,
    pub menu: Option<super::menu::FxMenu>,
    pending: Option<(FxTarget, &'static str)>,
    pub form_target: Option<FxTarget>,
    pub select_request: Option<FxTarget>,
    instrument_select_request: Option<TrackId>,
    pub chain_ab: std::collections::HashMap<TrackId, elevate::musical::fx::FxChain>,
    pub active_ab: std::collections::HashMap<TrackId, bool>,
    pub sidechain_open: std::collections::HashSet<elevate::musical::fx::FxId>,
    _subscription: Subscription,
}
impl FxDock {
    pub fn new(style: TreeStyle, cx: &mut Context<DawApp>) -> Self {
        let view = cx.new(|cx| FxTree::new(style, cx));
        let subscription = cx.subscribe(&view, |this, _, event, cx| {
            match event {
                FxEvent::Focused => {
                    this.sync_midi_focus();
                }
                FxEvent::Close => this.close_fx_dock(),
                FxEvent::Selection(target) => {
                    this.fx.current = Some(*target);
                    this.workspace_focus.active = crate::ui::workspace_focus::Panel::Fx;
                }
                FxEvent::Instrument(track) => this.open_track_instrument(*track),
                FxEvent::Add(target) => this.open_fx_palette(*target),
                FxEvent::Action(target, command) => this.fx.pending = Some((*target, *command)),
                FxEvent::Edit(track, edit) => {
                    if let Err(error) = this.edit_fx(*track, edit.clone()) {
                        this.status_message = error;
                    }
                }
                FxEvent::Menu(target, position) => {
                    this.fx.menu = Some(super::menu::FxMenu {
                        target: *target,
                        position: *position,
                        selected: 0,
                    })
                }
            }
            cx.notify();
        });
        Self {
            view,
            analyzers: Default::default(),
            width: 0.0,
            last_width: 300.0,
            focus_request: false,
            track_ids: Vec::new(),
            current: None,
            master_focus: false,
            editor_track: None,
            rack_tree_mode: false,
            rack_container: None,
            tejer: None,
            tejer_width: None,
            cut_draft: None,
            menu: None,
            pending: None,
            form_target: None,
            select_request: None,
            instrument_select_request: None,
            chain_ab: Default::default(),
            active_ab: Default::default(),
            sidechain_open: Default::default(),
            _subscription: subscription,
        }
    }
}
impl DawApp {
    pub(in crate::ui) fn editor_instrument_track(
        &self,
    ) -> Option<(usize, &elevate::musical::track::Track)> {
        let id = self.fx.editor_track?;
        self.tracks
            .iter()
            .enumerate()
            .find(|(_, track)| track.id == id && track.instrument.is_some())
    }
    pub(in crate::ui) fn active_panel_instrument(
        &self,
    ) -> Option<elevate::musical::model::InstrumentId> {
        self.editor_instrument_track()
            .and_then(|(_, track)| track.instrument)
            .or_else(|| {
                self.tracks
                    .get(self.cursor_row)
                    .and_then(|track| track.instrument)
            })
    }
    pub(in crate::ui) fn open_selected_instrument(&mut self) {
        if let Some(track) = self
            .tracks
            .get(self.cursor_row)
            .filter(|track| track.instrument.is_some())
        {
            self.open_track_instrument(track.id);
        } else {
            self.show_fx();
            self.status_message = "Select a track with an instrument in Track FX".into();
        }
    }
    pub(in crate::ui) fn open_track_instrument(&mut self, track: TrackId) {
        self.open_track_instrument_with_selection(track, true);
    }
    /// Opens the instrument panel for `track` without overriding the currently selected track.
    pub(in crate::ui) fn open_track_instrument_panel(&mut self, track: TrackId) {
        self.open_track_instrument_with_selection(track, false);
    }
    fn open_track_instrument_with_selection(&mut self, track: TrackId, select_track: bool) {
        let Some(index) = self
            .tracks
            .iter()
            .position(|item| item.id == track && item.instrument.is_some())
        else {
            return;
        };
        self.fx.tejer = None;
        self.fx.cut_draft = None;
        if select_track {
            self.select_track(index, false, false);
        }
        if self.tracks[index]
            .instrument
            .is_some_and(|id| self.is_vst_id(id))
        {
            if let Some(id) = self.tracks[index].instrument {
                self.activate_vst(id);
            }
            self.fx.editor_track = None;
            self.fx.instrument_select_request = Some(track);
            self.vst.open_editor();
            return;
        }
        self.fx.editor_track = Some(track);
        self.workspace_focus.bottom_tab = crate::ui::workspace_focus::BottomTab::Instrument;
        self.workspace_focus.active = crate::ui::workspace_focus::Panel::Instrument;
        if self.center_view == CenterView::Mixer {
            self.set_center_view(CenterView::Arrangement);
        }
        if select_track {
            self.focus_midi_instrument();
        }
        self.fx.instrument_select_request = Some(track);
        self.fx.focus_request = false;
    }
    pub(in crate::ui) fn close_fx_dock(&mut self) {
        self.fx.width = 0.0;
        self.sync_bottom_tab_after_close();
    }
    pub(in crate::ui) fn sync_bottom_tab_after_close(&mut self) {
        use crate::ui::workspace_focus::BottomTab;
        let instrument_open = self.editor_instrument_track().is_some();
        let piano_roll_open = self.piano_roll.open && self.timeline.midi_clip.is_some();
        let fx_open = self.fx.width > 0.0
            && !self.is_module_detached(crate::ui::detached::DetachedModuleKind::Fx);
        let mixer_open = self.center_view == CenterView::Mixer
            && !self.is_module_detached(crate::ui::detached::DetachedModuleKind::Mixer);
        let current_valid = match self.workspace_focus.bottom_tab {
            BottomTab::Mixer => mixer_open,
            BottomTab::Instrument => instrument_open,
            BottomTab::PianoRoll => piano_roll_open,
            BottomTab::Fx => fx_open,
        };
        if current_valid {
            return;
        }
        if fx_open {
            self.workspace_focus.bottom_tab = BottomTab::Fx;
        } else if piano_roll_open {
            self.workspace_focus.bottom_tab = BottomTab::PianoRoll;
        } else if instrument_open {
            self.workspace_focus.bottom_tab = BottomTab::Instrument;
        } else if mixer_open {
            self.workspace_focus.bottom_tab = BottomTab::Mixer;
        }
    }
    pub(in crate::ui) fn resize_fx(&mut self, width: f32) {
        let width = width.clamp(0.0, 600.0);
        if width >= 40.0 {
            self.fx.last_width = width;
        }
        self.fx.width = if width < 40.0 { 0.0 } else { width };
        if self.fx.width == 0.0 {
            self.sync_bottom_tab_after_close();
        }
    }
    pub(in crate::ui) fn show_fx(&mut self) {
        if self.workspace_focus.expanded != Some(crate::ui::workspace_focus::Panel::Fx) {
            self.workspace_focus.expanded = None;
        }
        if self.center_view == CenterView::Mixer {
            self.set_center_view(CenterView::Arrangement);
        }
        self.workspace_focus.bottom_tab = crate::ui::workspace_focus::BottomTab::Fx;
        self.workspace_focus.active = crate::ui::workspace_focus::Panel::Fx;
        self.fx.focus_request = true;
        if self.fx.width == 0.0 {
            self.fx.width = self.fx.last_width;
        }
    }
    pub(in crate::ui) fn fx_chain(&self, id: TrackId) -> Option<&elevate::musical::fx::FxChain> {
        if id == elevate::musical::track::MASTER_TRACK_ID {
            Some(&self.master_chain)
        } else {
            self.tracks.iter().find(|t| t.id == id).map(|t| &t.chain)
        }
    }
    pub(in crate::ui) fn fx_chain_mut(
        &mut self,
        id: TrackId,
    ) -> Option<&mut elevate::musical::fx::FxChain> {
        if id == elevate::musical::track::MASTER_TRACK_ID {
            Some(&mut self.master_chain)
        } else {
            self.tracks
                .iter_mut()
                .find(|t| t.id == id)
                .map(|t| &mut t.chain)
        }
    }
    pub(in crate::ui) fn fx_owner_name(&self, id: TrackId) -> Option<&str> {
        if id == elevate::musical::track::MASTER_TRACK_ID {
            Some("Master")
        } else {
            self.tracks
                .iter()
                .find(|t| t.id == id)
                .map(|t| t.name.as_ref())
        }
    }
    pub(in crate::ui) fn active_fx_track_id(&self) -> Option<TrackId> {
        if self.fx.master_focus {
            Some(elevate::musical::track::MASTER_TRACK_ID)
        } else {
            self.tracks.get(self.cursor_row).map(|t| t.id)
        }
    }
    pub(in crate::ui) fn show_master_fx(&mut self) {
        self.fx.master_focus = true;
        self.fx.editor_track = None;
        self.fx.tejer = None;
        self.fx.cut_draft = None;
        self.fx.current = Some(
            self.fx
                .current
                .filter(|t| t.track == elevate::musical::track::MASTER_TRACK_ID)
                .unwrap_or(FxTarget {
                    track: elevate::musical::track::MASTER_TRACK_ID,
                    node: None,
                }),
        );
        self.show_fx();
        self.status_message = "Master FX · add EQ, Compressor, Limiter VST3 or Lua with [+]".into();
    }
    pub(in crate::ui) fn show_track_fx_for(&mut self, track_id: TrackId) {
        if track_id == elevate::musical::track::MASTER_TRACK_ID {
            self.show_master_fx();
            return;
        }
        let Some(index) = self.tracks.iter().position(|t| t.id == track_id) else {
            return;
        };
        self.fx.master_focus = false;
        self.fx.editor_track = None;
        self.fx.tejer = None;
        self.fx.cut_draft = None;
        self.select_track(index, false, false);
        self.show_fx();
    }
    pub(in crate::ui) fn toggle_fx_bypass(&mut self, target: FxTarget) {
        let Some(node_id) = target.node else {
            return;
        };
        if let Err(err) = self.edit_fx(target.track, FxEdit::Toggle(node_id)) {
            self.status_message = err;
        }
    }
    pub(in crate::ui) fn open_fx_from_mixer(
        &mut self,
        track_id: TrackId,
        node_id: elevate::musical::fx::FxId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let target = FxTarget {
            track: track_id,
            node: Some(node_id),
        };
        if track_id == elevate::musical::track::MASTER_TRACK_ID {
            self.fx.master_focus = true;
        } else {
            let Some(index) = self.tracks.iter().position(|t| t.id == track_id) else {
                return;
            };
            self.fx.master_focus = false;
            self.select_track(index, false, false);
        }
        self.fx.current = Some(target);
        self.fx.select_request = Some(target);
        if let Some(effect) = self.vst_effects.instances.get(&node_id) {
            effect.editor.open();
            return;
        }
        let Some(node) = self.fx_node(target) else {
            return;
        };
        if node.children().is_some()
            || self.lua_components.instances.contains_key(&node_id)
            || super::analyzers::is_analyzer(node)
        {
            self.show_fx();
            return;
        }
        self.open_fx_form(target, "fx.parameters", window, cx);
    }
    pub(in crate::ui) fn open_fx_palette(&mut self, target: FxTarget) {
        if target.track == elevate::musical::track::MASTER_TRACK_ID {
            self.palette.open_for_track(0);
            self.palette.fx_target = Some(target);
            self.palette
                .set_category(crate::ui::palette::PaletteCategory::Component);
            self.fx.master_focus = true;
            self.fx.current = Some(target);
            self.show_fx();
            self.status_message = "Search · add effect to Master Bus".into();
            return;
        }
        let Some(index) = self
            .tracks
            .iter()
            .position(|track| track.id == target.track)
        else {
            return;
        };
        self.open_palette_for_track(index);
        self.palette.fx_target = Some(target);
        self.palette
            .set_category(crate::ui::palette::PaletteCategory::Component);
        self.fx.current = Some(target);
        self.show_fx();
    }
    pub(in crate::ui) fn sync_fx(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((target, command)) = self.fx.pending.take() {
            self.open_fx_form(target, command, window, cx);
        }
        if self.fx.width == 0.0 && self.fx.view.read(cx).focus.is_focused(window) {
            window.focus(&self.focus_handle, cx);
        }
        if std::mem::take(&mut self.fx.focus_request) && self.action_form.is_none() {
            window.focus(&self.fx.view.read(cx).focus.clone(), cx);
        }
        let style = TreeStyle::from(&self.ds);
        let suspended = self.palette.is_open()
            || self.action_form.is_some()
            || self.fx.menu.is_some()
            || self.settings.is_visible()
            || self.toolbar_icons.picker_open
            || self.track_menu.is_some()
            || self.clip_menu.is_some();
        let tracks_changed = self.fx.track_ids.len() != self.tracks.len()
            || self
                .fx
                .track_ids
                .iter()
                .zip(&self.tracks)
                .any(|(id, track)| *id != track.id);
        if tracks_changed {
            self.fx.track_ids = self.tracks.iter().map(|track| track.id).collect();
        }
        let track = self.tracks.get(self.cursor_row);
        let select = self.fx.select_request.take();
        let instrument_select = self.fx.instrument_select_request.take();
        self.fx.view.update(cx, |tree, cx| {
            if tree.style != style || tree.suspended != suspended {
                tree.style = style;
                tree.suspended = suspended;
                cx.notify();
            }
            if tracks_changed {
                tree.views.retain(|id, _| {
                    *id == elevate::musical::track::MASTER_TRACK_ID
                        || self.fx.track_ids.contains(id)
                });
            }
            if self.fx.master_focus {
                tree.sync(
                    elevate::musical::track::MASTER_TRACK_ID,
                    "Master",
                    &self.master_chain,
                    None,
                    "",
                    cx,
                );
            } else if let Some(track) = track {
                let instrument_name = match track.instrument {
                    Some(id) if self.is_vst_id(id) => self.vst_name(id),
                    Some(id) if self.is_sampler_id(id) => "Hay Sampler",
                    Some(id) if self.is_synth_id(id) => "Hay Synth",
                    _ => "SoundFont Piano",
                };
                tree.sync(
                    track.id,
                    &track.name,
                    &track.chain,
                    track.instrument,
                    instrument_name,
                    cx,
                );
            } else if tree.track.take().is_some() {
                tree.rows.clear();
                cx.notify();
            }
            if let Some(id) = instrument_select {
                if let Some(view) = tree.views.get_mut(&id) {
                    view.selected = None;
                    view.instrument_selected = true;
                    view.root_closed = false;
                }
                if tree.track == Some(id) {
                    tree.rebuild();
                    cx.notify();
                }
            }
            if let Some(target) = select {
                if let Some(view) = tree.views.get_mut(&target.track) {
                    view.selected = target.node;
                    view.instrument_selected = false;
                }
                if tree.track == Some(target.track) {
                    // Always reveal the result of Add/duplicate/move, even inside a collapsed parent.
                    let mut reveal = false;
                    if let Some(view) = tree.views.get_mut(&target.track) {
                        reveal = view.root_closed;
                        let closed = view.collapsed.len();
                        view.root_closed = false;
                        view.collapsed.retain(|id| {
                            !tree.chain.find(*id).is_some_and(|node| {
                                target.node.is_some_and(|selected| {
                                    *id != selected && node.find(selected).is_some()
                                })
                            })
                        });
                        reveal |= closed != view.collapsed.len();
                    }
                    if reveal {
                        tree.rebuild();
                    }
                    if let Some(index) = tree.rows.iter().position(|row| row.id == target.node) {
                        tree.views
                            .get(&target.track)
                            .unwrap()
                            .scroll
                            .scroll_to_item(index, gpui::ScrollStrategy::Nearest);
                    }
                    cx.notify();
                }
            }
        });
        self.fx.current = self.fx.view.read(cx).target();
    }
    pub(in crate::ui) fn edit_fx(&mut self, track: TrackId, edit: FxEdit) -> Result<(), String> {
        let mut chain = self
            .fx_chain(track)
            .ok_or("Track no longer exists")?
            .clone();
        let preserve = matches!(
            edit,
            FxEdit::Toggle(_)
                | FxEdit::Parameter(..)
                | FxEdit::Rename(..)
                | FxEdit::Remove(_)
                | FxEdit::BranchLevel(..)
                | FxEdit::BranchSolo(..)
                | FxEdit::SetParallel(..)
                | FxEdit::Cabinet(..)
                | FxEdit::Sidechain(..)
        );
        let parameter_change = match &edit {
            FxEdit::Parameter(id, parameter, value) => Some((*id, *parameter, *value)),
            _ => None,
        };
        let duplicate_source = match &edit {
            FxEdit::Duplicate(id) => self
                .lua_components
                .instances
                .get(id)
                .map(|effect| (effect.descriptor().clone(), chain.find(*id).cloned())),
            _ => None,
        };
        let selected = chain.apply(edit)?;
        let mut component_instances = self.lua_components.instances.clone();
        if let (Some(id), Some((descriptor, Some(source)))) = (selected, duplicate_source) {
            let rate = self.settings.audio.saved.sample_rate.unwrap_or(48_000);
            let effect = crate::audio::effects::ComponentEffect::prepare(descriptor, rate)?;
            if let elevate::musical::fx::FxKind::Effect { parameters, .. } = source.kind {
                for (parameter, value) in parameters {
                    effect.set(parameter, value)?;
                }
            }
            component_instances.insert(id, effect);
        }
        if crate::audio::effects::needs_rack(&chain) {
            let rate = self
                .vst_effects
                .instances
                .iter()
                .find(|(id, _)| chain.find(**id).is_some())
                .map_or(0, |(_, e)| e.rate);
            self.fx.analyzers.prepare(&chain, &component_instances);
            crate::audio::effects::compile(
                &chain,
                &self.vst_effects.instances,
                &component_instances,
                &self.fx.analyzers.taps,
                rate,
            )?;
        } else {
            elevate::devices::fx_gain::compile(&chain)?;
        }
        if let Some((id, parameter, value)) = parameter_change {
            if let Some(effect) = component_instances.get(&id) {
                effect.set(parameter, value)?;
            }
        }
        self.lua_components.instances = component_instances;
        let is_crossover = matches!(
            selected.and_then(|id| chain.find(id)).map(|n| &n.kind),
            Some(elevate::musical::fx::FxKind::Crossover { .. })
        );
        *self.fx_chain_mut(track).ok_or("Track no longer exists")? = chain;
        self.track_revision = self.track_revision.wrapping_add(1);
        if !preserve {
            self.fx.select_request = Some(FxTarget {
                track,
                node: selected,
            });
        }
        if !preserve && !is_crossover {
            self.show_fx();
        }
        self.sync_vst_effects();
        self.publish_track_fx();
        let owner_name = self.fx_owner_name(track).unwrap_or("Master").to_owned();
        self.status_message = format!("FX · {owner_name}");
        Ok(())
    }
    pub(in crate::ui) fn fx_node(&self, target: FxTarget) -> Option<&elevate::musical::fx::FxNode> {
        self.fx_chain(target.track)?.find(target.node?)
    }
    pub(in crate::ui) fn selected_fx_target(&self) -> Option<FxTarget> {
        let track = self.active_fx_track_id()?;
        Some(
            self.fx
                .current
                .filter(|t| t.track == track)
                .unwrap_or(FxTarget { track, node: None }),
        )
    }
    pub(in crate::ui) fn insert_fx(&mut self, target: FxTarget, id: &str) -> Result<(), String> {
        if self.lua_components.registry.contains_key(id) {
            self.insert_lua_component(target, id)?;
            self.show_fx();
            return Ok(());
        }
        let (name, parameters) = if id == elevate::musical::fx::cabinet::ID {
            ("Hey Convolver", std::collections::BTreeMap::from([(0, 0.)]))
        } else {
            let d =
                elevate::devices::find(id).ok_or("This plugin does not have a processor yet")?;
            (
                d.name,
                d.parameters.iter().map(|p| (p.id.0, p.default)).collect(),
            )
        };
        let chain = self
            .fx_chain(target.track)
            .ok_or("Track no longer exists")?;
        if target.node.is_some_and(|id| chain.find(id).is_none()) {
            return Err("FX destination no longer exists".into());
        }
        let placement = chain.insertion_after(target.node);
        let node = elevate::musical::fx::FxNode::new(
            name,
            elevate::musical::fx::FxKind::Effect {
                plugin_id: elevate::musical::track::TrackDevice::Hay {
                    catalog_id: id.into(),
                },
                parameters,
            },
        );
        self.edit_fx(target.track, FxEdit::Insert(node, placement))?;
        self.show_fx();
        Ok(())
    }
    pub(in crate::ui) fn request_fx_action(&mut self, target: FxTarget, command: &'static str) {
        self.fx.pending = Some((target, command));
    }

    pub(in crate::ui) fn open_fx_menu(
        &mut self,
        target: FxTarget,
        position: gpui::Point<gpui::Pixels>,
    ) {
        self.fx.menu = Some(super::menu::FxMenu {
            target,
            position,
            selected: 0,
        });
    }
}
