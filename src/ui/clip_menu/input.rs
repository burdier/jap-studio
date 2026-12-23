//! Mouse and keyboard dispatch the same actions; no events reach the piano while typing.
use super::{ClipAction as A, MenuPage};
use crate::ui::DawApp;
use gpui::{Context, KeyDownEvent, Window};

impl DawApp {
    pub(in crate::ui) fn handle_clip_menu_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = event.keystroke.key.as_str();
        // The picker is a row of swatches, not a vertical list of names.
        if matches!(key, "left" | "right") {
            let colors: Vec<_> = self
                .clip_menu_items()
                .iter()
                .enumerate()
                .filter_map(|(index, item)| matches!(item.action, A::Color(_)).then_some(index))
                .collect();
            if let Some(menu) = &mut self.clip_menu
                && let Some(current) = colors.iter().position(|index| *index == menu.selected)
            {
                let next = if key == "right" {
                    (current + 1) % colors.len()
                } else {
                    (current + colors.len() - 1) % colors.len()
                };
                menu.selected = colors[next];
                cx.notify();
                return;
            }
        }
        let Some(menu) = &mut self.clip_menu else {
            return;
        };
        if menu.page == MenuPage::Rename {
            match key {
                "escape" => {
                    menu.page = MenuPage::Main;
                    menu.selected = 0;
                }
                "enter" => self.run_clip_menu_action(A::Rename, window, cx),
                "a" if event.keystroke.modifiers.control || event.keystroke.modifiers.platform => {
                    menu.select_name = true
                }
                "backspace" | "delete" => {
                    if menu.select_name {
                        menu.rename.clear();
                    } else {
                        menu.rename.pop();
                    }
                    menu.select_name = false;
                }
                _ if !event.keystroke.modifiers.control
                    && !event.keystroke.modifiers.platform
                    && !event.keystroke.modifiers.alt =>
                {
                    if let Some(text) = &event.keystroke.key_char {
                        if menu.select_name {
                            menu.rename.clear();
                        }
                        menu.select_name = false;
                        for ch in text.chars().filter(|ch| !ch.is_control()) {
                            if menu.rename.chars().count() < 120 {
                                menu.rename.push(ch);
                            }
                        }
                    }
                }
                _ => {}
            }
        } else {
            match key {
                "escape" | "left" if menu.page != MenuPage::Main => {
                    menu.page = MenuPage::Main;
                    menu.selected = 0;
                }
                "escape" => self.clip_menu = None,
                "up" | "down" => {
                    let current = menu.selected;
                    let items = self.clip_menu_items();
                    let count = items.len();
                    for step in 1..=count {
                        let next = if key == "down" {
                            (current + step) % count
                        } else {
                            (current + count - step) % count
                        };
                        if items[next].enabled {
                            self.clip_menu.as_mut().unwrap().selected = next;
                            break;
                        }
                    }
                }
                "enter" | "right" => {
                    let index = menu.selected;
                    if let Some(item) = self
                        .clip_menu_items()
                        .get(index)
                        .filter(|item| item.enabled)
                        && (key == "enter" || matches!(item.action, A::Page(_)))
                    {
                        self.run_clip_menu_action(item.action, window, cx);
                    }
                }
                _ => {}
            }
        }
        cx.notify();
    }

    pub(in crate::ui) fn run_clip_menu_action(
        &mut self,
        action: A,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(menu) = &self.clip_menu else { return };
        if let A::Page(page) = action {
            let name = menu
                .clip_kind
                .map(|kind| self.active_clip_name(kind).to_string())
                .unwrap_or_default();
            let menu = self.clip_menu.as_mut().unwrap();
            menu.page = page;
            menu.selected = 0;
            if page == MenuPage::Rename {
                menu.rename = name;
                menu.select_name = true;
            }
            return;
        }
        if matches!(action, A::InsertMidi | A::InsertCapture) {
            if menu.clip_kind.is_some() {
                return;
            }
            match action {
                A::InsertMidi => {
                    self.insert_midi_clip_from_menu();
                    self.focus_piano_roll(window, cx);
                }
                A::InsertCapture => {
                    self.clip_menu = None;
                    self.capture_midi_to_track();
                }
                _ => unreachable!(),
            }
            return;
        }
        let Some(kind) = menu.clip_kind else { return };
        let beat = menu.beat;
        match action {
            A::ReverseChords => {
                self.show_selected_editor(kind);
                self.analyze_chords(cx);
            }
            A::ToggleCrossfade => self.toggle_active_clip_crossfade(),
            A::ClearFades => self.clear_active_clip_fades(),
            A::EditAudio => self.show_selected_editor(crate::ui::timeline::DragKind::Audio),
            A::EditMidi => {
                if kind == crate::ui::timeline::DragKind::Midi {
                    self.ensure_piano_roll();
                    self.focus_piano_roll(window, cx);
                }
            }
            A::QuantizeMidi => self.open_clip_quantize(window, cx),
            A::OpenInDrums => {
                if let Some(target) = self
                    .timeline
                    .midi_clip
                    .as_ref()
                    .filter(|c| self.clip_routes_to_drums(c))
                    .and_then(|c| c.drum_target)
                {
                    self.open_drum_piece_in_editor(target.pattern, target.piece);
                }
            }
            A::SendMidiToDrums => {
                self.send_selected_midi_clip_to_drums();
            }
            A::Bounce => {
                if kind == crate::ui::timeline::DragKind::Midi {
                    self.bounce_midi_to_audio();
                }
            }
            A::ExportMidi => {
                if kind == crate::ui::timeline::DragKind::Midi {
                    self.export_midi_clip_dialog(cx);
                }
            }
            A::AudioGroove(focus) => {
                if kind == crate::ui::timeline::DragKind::Audio {
                    self.extract_clip_groove(false, focus, cx);
                }
            }
            A::SeparateStems => self.toggle_stems(cx),
            A::AudioToMidi => {
                if kind == crate::ui::timeline::DragKind::Audio {
                    self.convert_audio_clip_to_midi(cx);
                }
            }
            A::SendToSampler => {
                self.drop_arrangement_clip_into_sampler(kind, cx);
            }
            A::Rename => {
                let name = menu.rename.clone();
                if name.trim().is_empty() {
                    return;
                }
                self.rename_active_clip(kind, &name);
            }
            A::Duplicate => self.duplicate_active_clip(kind),
            A::Consolidate => self.consolidate_selection(cx),
            A::Materialize => self.materialize_midi_selection(),
            A::Split => self.split_arrangement_clip(kind, beat),
            A::RestoreTrim => self.restore_arrangement_clip_trim(kind),
            A::Mute => self.toggle_clip_mute(kind),
            A::Loop => self.toggle_clip_loop(kind),
            A::Lock => self.toggle_clip_lock(kind),
            A::Color(color) => self.set_selected_clip_color(kind, color),
            A::Gain(delta) => {
                self.adjust_selected_clip_gain(kind, delta);
                return;
            }
            A::Move(delta) => self.move_active_clip_track(kind, delta),
            A::ExtractFromGroup => self.extract_active_clips_from_group(kind),
            A::SeparateToNewTrack => self.separate_active_clips_to_new_track(kind),
            A::RouteMidi(target) => self.route_active_midi_clip(target),
            A::Delete => self.delete_marked_clips(),
            A::Copy => self.copy_arrangement_selection(false),
            A::Cut => self.copy_arrangement_selection(true),
            A::Page(_) | A::InsertMidi | A::InsertCapture => unreachable!(),
        }
        self.clip_menu = None;
    }
}
