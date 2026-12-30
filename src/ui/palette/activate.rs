//! Opening, key dispatch, and activation controller for the Add browser.
use super::{DawApp, PaletteCategory, PalettePanel, entry::PaletteEntry};
use elevate::{
    catalog::{self, CatalogAction, CatalogEntry, EntryKind},
    musical::track::{TrackEdit, TrackKind},
};
use gpui::{
    AppContext, Context, Focusable, KeyDownEvent, Window,
    component::input::{InputEvent, InputState},
};

impl DawApp {
    pub(in crate::ui) fn open_palette(&mut self) {
        self.open_palette_for_track(self.cursor_row);
    }

    pub(in crate::ui) fn open_palette_for_track(&mut self, track: usize) {
        if self.tracks.is_empty() {
            self.palette.open_for_track(0);
            self.palette.target_track = None;
            self.palette.set_category(PaletteCategory::Instrument);
            self.status_message = "Browser · insert a track or choose an instrument".into();
            return;
        }
        let track = track.min(self.tracks.len() - 1);
        self.cursor_row = track;
        self.palette.open_for_track(track);
        let id = self.tracks[track].id;
        self.palette.fx_target = Some(
            self.fx
                .current
                .filter(|target| target.track == id && self.fx.width > 0.0)
                .unwrap_or(crate::ui::fx::FxTarget {
                    track: id,
                    node: None,
                }),
        );
        let default_category = if self.tracks[track].instrument.is_some()
            || !matches!(self.tracks[track].kind, TrackKind::Audio | TrackKind::Synth)
        {
            PaletteCategory::Component
        } else {
            PaletteCategory::Devices
        };
        self.palette.set_category(default_category);
        self.status_message = format!("Browser · add to track {}", self.tracks[track].name);
    }

    pub(in crate::ui) fn sync_palette_search(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.palette.is_open() {
            if let Some(input) = self.palette.search_input.take() {
                self.palette.search_sub = None;
                // A click outside can already have focused a different editor.
                if input.read(cx).focus_handle(cx).is_focused(window) {
                    window.focus(&self.focus_handle, cx);
                }
            }
            return;
        }
        if self.palette.search_input.is_none() {
            let placeholder = self.tr("palette.search_placeholder").to_string();
            let initial = self.palette.query().to_string();
            let input = cx.new(|cx| {
                let state = InputState::new(window, cx).placeholder(placeholder);
                if initial.is_empty() {
                    state
                } else {
                    state.default_value(initial)
                }
            });
            let sub = cx.subscribe(&input, |this, input, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    let val = input.read(cx).value().to_string();
                    this.palette.set_query(&val);
                    cx.notify();
                }
            });
            input.update(cx, |s, cx| s.focus(window, cx));
            self.palette.focus_requested = false;
            self.palette.search_input = Some(input);
            self.palette.search_sub = Some(sub);
            return;
        }
        if let Some(input) = self.palette.search_input.clone() {
            let current_val = input.read(cx).value().to_string();
            let target_val = self.palette.query().to_string();
            if current_val != target_val {
                input.update(cx, |s, cx| s.set_value(target_val, window, cx));
            }
            if self.palette.focus_requested {
                self.palette.focus_requested = false;
                input.update(cx, |s, cx| s.focus(window, cx));
            }
        }
    }

    pub(in crate::ui) fn palette_search_has_focus(&self, window: &Window, cx: &gpui::App) -> bool {
        self.palette.is_open()
            && self
                .palette
                .search_input
                .as_ref()
                .is_some_and(|input| input.read(cx).focus_handle(cx).is_focused(window))
    }

    pub(in crate::ui) fn palette_capture_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.palette.is_open() {
            return false;
        }
        let mods = event.keystroke.modifiers;
        let ctrl = mods.control || mods.platform;
        let raw = event.keystroke.key.as_str();

        match raw {
            "escape" => {
                self.palette.dismiss_panel_or_close();
                if !self.palette.is_open() {
                    window.focus(&self.focus_handle, cx);
                    self.status_message = "Browser closed".into();
                }
                cx.stop_propagation();
                cx.notify();
                return true;
            }
            "i" | "I" if ctrl => {
                self.palette.toggle_panel(PalettePanel::Details);
                cx.stop_propagation();
                cx.notify();
                return true;
            }
            "up" => {
                self.palette.step_selection(-1);
                cx.stop_propagation();
                cx.notify();
                return true;
            }
            "down" => {
                self.palette.step_selection(1);
                cx.stop_propagation();
                cx.notify();
                return true;
            }
            "pageup" => {
                self.palette.step_selection(-8);
                cx.stop_propagation();
                cx.notify();
                return true;
            }
            "pagedown" => {
                self.palette.step_selection(8);
                cx.stop_propagation();
                cx.notify();
                return true;
            }
            "enter" => {
                if let Some(entry) = self.palette.selected_entry() {
                    self.activate_palette_entry(entry, window, cx);
                } else {
                    self.status_message = "Browser has no matching results".into();
                }
                cx.stop_propagation();
                cx.notify();
                return true;
            }
            "tab" | "backtab" => {
                if raw == "backtab" || mods.shift {
                    self.palette.cycle_category_backward();
                } else {
                    self.palette.cycle_category();
                }
                cx.stop_propagation();
                cx.notify();
                return true;
            }
            "a" | "A" if ctrl => {
                if let Some(input) = self.palette.search_input.clone() {
                    input.update(cx, |s, cx| {
                        s.focus(window, cx);
                        s.select_all(window, cx);
                    });
                }
                cx.stop_propagation();
                cx.notify();
                return true;
            }
            "d" | "D" if ctrl => {
                self.palette.toggle_favorite_selected();
                cx.stop_propagation();
                cx.notify();
                return true;
            }
            "u" | "U" if ctrl => {
                self.palette.clear_filters();
                if let Some(input) = self.palette.search_input.clone() {
                    input.update(cx, |s, cx| {
                        s.set_value("", window, cx);
                        s.focus(window, cx);
                    });
                }
                cx.stop_propagation();
                cx.notify();
                return true;
            }
            _ => {}
        }

        // If the search InputState already has focus, let GPUI dispatch typing/editing natively to it.
        if self.palette_search_has_focus(window, cx) {
            return false;
        }

        // Otherwise (e.g. user clicked a category or tag chip), apply this keystroke and refocus search.
        let key = event
            .keystroke
            .key_char
            .as_deref()
            .unwrap_or(&event.keystroke.key);
        let text = !ctrl && !mods.alt;
        self.handle_palette_key(key, text, ctrl, mods.shift, window, cx);
        let new_q = self.palette.query().to_string();
        if let Some(input) = self.palette.search_input.clone() {
            input.update(cx, |s, cx| {
                s.set_value(new_q, window, cx);
                s.focus(window, cx);
            });
        }
        cx.stop_propagation();
        cx.notify();
        true
    }

    pub(in crate::ui) fn handle_palette_key(
        &mut self,
        key: &str,
        text: bool,
        ctrl: bool,
        shift: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if key == "escape" {
            self.palette.dismiss_panel_or_close();
            if !self.palette.is_open() {
                self.status_message = "Browser closed".into();
            }
            return;
        }
        if let Some(entry) = self.palette.handle_key_input(key, text, ctrl, shift) {
            self.activate_palette_entry(entry, window, cx);
        } else if key == "enter" {
            self.status_message = "Browser has no matching results".into();
        }
    }

    pub(in crate::ui) fn activate_palette_entry(
        &mut self,
        entry: PaletteEntry,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !matches!(entry.action, CatalogAction::Unavailable(_)) {
            self.palette.record_recent(&entry.id);
        }
        if let Some(builtin) = entry.builtin {
            self.activate_catalog_entry(builtin, window, cx);
        } else if let Some(id) = entry.component_id {
            let target = self.palette.fx_target.or_else(|| self.selected_fx_target());
            self.palette.close();
            if let Some(target) = target {
                if let Err(error) = self.insert_lua_component(target, &id) {
                    self.status_message = error;
                }
            } else {
                self.status_message = "Select a track to insert the component".into();
            }
        } else if entry.is_tool {
            self.palette.close();
            if let CatalogAction::Invoke(command) = entry.action {
                self.execute_command_with_context(&command, window, cx);
            }
        } else if let Some(plugin) = entry.plugin.as_ref().filter(|p| !p.instrument) {
            let target = self.palette.fx_target.or_else(|| self.selected_fx_target());
            self.palette.close();
            if let Some(target) = target {
                self.load_vst_effect(plugin.clone(), target, cx);
            } else {
                self.status_message = "Select a track to insert the effect".into();
            }
        } else if let Some(bundle) = entry.bundle {
            let target = self
                .palette
                .target_track()
                .and_then(|index| self.tracks.get(index))
                .map(|track| track.id);
            self.palette.close();
            self.load_vst_class(bundle, target, entry.plugin.map(|p| p.class_id), cx);
        } else if let CatalogAction::Unavailable(reason) = entry.action {
            self.palette.close();
            self.status_message = format!("{} · {reason}", entry.name);
            cx.notify();
        }
    }

    pub(in crate::ui) fn activate_catalog_entry(
        &mut self,
        entry: &'static CatalogEntry,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut target_track = self.palette.target_track();
        let fx_target = self.palette.fx_target;
        if elevate::devices::find(entry.id).is_some() {
            if let Some(target) = fx_target.or_else(|| self.selected_fx_target()) {
                self.palette.close();
                if let Err(error) = self.insert_fx(target, entry.id) {
                    self.status_message = error;
                }
                cx.notify();
                return;
            }
            self.palette.close();
            self.status_message = "Add a track before inserting effects".into();
            return;
        }
        if entry.kind == EntryKind::Instrument && self.tracks.is_empty() {
            self.edit_track_structure(TrackEdit::Insert);
            target_track = Some(self.cursor_row);
        }
        self.palette.close();
        if let CatalogAction::Invoke(command) = entry.action
            && command.starts_with("fx.")
            && command != "fx.show"
            && let Some(target) = fx_target.or_else(|| self.selected_fx_target())
        {
            if let Err(error) = self.execute_fx_at(target, command) {
                self.status_message = error;
            }
            return;
        }
        if entry.kind == EntryKind::Instrument
            && let Some(track) = target_track
        {
            match entry.action {
                CatalogAction::Invoke(_) => self.assign_instrument_to_track(track, entry),
                CatalogAction::Unavailable(reason) => {
                    self.status_message = format!("{} · {reason}", entry.name);
                }
            }
            return;
        }
        self.dispatch_catalog_action(entry, window, cx);
    }

    fn dispatch_catalog_action(
        &mut self,
        entry: &'static CatalogEntry,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match entry.action {
            CatalogAction::Invoke(command) => {
                if let Some(spec) = entry.action.parameters() {
                    self.open_action_form(entry, spec, window, cx);
                } else if matches!(command, "clip.rename" | "clip.gain" | "clip.color") {
                    self.open_clip_catalog_page(
                        command,
                        window.mouse_position(),
                        window.viewport_size(),
                    );
                    cx.notify();
                } else {
                    self.execute_command_with_context(command, window, cx);
                }
                if entry.kind == EntryKind::Instrument {
                    self.status_message = format!("Instrument opened · {}", entry.name);
                }
            }
            CatalogAction::Unavailable(reason) => {
                self.status_message = format!("{} · {reason}", entry.name);
            }
        }
    }

    pub(in crate::ui) fn assign_instrument_to_track(
        &mut self,
        track: usize,
        entry: &'static CatalogEntry,
    ) {
        if track >= self.tracks.len() {
            self.status_message = "Invalid track".into();
            return;
        }
        if self.tracks[track].kind == TrackKind::Group {
            self.status_message = "Add instruments to the Thread's child tracks".into();
            return;
        }
        match entry.id {
            "instrument.chop" => self.add_chop(track),
            "instrument.sampler" => self.add_sampler(track),
            "instrument.synth" => self.add_synth(track),
            "instrument.guitar" => self.add_guitar(track),
            "instrument.choir" => self.add_choir(track),
            "instrument.lab440" => self.add_lab440(track),
            "instrument.coopiano" => self.add_coopiano(track),
            "instrument.piano" => self.add_piano(track),
            _ => {
                let _ = catalog::find(entry.id);
                self.status_message = format!("{} · unimplemented instrument", entry.name);
            }
        }
    }
}
