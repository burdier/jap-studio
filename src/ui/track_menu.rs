//! Track menu; uses the catalog and the same controllers as commands.
use super::DawApp;
use elevate::musical::track::TrackKind;
use gpui::{Context, KeyDownEvent, Pixels, Point, Size, Window, point, px};

pub(super) const ITEMS: &[(&str, &str)] = &[
    ("Track FX…", "action.fx.show"),
    ("Insert track", "action.track.insert"),
    ("Insert Hay Chop", "instrument.chop"),
    ("Insert sampler", "action.track.insert_sampler"),
    ("Insert Return bus (FX)", "action.track.insert_return"),
    ("Rename…", "action.track.rename"),
    ("Duplicate selection", "action.track.duplicate"),
    ("Group selection", "action.track.group"),
    ("Ungroup", "action.track.ungroup"),
    ("Mute", "action.track.mute"),
    ("Solo", "action.track.solo"),
    ("Delete selection and its clips", "action.track.delete"),
];

pub(super) const BLANK_ITEMS: &[(&str, &str)] = &[
    ("+ Add audio track", "action.track.insert_end"),
    ("+ Add Hay Chop track", "instrument.chop"),
    ("+ Add Hay Sampler track", "action.track.insert_sampler"),
    ("+ Add Return bus (FX)", "action.track.insert_return"),
    ("Open instruments / VST catalog [+]", "action.palette.open"),
];

pub(super) struct TrackMenu {
    pub position: Point<Pixels>,
    pub selected: usize,
    pub max_height: Pixels,
    pub blank_space: bool,
}

impl DawApp {
    pub(in crate::ui) fn insert_audio_track_at_end(&mut self) {
        if !self.tracks.is_empty() {
            let last = self.tracks.len() - 1;
            self.select_track(last, false, false);
        }
        self.edit_track_structure(elevate::musical::track::TrackEdit::Insert);
        self.reveal_track();
    }

    pub(in crate::ui) fn insert_return_track(&mut self) {
        self.edit_track_structure(elevate::musical::track::TrackEdit::InsertReturn);
        self.reveal_track();
    }

    pub(in crate::ui) fn track_menu_items(&self) -> Vec<(&'static str, &'static str)> {
        if self.track_menu.as_ref().is_some_and(|m| m.blank_space) {
            return BLANK_ITEMS.to_vec();
        }
        let mut items = ITEMS.to_vec();
        let is_group = self
            .tracks
            .get(self.cursor_row)
            .is_some_and(|t| t.kind == TrackKind::Group);
        let is_return = self
            .tracks
            .get(self.cursor_row)
            .is_some_and(|t| t.is_return());
        items.splice(
            7..7,
            [
                ("Height · compact", "action.track.height.compact"),
                ("Height · default", "action.track.height.default"),
                ("Height · tall", "action.track.height.tall"),
                ("Custom height…", "action.track.height"),
            ],
        );
        if !is_group && !is_return {
            let freeze_label = self
                .tracks
                .get(self.cursor_row)
                .is_some_and(|t| self.is_track_frozen(t.id))
                .then_some("❄ Unfreeze track")
                .unwrap_or("❄ Freeze track");
            items.insert(1, (freeze_label, "action.track.freeze"));
        }
        if is_group {
            items.insert(
                7,
                (
                    if self.track_collapsed(self.cursor_row) {
                        "Unfold group"
                    } else {
                        "Fold group"
                    },
                    "action.track.fold",
                ),
            );
        }
        items
    }

    pub(in crate::ui) fn open_track_menu(
        &mut self,
        track: usize,
        position: Point<Pixels>,
        viewport: Size<Pixels>,
    ) {
        if !self
            .tracks
            .get(track)
            .is_some_and(|t| self.selected_tracks.contains(&t.id))
        {
            self.select_track(track, false, false);
        }
        self.cursor_row = track;
        self.clip_menu = None;
        self.track_color_menu = None;
        let height = px((self.track_menu_items().len() as f32 * 27.0 + 100.0)
            .min(f32::from(viewport.height) - 16.0)
            .max(100.0));
        self.track_menu = Some(TrackMenu {
            max_height: height,
            position: point(
                position.x.min((viewport.width - px(278.0)).max(px(0.0))),
                position.y.min((viewport.height - height).max(px(0.0))),
            ),
            selected: 0,
            blank_space: false,
        });
    }

    pub(in crate::ui) fn open_blank_track_menu(
        &mut self,
        position: Point<Pixels>,
        viewport: Size<Pixels>,
    ) {
        self.clip_menu = None;
        self.track_color_menu = None;
        let height = px((BLANK_ITEMS.len() as f32 * 27.0 + 44.0)
            .min(f32::from(viewport.height) - 16.0)
            .max(96.0));
        self.track_menu = Some(TrackMenu {
            max_height: height,
            position: point(
                position.x.min((viewport.width - px(278.0)).max(px(0.0))),
                position.y.min((viewport.height - height).max(px(0.0))),
            ),
            selected: 0,
            blank_space: true,
        });
    }

    pub(in crate::ui) fn run_track_menu(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let items = self.track_menu_items();
        self.track_menu = None;
        if let Some((_, command)) = items.get(index) {
            if *command == "instrument.chop" {
                self.insert_chop();
                cx.notify();
                return;
            }
            if *command == "action.track.insert_end" {
                self.insert_audio_track_at_end();
                cx.notify();
                return;
            }
            if *command == "action.track.insert_return" {
                self.insert_return_track();
                cx.notify();
                return;
            }
            if *command == "action.track.freeze" {
                self.toggle_freeze_track(self.cursor_row);
                cx.notify();
                return;
            }
            if *command == "action.palette.open" {
                self.open_palette();
                cx.notify();
                return;
            }
        }
        if let Some(entry) = items
            .get(index)
            .and_then(|(_, id)| elevate::catalog::find(id))
        {
            self.activate_catalog_entry(entry, window, cx);
        }
    }

    pub(in crate::ui) fn handle_track_menu_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let count = self.track_menu_items().len();
        let Some(menu) = self.track_menu.as_mut() else {
            return;
        };
        match event.keystroke.key.as_str() {
            "escape" => self.track_menu = None,
            "up" => menu.selected = (menu.selected + count - 1) % count,
            "down" => menu.selected = (menu.selected + 1) % count,
            "enter" => {
                let selected = menu.selected;
                self.run_track_menu(selected, window, cx);
            }
            _ => {}
        }
    }
}
