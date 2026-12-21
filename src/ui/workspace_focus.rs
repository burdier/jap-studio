//! Reversible visual zoom/expansion. Does not change saved sizes, editors, or transport.
use super::{CenterView, DawApp};
use gpui::{Context, KeyDownEvent, Window};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(in crate::ui) enum BottomTab {
    PianoRoll,
    Instrument,
    #[default]
    Fx,
    Mixer,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Panel {
    #[default]
    Arrangement,
    PianoRoll,
    Instrument,
    Fx,
    Explorer,
    Center,
}

impl Panel {
    pub(super) fn label(self, center: CenterView) -> &'static str {
        match self {
            Self::Arrangement => "Arrangement",
            Self::PianoRoll => "Piano Roll",
            Self::Instrument => "Instrument",
            Self::Fx => "FX Rack",
            Self::Explorer => "Explorer",
            Self::Center => match center {
                CenterView::Arrangement => "Arrangement",
                CenterView::Session => "Drums",
                CenterView::Mixer => "Mixer",
            },
        }
    }
}
#[derive(Default)]
pub(super) struct WorkspaceFocus {
    pub expanded: Option<Panel>,
    pub active: Panel,
    pub bottom_tab: BottomTab,
}
impl DawApp {
    pub(super) fn arrangement_visible(&self) -> bool {
        match self.workspace_focus.expanded {
            Some(Panel::Arrangement | Panel::PianoRoll | Panel::Instrument) => true,
            Some(_) => false,
            None => matches!(
                self.center_view,
                CenterView::Arrangement | CenterView::Session
            ),
        }
    }

    fn detached_window(&self, window: &Window) -> bool {
        let id = window.window_handle().window_id();
        self.instrument_window.is_some_and(|w| w.window_id() == id)
            || self.piano_roll_window.is_some_and(|w| w.window_id() == id)
            || self.detached_windows.values().any(|w| w.window_id() == id)
    }
    pub(super) fn workspace_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.action_form.is_some()
            || self.wine_installer.is_some()
            || self.palette.is_open()
            || self.settings.is_visible()
            || self.toolbar_icons.picker_open
            || self.clip_menu.is_some()
            || self.track_menu.is_some()
            || self.track_color_menu.is_some()
            || self.fx.menu.is_some()
            || self.piano_roll.choices.is_some()
            || self.piano_roll.lane_menu.is_some()
            || self.command_open
        {
            return false;
        }
        let modifiers = event.keystroke.modifiers;
        if modifiers.control || modifiers.alt || modifiers.platform || modifiers.shift {
            return false;
        }
        let key = event.keystroke.key.as_str();
        if key == "escape" && self.fx.ports.as_mut().and_then(|e| e.drag.take()).is_some() {
            return true;
        }
        if key == "escape" && self.piano_roll.drag.is_some() {
            self.apply_roll_action(super::piano_roll::RollAction::ClearSelection, window, cx);
            return true;
        }
        if key == "f11" {
            if !event.is_held {
                self.toggle_workspace_focus(window, cx);
            }
            return true;
        }
        if key == "escape"
            && !self.detached_window(window)
            && self.workspace_focus.expanded.is_some()
        {
            self.workspace_focus.expanded = None;
            self.status_message = "Layout restored".into();
            return true;
        }
        false
    }
    pub(super) fn toggle_workspace_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.split_drag = None;
        if self.detached_window(window) {
            window.zoom_window();
            return;
        }
        if self.workspace_focus.expanded.take().is_some() {
            self.status_message = "Layout restored".into();
            cx.notify();
            return;
        }
        let panel = if self.fx.view.read(cx).focus.is_focused(window) {
            Panel::Fx
        } else if self.explorer.view.read(cx).focus.is_focused(window) {
            Panel::Explorer
        } else if self.piano_roll_focus.is_focused(window) {
            Panel::PianoRoll
        } else if self.center_view == CenterView::Mixer {
            Panel::Center
        } else {
            self.workspace_focus.active
        };
        self.workspace_focus.expanded = Some(panel);
        self.validate_workspace_focus();
        if self.workspace_focus.expanded.is_some() {
            let focus = match panel {
                Panel::PianoRoll => self.piano_roll_focus.clone(),
                Panel::Fx => self.fx.view.read(cx).focus.clone(),
                Panel::Explorer => self.explorer.view.read(cx).focus.clone(),
                _ => self.focus_handle.clone(),
            };
            window.focus(&focus, cx);
            self.status_message = format!(
                "Expanded panel: {} · F11 / Esc to restore",
                panel.label(self.center_view)
            );
        }
        cx.notify();
    }
    pub(super) fn validate_workspace_focus(&mut self) {
        let valid = match self.workspace_focus.expanded {
            Some(Panel::PianoRoll) => {
                self.piano_roll.open
                    && self.timeline.midi_clip.is_some()
                    && self.piano_roll_window.is_none()
            }
            Some(Panel::Instrument) => {
                self.instrument_window.is_none() && self.editor_instrument_track().is_some()
            }
            Some(Panel::Fx) => self.fx.width > 0.,
            Some(Panel::Explorer) => self.explorer.width > 0.,
            _ => true,
        };
        if !valid {
            self.workspace_focus.expanded = None;
            self.workspace_focus.active = Panel::Arrangement;
        }
    }
}
