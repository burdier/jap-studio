//! Opening, key dispatch, and activation controller for the Add browser.
use super::{DawApp, PaletteCategory, entry::PaletteEntry};
use elevate::{
    catalog::{self, CatalogAction, CatalogEntry, EntryKind},
    musical::track::{TrackEdit, TrackKind},
};
use gpui::{Context, Window};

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
            if !self.palette.query().is_empty() || !self.palette.active_tags().is_empty() {
                self.palette.clear_filters();
                self.status_message = "Browser · filters cleared".into();
            } else {
                self.palette.close();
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

    fn assign_instrument_to_track(&mut self, track: usize, entry: &'static CatalogEntry) {
        if track >= self.tracks.len() {
            self.status_message = "Invalid track".into();
            return;
        }
        if self.tracks[track].kind == TrackKind::Group {
            self.status_message = "Add instruments to the Thread's child tracks".into();
            return;
        }
        match entry.id {
            "instrument.sampler" => self.add_sampler(track),
            "instrument.synth" => self.add_synth(track),
            "instrument.piano" => self.add_piano(track),
            _ => {
                let _ = catalog::find(entry.id);
                self.status_message = format!("{} · unimplemented instrument", entry.name);
            }
        }
    }
}
