//! Reversible visual zoom/expansion. Does not change saved sizes, editors, or transport.
use super::{CenterView, DawApp};
use gpui::{Context, KeyDownEvent, Window};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(in crate::ui) enum BottomTab {
    Audio,
    PianoRoll,
    Instrument,
    #[default]
    Fx,
    Mixer,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Panel {
    Audio,
    #[default]
    Arrangement,
    PianoRoll,
    Instrument,
    Fx,
    Explorer,
    Center,
}

impl BottomTab {
    pub(super) fn panel(self) -> Panel {
        match self {
            Self::Audio => Panel::Audio,
            Self::PianoRoll => Panel::PianoRoll,
            Self::Instrument => Panel::Instrument,
            Self::Fx => Panel::Fx,
            Self::Mixer => Panel::Center,
        }
    }
}

impl Panel {
    pub(super) fn label(self, center: CenterView) -> &'static str {
        match self {
            Self::Arrangement => "Arrangement",
            Self::Audio => "Audio Editor",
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
    pub(in crate::ui) fn docked_tab(&self) -> Option<BottomTab> {
        use super::detached::DetachedModuleKind;
        let instrument_open = self.editor_instrument_track().is_some();
        let mixer_open = self.center_view == crate::ui::CenterView::Mixer
            && !self.is_module_detached(DetachedModuleKind::Mixer);
        let fx_open = self.fx.width > 0.0 && !self.is_module_detached(DetachedModuleKind::Fx);
        let piano_roll_open = self.piano_roll.open && self.timeline.midi_clip.is_some();
        let audio_open = self.edited_sample().is_some();
        Some(match self.workspace_focus.bottom_tab {
            BottomTab::Audio if audio_open => BottomTab::Audio,
            BottomTab::Mixer if mixer_open => BottomTab::Mixer,
            BottomTab::Instrument if instrument_open => BottomTab::Instrument,
            BottomTab::PianoRoll if piano_roll_open || self.piano_roll_window.is_some() => {
                BottomTab::PianoRoll
            }
            BottomTab::Fx if fx_open => BottomTab::Fx,
            _ => {
                if fx_open {
                    BottomTab::Fx
                } else if audio_open {
                    BottomTab::Audio
                } else if mixer_open {
                    BottomTab::Mixer
                } else if instrument_open {
                    BottomTab::Instrument
                } else if piano_roll_open || self.piano_roll_window.is_some() {
                    BottomTab::PianoRoll
                } else {
                    return None;
                }
            }
        })
    }

    pub(super) fn panel_showing(&self, panel: Panel) -> bool {
        use super::detached::DetachedModuleKind;
        if (panel == Panel::PianoRoll && self.piano_roll_window.is_some())
            || (panel == Panel::Instrument && self.instrument_detached())
            || (panel == Panel::Fx && self.is_module_detached(DetachedModuleKind::Fx))
        {
            return true;
        }
        if let Some(expanded) = self.workspace_focus.expanded {
            return expanded == panel;
        }
        self.docked_tab().map(BottomTab::panel) == Some(panel)
    }

    /// Selecting a clip reveals its editor but leaves Delete and Split in Arrangement.
    pub(super) fn reveal_piano_roll_tab(&mut self) {
        if self.piano_roll_window.is_none()
            && self.piano_roll.open
            && self.timeline.midi_clip.is_some()
        {
            self.workspace_focus.bottom_tab = BottomTab::PianoRoll;
        }
    }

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
                Panel::Fx => self.fx_panel_focus(cx),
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
            Some(Panel::Audio) => self.edited_sample().is_some(),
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
