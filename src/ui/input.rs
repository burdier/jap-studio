//! Keyboard shortcuts and text commands. Mouse and keyboard share edit actions.
use super::{
    CenterView, DawApp,
    cursor_fx::CursorFxMode,
    design::ThemePreset,
    shortcuts::{KeyInput, ShortcutAction, ShortcutPreset},
    toolbar::ToolbarAction,
    views::tracks::{TcpControlStyle, TcpLayoutPreset},
    workspace_focus::Panel,
};
use gpui::{Context, KeyDownEvent, KeyUpEvent, Window};

impl DawApp {
    pub(super) fn event_shortcut(&self, event: &KeyDownEvent) -> Option<ShortcutAction> {
        let key = event
            .keystroke
            .key_char
            .as_deref()
            .unwrap_or(&event.keystroke.key);
        let mods = event.keystroke.modifiers;
        let arrangement_focused = self.arrangement_visible()
            && !self.drums_panel_active()
            && matches!(
                self.workspace_focus.active,
                Panel::Arrangement | Panel::Center
            );
        let input = KeyInput {
            key: if mods.control || mods.platform || mods.alt {
                &event.keystroke.key
            } else {
                key
            },
            ctrl: mods.control || mods.platform,
            shift: mods.shift,
            alt: mods.alt,
        };
        self.settings
            .shortcut_preset
            .resolve(input, self.controller.enabled(), arrangement_focused)
    }

    pub(super) fn handle_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = event
            .keystroke
            .key_char
            .as_deref()
            .unwrap_or(&event.keystroke.key);
        self.last_key = if event.keystroke.modifiers.control {
            format!("C-{key}")
        } else {
            key.to_string()
        };
        if self.general_note.is_some() {
            return;
        }
        #[cfg(feature = "p2p")]
        if self.shared_invite_open() {
            return;
        }
        if self.action_form.is_some()
            || self.automation_picker.is_some()
            || self.wine_installer.is_some()
        {
            // Kit controls consume text editing/IME; no form key reaches the DAW.
            return;
        }
        if self.settings.welcome_open {
            if matches!(event.keystroke.key.as_str(), "enter" | "escape") {
                self.complete_welcome();
                cx.stop_propagation();
            }
            return;
        }
        if self.synth_ui.preset_menu_open {
            let key_name = event.keystroke.key.as_str();
            if key_name == "escape" {
                self.synth_ui.knob_mod_menu = None;
                self.synth_ui.armed_mod_source = None;
                if !self.synth_ui.preset_query.is_empty() {
                    self.synth_ui.preset_query.clear();
                    self.synth_ui.preset_scroll.scroll_to_item(0);
                } else {
                    self.synth_ui.preset_menu_open = false;
                    self.synth_ui.preset_search_focused = false;
                }
                cx.stop_propagation();
                cx.notify();
                return;
            }
            if key_name == "up" {
                self.step_synth_preset(-1);
                cx.stop_propagation();
                cx.notify();
                return;
            }
            if key_name == "down" {
                self.step_synth_preset(1);
                cx.stop_propagation();
                cx.notify();
                return;
            }
            if self.synth_ui.preset_search_focused {
                if key_name == "backspace" {
                    self.synth_ui.preset_query.pop();
                    self.synth_ui.preset_scroll.scroll_to_item(0);
                } else if key_name == "enter" {
                    self.synth_ui.preset_search_focused = false;
                } else if !event.keystroke.modifiers.control
                    && !event.keystroke.modifiers.alt
                    && !event.keystroke.modifiers.platform
                    && key.chars().count() == 1
                    && !key.chars().any(char::is_control)
                {
                    self.synth_ui.preset_query.push_str(key);
                    self.synth_ui.preset_scroll.scroll_to_item(0);
                }
                cx.stop_propagation();
                cx.notify();
                return;
            }
        }
        if !event.is_held
            && !self.command_open
            && !self.palette.is_open()
            && !self.settings.is_visible()
            && self.fx.menu.is_none()
            && self.track_menu.is_none()
            && self.clip_menu.is_none()
            && !self.toolbar_icons.picker_open
        {
            if self.workspace_focus.active == Panel::Instrument
                && self.panel_showing(Panel::Instrument)
                && self.is_guitar(self.active_synth_id)
                && self.synth_selected()
                && !self.controller.enabled()
                && event.keystroke.modifiers == Default::default()
                && let Ok(n @ 1..=6) = key.parse::<usize>()
            {
                self.guitar_pluck(n - 1, 0);
                cx.stop_propagation();
                cx.notify();
                return;
            }
            if let Some(action) = self.event_shortcut(event) {
                self.execute_shortcut_action(action, window, cx);
                cx.stop_propagation();
                return;
            }
        }
        if self.fx.menu.is_some() {
            self.handle_fx_menu_key(event);
            return;
        }
        if self.track_menu.is_some() {
            self.handle_track_menu_key(event, window, cx);
            return;
        }
        if self.palette.is_open() {
            let mods = event.keystroke.modifiers;
            let ctrl = mods.control || mods.platform;
            if ctrl && event.keystroke.key.eq_ignore_ascii_case("v") {
                if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                    self.palette
                        .append_query_text(&text.replace(['\n', '\r'], " "));
                    cx.stop_propagation();
                    cx.notify();
                }
                return;
            }
            let text = !ctrl && !mods.alt;
            let raw = event.keystroke.key.as_str();
            let key_arg = if ctrl
                || matches!(
                    raw,
                    "tab"
                        | "backtab"
                        | "backspace"
                        | "enter"
                        | "escape"
                        | "space"
                        | "up"
                        | "down"
                        | "pageup"
                        | "pagedown"
                        | "home"
                        | "end"
                ) {
                raw
            } else {
                key
            };
            self.handle_palette_key(key_arg, text, ctrl, mods.shift, window, cx);
            cx.stop_propagation();
            cx.notify();
            return;
        }
        if self.settings.is_visible() {
            if self.audio_select_popup_focused(window, cx) {
                return;
            }
            self.handle_settings_key(event, cx);
            return;
        }
        if self.toolbar_icons.picker_open {
            self.handle_icon_picker_key(event, cx);
            return;
        }
        if self.clip_menu.is_some() {
            self.handle_clip_menu_key(event, window, cx);
            return;
        }
        if self.command_open {
            // GPUI does not emit KeyDown per pasted character: read the clipboard explicitly.
            if (event.keystroke.modifiers.control || event.keystroke.modifiers.platform)
                && key.eq_ignore_ascii_case("v")
            {
                if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                    self.command_buffer
                        .push_str(&text.replace(['\n', '\r'], " "));
                    self.cmd_selected = None;
                }
                return;
            }
            self.handle_command_key(key, event.keystroke.modifiers.shift, window, cx);
            return;
        }
        if self.handle_performance_key(event) {
            return;
        }
        if self.handle_arrangement_edit_key(event, window, cx) {
            return;
        }
        if self.handle_track_delete_key(event) {
            return;
        }
        let modifiers = event.keystroke.modifiers;
        if !modifiers.control && !modifiers.alt && !modifiers.platform {
            if self.drums_panel_active() && self.handle_mpc_key_down(key, event.is_held) {
                return;
            }
            self.handle_workspace_key(key);
        }
    }
    pub(super) fn handle_key_up(&mut self, event: &KeyUpEvent) {
        let key = event
            .keystroke
            .key_char
            .as_deref()
            .unwrap_or(&event.keystroke.key);
        if self.handle_mpc_key_up(key) {
            return;
        }
        if let Some(message) = self.controller.key_up(key) {
            self.apply_midi([message]);
        }
    }
    pub(super) fn execute_shortcut_action(
        &mut self,
        action: ShortcutAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use elevate::musical::track::TrackEdit;
        match action {
            ShortcutAction::ProjectSave => {
                let _ = self.project_command("project.save", window, cx);
            }
            ShortcutAction::ProjectSaveAs => {
                let _ = self.project_command("project.save_as", window, cx);
            }
            ShortcutAction::ProjectOpen => {
                let _ = self.project_command("project.open", window, cx);
            }
            ShortcutAction::Undo => self.undo_project(),
            ShortcutAction::Redo => self.redo_project(),
            ShortcutAction::ToggleHistory => self.history.open = !self.history.open,
            ShortcutAction::OpenCommandPalette => self.open_command_bar(),
            ShortcutAction::OpenAddPalette => self.open_palette(),
            ShortcutAction::OpenSettings => self.open_settings(),
            ShortcutAction::ShowShortcuts => self.show_shortcuts(),
            ShortcutAction::ViewArrangement => self.set_center_view(CenterView::Arrangement),
            ShortcutAction::ViewDrums => self.set_center_view(CenterView::Session),
            ShortcutAction::ViewMixer => self.set_center_view(CenterView::Mixer),
            ShortcutAction::ToggleArrangementMixer => {
                let next = if self.center_view == CenterView::Mixer {
                    CenterView::Arrangement
                } else {
                    CenterView::Mixer
                };
                self.set_center_view(next);
            }
            ShortcutAction::TogglePianoRoll => {
                let action = if self.panel_showing(Panel::PianoRoll) {
                    ToolbarAction::RollClose
                } else {
                    ToolbarAction::OpenPianoRoll
                };
                self.execute_toolbar_action(action, window, cx);
                self.sync_windows(cx);
            }
            ShortcutAction::ToggleExplorer => self.toggle_explorer(),
            ShortcutAction::ToggleTrackFx => {
                if self.panel_showing(Panel::Fx) {
                    self.resize_fx(0.0);
                } else {
                    self.show_fx();
                }
            }
            ShortcutAction::ExportAudio => self.submit_command_line("export", window, cx),
            ShortcutAction::ExportMidi => self.export_arrangement_midi_dialog(cx),
            ShortcutAction::NewAudioTrack => self.edit_track_structure(TrackEdit::Insert),
            ShortcutAction::NewMidiTrack => {
                self.edit_track_structure(TrackEdit::Insert);
                if self.track_accepts_clips(self.cursor_row) {
                    self.add_synth(self.cursor_row);
                }
            }
            ShortcutAction::NewReturnBus => self.insert_return_track(),
            ShortcutAction::GroupTracks => self.edit_track_structure(TrackEdit::Group),
            ShortcutAction::ToggleTrackMute => self.toggle_track_mute(self.cursor_row),
            ShortcutAction::ToggleTrackSolo => self.toggle_track_solo(self.cursor_row),
            ShortcutAction::ToggleTrackFreeze => self.toggle_freeze_track(self.cursor_row),
            ShortcutAction::Duplicate => {
                let has_selected_clips = self.arrangement_visible()
                    && (!self.timeline.selected_midi.is_empty()
                        || !self.timeline.selected_audio.is_empty()
                        || self.timeline.active_audio().is_some_and(|c| {
                            Some(c.id) == self.timeline.focused_audio && self.cursor_row == c.track
                        }));
                if has_selected_clips {
                    self.duplicate_arrangement_selection();
                } else {
                    self.edit_track_structure(TrackEdit::Duplicate);
                }
            }
            ShortcutAction::SplitClipAtCursor => self.split_at_cursor(),
            ShortcutAction::Consolidate => self.consolidate_selection(cx),
            ShortcutAction::InsertTime => self.open_insert_time_form(window, cx),
            ShortcutAction::BounceMidi => self.bounce_midi_to_audio(),
            ShortcutAction::ToggleAutomation => self.toggle_automation_mode(),
            ShortcutAction::ToggleLoop => self.toggle_loop_from_selection(),
            ShortcutAction::ToggleMetronome => self.toggle_metronome(),
            ShortcutAction::ToggleMidiRecord => self.toggle_midi_record(),
            ShortcutAction::ToggleAudioRecord => self.toggle_audio_record(None),
            ShortcutAction::ToggleInputMonitor => self.toggle_input_monitor(),
            ShortcutAction::TapTempo => self.tap_tempo(),
        }
    }
    fn handle_workspace_key(&mut self, key: &str) {
        let drums_active = self.drums_panel_active();
        if drums_active && self.handle_drum_key(key) {
            return;
        }
        let arrangement = self.arrangement_visible() && !drums_active;
        match key {
            ":" => self.open_command_bar(),
            "[" => self.change_gain(-0.1),
            "]" => self.change_gain(0.1),
            "insert" => self.open_palette(),
            "escape" => {
                if self.synth_ui.knob_mod_menu.take().is_some()
                    || self.synth_ui.armed_mod_source.take().is_some()
                {
                    self.status_message = "Mod mapping cancelled".into();
                    return;
                }
                if self.cancel_lfo_map() {
                    return;
                }
                if self.timeline.region_tool {
                    self.timeline.region_tool = false;
                    self.status_message = "Normal Selection tool".into();
                    return;
                }
                if self.paint_sample.active {
                    self.exit_paint_sample();
                    return;
                }
                if self.timeline.time_selection.take().is_some() {
                    self.status_message = "Time selection cleared".into();
                    return;
                }
                self.all_notes_off();
                self.status_message = "Ready".into();
            }
            "f1" => self.set_center_view(CenterView::Arrangement),
            "f2" => self.set_center_view(CenterView::Session),
            "f3" => self.set_center_view(CenterView::Mixer),
            "left" if arrangement => {
                self.timeline.move_cursor(-1.0);
                self.sync_roll_cursor_from_timeline();
            }
            "right" if arrangement => {
                self.timeline.move_cursor(1.0);
                self.sync_roll_cursor_from_timeline();
            }
            "home" if arrangement => {
                if let Err(error) = self.seek_audio(0.) {
                    self.status_message = error;
                }
            }
            "+" | "=" if arrangement => self.timeline.zoom_at_cursor(2.0),
            "-" if arrangement => self.timeline.zoom_at_cursor(0.5),
            "up" if arrangement => self.move_visible_track(false),
            "down" if arrangement => self.move_visible_track(true),
            "up" if self.center_view == CenterView::Mixer => {
                self.select_track(self.cursor_row.saturating_sub(1), false, false);
            }
            "down" if self.center_view == CenterView::Mixer => {
                let last = self.tracks.len().saturating_sub(1);
                self.select_track((self.cursor_row + 1).min(last), false, false);
            }
            _ => {}
        }
    }
    fn handle_command_key(
        &mut self,
        key: &str,
        shift: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match key {
            "escape" => self.close_command_bar(),
            "up" => self.move_command_selection(true),
            "down" => self.move_command_selection(false),
            "tab" if shift => self.move_command_selection(true),
            "tab" => self.complete_command(),
            "enter" => {
                let cmd = self
                    .cmd_selected
                    .and_then(|index| {
                        self.cmd_completions()
                            .get(index)
                            .map(|(command, _)| (*command).to_string())
                    })
                    .unwrap_or_else(|| self.command_buffer.clone());
                if cmd.trim().is_empty() {
                    self.status_message = "Type a command or choose a suggestion".into();
                    return;
                }
                self.submit_command_line(&cmd, window, cx);
                self.close_command_bar();
            }
            "backspace" => {
                self.command_buffer.pop();
                self.cmd_selected = None;
            }
            "space" => {
                self.command_buffer.push(' ');
                self.cmd_selected = None;
            }
            _ if key.chars().count() == 1 => {
                self.command_buffer.push_str(key);
                self.cmd_selected = None;
            }
            _ => {}
        }
    }
    pub(in crate::ui) fn submit_command_line(
        &mut self,
        cmd: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let command = cmd.trim().to_ascii_lowercase();
        if matches!(command.as_str(), "clip.rename" | "clip.gain" | "clip.color") {
            self.open_clip_catalog_page(&command, window.mouse_position(), window.viewport_size());
            cx.notify();
            return;
        }
        let action_command = match command.as_str() {
            "tempo" => "tempo.set",
            "meter" => "meter.set",
            "insert.silence" | "insert_silence" | "insert.time" | "insert_time"
            | "time.silence" => "time.insert",
            other => other,
        };
        if let Some(entry) = elevate::catalog::entries().iter().find(|entry| {
                matches!(entry.action, elevate::catalog::CatalogAction::Invoke(value) if value == action_command)
            })
            && let Some(spec) = entry.action.parameters()
        {
            self.open_action_form(entry, spec, window, cx);
            return;
        }
        self.execute_command_with_context(cmd, window, cx);
    }
    pub(super) fn execute_command_with_context(
        &mut self,
        cmd: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.lilypond_command(cmd, cx)
            || self.hydrogen_command(cmd, cx)
            || self.project_command(cmd, window, cx)
        {
            return;
        }
        if matches!(
            cmd.trim().to_ascii_lowercase().as_str(),
            "note" | "note.edit"
        ) {
            self.open_general_note(window, cx);
            return;
        }
        if cmd.trim() == "view.maximize" {
            self.toggle_workspace_focus(window, cx);
            return;
        }
        if cmd.trim().eq_ignore_ascii_case("autosave") {
            self.force_autosave_now(cx);
            return;
        }
        if matches!(
            cmd.trim().to_ascii_lowercase().as_str(),
            "consolidate" | "consolidar"
        ) {
            self.consolidate_selection(cx);
            return;
        }
        if matches!(
            cmd.trim().to_ascii_lowercase().as_str(),
            "export.midi" | "midi.export"
        ) {
            self.export_arrangement_midi_dialog(cx);
            return;
        }
        if cmd.trim().eq_ignore_ascii_case("kit.save") {
            self.save_drum_kit_dialog(cx);
            return;
        }
        if cmd.trim().eq_ignore_ascii_case("kit.load") {
            self.load_drum_kit_dialog(cx);
            return;
        }
        if matches!(
            cmd.trim().to_ascii_lowercase().as_str(),
            "stems" | "audio.stems"
        ) {
            self.toggle_stems(cx);
            return;
        }
        if matches!(
            cmd.trim().to_ascii_lowercase().as_str(),
            "audio.to_midi" | "audio2midi"
        ) {
            self.convert_audio_clip_to_midi(cx);
            return;
        }
        if cmd.trim() == "fx.components.reload" {
            self.reload_lua_components(cx);
            return;
        }
        if matches!(cmd.trim().to_ascii_lowercase().as_str(), "reverse" | "rev") {
            if !self.reverse_focused_audio_clip(cx) {
                self.status_message = "Select an audio clip to reverse".into();
            }
            return;
        }
        if cmd.trim().eq_ignore_ascii_case("arp") {
            self.piano_roll.inspector_tab = 6;
            if !self.piano_roll.open {
                self.execute_toolbar_action(
                    crate::ui::toolbar::ToolbarAction::OpenPianoRoll,
                    window,
                    cx,
                );
            }
            self.status_message = "⚡ Hay Arp opened".into();
            return;
        }
        if cmd.split_whitespace().next().is_some_and(|word| {
            word.eq_ignore_ascii_case("wine.install") || word.eq_ignore_ascii_case("wine-install")
        }) {
            match elevate::actions::tokenize(cmd) {
                Ok(parts) if parts.len() == 1 => {
                    self.open_wine_installer(None, window, cx);
                }
                Ok(parts) if parts.len() == 2 && !parts[1].trim().is_empty() => {
                    self.open_wine_installer(Some(parts[1].clone().into()), window, cx);
                }
                _ => self.status_message = "Usage: wine-install ['/path/Setup.exe']".into(),
            }
            return;
        }
        if cmd
            .split_whitespace()
            .next()
            .is_some_and(|word| word.eq_ignore_ascii_case("audio.collect"))
        {
            match elevate::actions::tokenize(cmd) {
                Ok(parts) if parts.len() == 2 && !parts[1].trim().is_empty() => {
                    self.start_audio_collect(parts[1].clone().into(), cx);
                }
                _ => self.status_message = "Usage: audio.collect '/path/new-folder'".into(),
            }
            return;
        }
        if let Some(id) = cmd.trim().strip_prefix("fx.component ") {
            self.status_message = self
                .selected_fx_target()
                .ok_or_else(|| "Select a track".to_string())
                .and_then(|target| self.insert_lua_component(target, id.trim()))
                .map(|()| format!("Component {id} inserted"))
                .unwrap_or_else(|error| error);
            return;
        }
        if !self.execute_audio_command(cmd.trim(), cx)
            && !self.execute_vst_script_command(cmd.trim(), cx)
            && !self.execute_vst_command(cmd.trim(), cx)
            && !self.execute_roll_command(cmd.trim(), window, cx)
            && !self.execute_tool_command(cmd.trim(), window, cx)
            && !self.execute_track_script_command(cmd.trim(), cx)
            && !self.execute_script_command(cmd.trim(), cx)
        {
            self.execute_command(cmd);
        }
    }
    pub(super) fn execute_command(&mut self, cmd: &str) {
        // The export parser preserves uppercase letters and quoted spaces in names/paths.
        let cmd = cmd.trim();
        if cmd.eq_ignore_ascii_case("groove") {
            if self.timeline.midi_clip.is_none() {
                self.status_message = "Select a MIDI clip".into();
                return;
            }
            if !self.piano_roll.open {
                self.open_piano_roll();
            }
            self.set_center_view(super::CenterView::Arrangement);
            self.workspace_focus.bottom_tab = super::workspace_focus::BottomTab::PianoRoll;
            self.workspace_focus.active = super::workspace_focus::Panel::PianoRoll;
            self.sync_midi_focus();
            self.open_groove_pool();
            self.status_message = "Groove Pool".into();
            return;
        }
        if matches!(cmd, "vim.toggle" | "vim toggle") {
            self.status_message =
                "Vim mode disabled · use Ctrl+P or : for commands and F1–F3 for views".into();
            return;
        }
        if self.audio_transport_command(cmd) {
            return;
        }
        if self.execute_roll_grid_command(cmd) {
            return;
        }
        if self.execute_timing_command(cmd) {
            return;
        }
        if self.handle_fx_command(cmd) {
            return;
        }
        if cmd
            .split_whitespace()
            .next()
            .is_some_and(|word| word.eq_ignore_ascii_case("file.import"))
        {
            match elevate::actions::tokenize(cmd) {
                Ok(parts) if parts.len() == 2 && !parts[1].trim().is_empty() => {
                    self.request_file_import(super::explorer_host::ImportSource::Path(
                        parts[1].clone().into(),
                    ));
                }
                _ => self.status_message = "Usage: file.import '/path/file.wav'".into(),
            }
            return;
        }
        if cmd
            .split_whitespace()
            .next()
            .is_some_and(|word| word.eq_ignore_ascii_case("export"))
        {
            self.start_export(cmd);
            return;
        }
        if let Some(raw) = cmd.strip_prefix("track.rename ") {
            match elevate::actions::tokenize(raw) {
                Ok(parts) if parts.len() == 1 && !parts[0].trim().is_empty() => {
                    if let Some(track) = self.tracks.get_mut(self.cursor_row) {
                        track.name = parts[0].trim().to_string().into();
                        self.track_revision = self.track_revision.wrapping_add(1);
                    }
                }
                _ => self.status_message = "Usage: track.rename 'Track name'".into(),
            }
            return;
        }
        if cmd
            .split_whitespace()
            .next()
            .is_some_and(|word| word.eq_ignore_ascii_case("hilo.rule"))
        {
            match elevate::actions::tokenize(cmd) {
                Ok(parts) if parts.len() == 2 => self.set_hilo_rule(&parts[1]),
                _ => self.status_message = "Usage: hilo.rule '1,3,2' or hilo.rule auto".into(),
            }
            return;
        }
        match cmd.to_lowercase().as_str() {
            "explorer.toggle" | "explorer" => self.toggle_explorer(),
            "explorer.insert" => self.request_file_import(super::explorer_host::ImportSource::ExplorerSelection),
            "track.fold" => self.toggle_track_fold(self.cursor_row),
            "track.height.compact" => self.set_selected_track_height(Some(super::track_layout::COMPACT_TRACK_HEIGHT)),
            "track.height.default" => self.set_selected_track_height(None),
            "track.height.tall" => self.set_selected_track_height(Some(120.0)),
            other if other.starts_with("track.height ") => {
                match other[13..].trim().parse::<f32>() {
                    Ok(height) => self.set_selected_track_height(Some(height)),
                    Err(_) => self.status_message = "Usage: track.height 40 (32–240 px)".into(),
                }
            }
            "track.insert" => self.edit_track_structure(elevate::musical::track::TrackEdit::Insert),
            "track.insert_return" | "return" => self.insert_return_track(),
            "track.delete" => self.edit_track_structure(elevate::musical::track::TrackEdit::Delete),
            "track.duplicate" => self.edit_track_structure(elevate::musical::track::TrackEdit::Duplicate),
            "track.group" => self.edit_track_structure(elevate::musical::track::TrackEdit::Group),
            "tejer.selection" => self.tejer_selected_tracks(),
            "track.ungroup" => self.edit_track_structure(elevate::musical::track::TrackEdit::Ungroup),
            "hilo.layer" => self.set_hilo_mode(Some(elevate::musical::track::HiloMode::Layer)),
            "hilo.rr" | "hilo.round_robin" => self.set_hilo_mode(Some(elevate::musical::track::HiloMode::RoundRobin)),
            "hilo.off" => self.set_hilo_mode(None),
            "track.midi" => self.toggle_track_midi(self.cursor_row),
            "track.mute" => self.toggle_track_mute(self.cursor_row),
            "track.solo" => self.toggle_track_solo(self.cursor_row),
            "export.settings" => self.open_export_settings(),
            "export.cancel" => self.cancel_export(),
            "export.help" => self.status_message = "export -n Name.[wav,mp3,aiff,flac] -master|-individuals · -sr Hz -bits 16|24|32|32f -bitrate kbps|-vbr 0–9 -mono -lufs -14|off -tp -1|off -tracks 1,3 -start beats -length beats -tail seconds -master-fx on|off -out folder · docs/EXPORT.md".into(),
            "utility" | "utility.open" => self.open_utility(),
            "master.fx" | "mfx" => self.show_master_fx(),
            "utility.remove" => {
                self.apply_utility_action(elevate::devices::utility_slot::UtilityAction::Remove)
            }
            "utility.reset" => {
                self.apply_utility_action(elevate::devices::utility_slot::UtilityAction::Reset)
            }
            "utility.bypass" => self.toggle_bypass(),
            other if other.starts_with("utility.gain ") => {
                match other
                    .trim_start_matches("utility.gain ")
                    .trim()
                    .parse::<f32>()
                {
                    Ok(value) => self.apply_utility_action(
                        elevate::devices::utility_slot::UtilityAction::SetGain(value),
                    ),
                    Err(_) => self.status_message = "Usage: utility.gain 0.5 (0–2x)".into(),
                }
            }
            "chop" | "hay.chop" => self.insert_chop(),
            "sa" | "track.insert_sampler" => self.insert_sampler_track(),
            "sampler" => {
                if self.tracks.is_empty() { self.edit_track_structure(elevate::musical::track::TrackEdit::Insert); }
                if self.track_accepts_clips(self.cursor_row) { self.add_sampler(self.cursor_row); }
            }
            "sy" | "track.insert_synth" => self.insert_synth_track(),
            "guitar" | "guitarra" => {
                if self.tracks.is_empty() { self.edit_track_structure(elevate::musical::track::TrackEdit::Insert); }
                if self.track_accepts_clips(self.cursor_row) { self.add_guitar(self.cursor_row); }
            }
            "choir" | "coro" => {
                if self.tracks.is_empty() { self.edit_track_structure(elevate::musical::track::TrackEdit::Insert); }
                if self.track_accepts_clips(self.cursor_row) { self.add_choir(self.cursor_row); }
            }
            "lab440" => {
                if self.tracks.is_empty() { self.edit_track_structure(elevate::musical::track::TrackEdit::Insert); }
                if self.track_accepts_clips(self.cursor_row) { self.add_lab440(self.cursor_row); }
            }
            "synth" => {
                if self.tracks.is_empty() { self.edit_track_structure(elevate::musical::track::TrackEdit::Insert); }
                if self.track_accepts_clips(self.cursor_row) { self.add_synth(self.cursor_row); }
            }
            "add" | "browse" | "insert" => self.open_palette(),
            "play" => self.play_context(),
            "stop" => self.stop_transport(),
            "metro" | "metronome" | "click" => self.toggle_metronome(),
            "auto" | "automation" => self.toggle_automation_mode(),
            "auto.vol" | "auto.volume" => {
                self.set_automation_param(elevate::musical::track_automation::AutomationParam::Volume);
            }
            "auto.pan" => {
                self.set_automation_param(elevate::musical::track_automation::AutomationParam::Pan);
            }
            "auto.next" => self.cycle_automation_param(),
            "auto.vst" => self.automate_last_touched_vst(),
            "auto.clear" => self.clear_selected_track_automation(),
            "lfo.open" | "lfo" => self.open_lfo_panel(true),
            "lfo.list" => self.run_lfo_list(),
            "lfo.add" => self.run_lfo_add(""),
            cmd if cmd.starts_with("lfo.add ") => {
                self.run_lfo_add(cmd.trim_start_matches("lfo.add ").trim());
            }
            cmd if cmd.starts_with("lfo.rate ") => {
                self.run_lfo_rate(cmd.trim_start_matches("lfo.rate ").trim());
            }
            cmd if cmd.starts_with("lfo.shape ") => {
                self.run_lfo_shape(cmd.trim_start_matches("lfo.shape ").trim());
            }
            cmd if cmd.starts_with("lfo.depth ") => {
                self.run_lfo_depth(cmd.trim_start_matches("lfo.depth ").trim());
            }
            cmd if cmd.starts_with("lfo.polarity ") => {
                self.run_lfo_polarity(cmd.trim_start_matches("lfo.polarity ").trim());
            }
            "lfo.remove" | "lfo.clear" => self.run_lfo_remove(""),
            cmd if cmd.starts_with("lfo.remove ") => {
                self.run_lfo_remove(cmd.trim_start_matches("lfo.remove ").trim());
            }
            "env.open" | "env" | "env.follower" => self.open_env_follower_panel(true),
            "env.add" => self.run_env_add(""),
            cmd if cmd.starts_with("env.add ") => {
                self.run_env_add(cmd.trim_start_matches("env.add ").trim());
            }
            "keymap" | "shortcuts" => self.show_shortcuts(),
            cmd if cmd.starts_with("keymap ") => {
                let raw = cmd.trim_start_matches("keymap ").trim();
                if let Some(preset) = ShortcutPreset::parse(raw) {
                    self.set_shortcut_preset(preset);
                } else {
                    self.status_message = "Usage: :keymap <jap | ableton | fl>".into();
                }
            }
            "lang" | "language" => self.language_command(""),
            cmd if cmd.starts_with("lang ") || cmd.starts_with("language ") => {
                self.language_command(cmd.split_once(' ').map_or("", |(_, arg)| arg));
            }
            cmd if cmd.starts_with("drum.swing ") => {
                if let Ok(val) = cmd.trim_start_matches("drum.swing ").trim().parse::<i16>() {
                    let current = i16::from(self.pattern_editor.session.active_pattern().swing);
                    let target = val.clamp(0, i16::from(elevate::musical::drums::DrumPattern::MAX_SWING));
                    self.apply_pattern_action(super::pattern_editor::PatternAction::Swing(
                        target - current,
                    ));
                } else {
                    self.status_message = "Usage: :drum.swing <0..75>".into();
                }
            }
            "countin" | "count_in" => self.cycle_count_in(),
            other if other.starts_with("countin ") => {
                match other.trim_start_matches("countin ").trim().parse::<u32>() {
                    Ok(bars) => self.set_count_in_bars(bars),
                    Err(_) => self.status_message = "Usage: countin 0 | 1 | 2".into(),
                }
            }
            other if other.starts_with("metro.vol ") => {
                match other.trim_start_matches("metro.vol ").trim().parse::<f32>() {
                    Ok(pct) => self.set_metronome_gain(pct / 100.0),
                    Err(_) => self.status_message = "Usage: metro.vol 75 (0–150%)".into(),
                }
            }
            "record" | "rec" => self.toggle_midi_record(),
            "rec.audio" | "mic" => self.toggle_audio_record(None),
            "rec.stereo" => self.toggle_audio_record_stereo(),
            "mon" | "monitor" => self.toggle_input_monitor(),
            "mon.auto" => self.set_track_monitor_mode(
                None,
                crate::audio::input_monitor::MonitorMode::Auto,
            ),
            "mon.off" => self.set_track_monitor_mode(
                None,
                crate::audio::input_monitor::MonitorMode::Off,
            ),
            "capture" | "dump" => self.capture_midi_to_track(),
            "materialize" => self.materialize_midi_selection(),
            "bounce" => self.bounce_midi_to_audio(),
            "undo" => self.undo_project(),
            "redo" => self.redo_project(),
            "history" | "historial" => self.history.open = !self.history.open,
            "arrangement" | "arr" => self.set_center_view(CenterView::Arrangement),
            "view.a" => self.apply_workspace_slot(0),
            "view.b" => self.apply_workspace_slot(1),
            "view.c" => self.apply_workspace_slot(2),
            "view.save" | "view.save a" => self.save_workspace_slot(0),
            "view.save b" => self.save_workspace_slot(1),
            "view.save c" => self.save_workspace_slot(2),
            "view.flip" => self.flip_workspace_side(false),
            "view.flip.explorer" => self.flip_workspace_side(true),
            "choppin" | "coopiano" => {
                if let Some(entry) = elevate::catalog::find("instrument.coopiano"){
                    self.assign_instrument_to_track(self.cursor_row,entry);
                }
            }
            "piano" | "instrument" | "inst" => self.open_selected_instrument(),
            "session" | "pat" | "pattern" => self.set_center_view(CenterView::Session),
            "mixer" | "mix" => self.set_center_view(CenterView::Mixer),
            "paint.sample" | "paint_sample" | "paint sample" | "pain.sample" | "pain sample" => {
                self.toggle_paint_sample();
            }
            "midi" | "kbd" => self.toggle_controller(),
            "detach" | "float" => self.window_request = Some(true),
            "dock" | "attach" => self.window_request = Some(false),
            "reload" => {
                self.reload();
                self.status_message = "Design reloaded".into();
            }
            "learn" => {
                self.toggle_midi_learn();
            }
            "learn.vst" | "midi.learn.vst" => {
                self.arm_last_touched_vst_learn();
            }
            "learn.list" | "midi.map" => {
                self.open_midi_map_settings();
            }
            "freeze" => {
                self.toggle_freeze_track(self.cursor_row);
            }
            "unfreeze" => {
                if let Some(track) = self.tracks.get(self.cursor_row) {
                    let id = track.id;
                    self.unfreeze_track(id);
                }
            }
            other if other.starts_with("clip.") => self.execute_clip_catalog_action(other),
            "midi-scan" => {
                self.midi_hw.reconnect();
                let ports = self.midi_hw.port_names();
                self.status_message = if ports.is_empty() {
                    "No USB MIDI controllers detected".into()
                } else {
                    format!("MIDI hardware connected: {}", ports.join(", "))
                };
            }
            "theme" => {
                self.cycle_theme();
            }
            "icons" | "toolbar" => {
                self.toolbar_icons
                    .open_picker(super::icons::ToolbarScope::Transport);
            }
            other if other.starts_with("theme ") => {
                let arg = other.trim_start_matches("theme ").trim();
                self.set_theme(ThemePreset::from_token(arg));
            }
            other if other.starts_with("cursor ") => {
                let arg = other.trim_start_matches("cursor ").trim();
                self.set_cursor_fx(CursorFxMode::from_token(arg));
            }
            other if other.starts_with("tcp ") => {
                let arg = other.trim_start_matches("tcp ").trim();
                if matches!(arg, "knobs" | "perillas" | "bars" | "barras") {
                    self.set_tcp_control_style(TcpControlStyle::from_token(arg));
                } else if let Some(preset) = TcpLayoutPreset::from_token(arg) {
                    self.set_tcp_preset(preset);
                } else {
                    self.status_message = format!("? tcp {arg}");
                }
            }
            _ => self.status_message = format!("? {cmd}"),
        }
    }
}
