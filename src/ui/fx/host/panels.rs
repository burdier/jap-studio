//! Instrument selection and bottom panel focus.
use super::{CenterView, DawApp, TrackId};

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
            BottomTab::Audio => self.edited_sample().is_some(),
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
        } else if self.edited_sample().is_some() {
            self.workspace_focus.bottom_tab = BottomTab::Audio;
        } else if piano_roll_open {
            self.workspace_focus.bottom_tab = BottomTab::PianoRoll;
        } else if instrument_open {
            self.workspace_focus.bottom_tab = BottomTab::Instrument;
        } else if mixer_open {
            self.workspace_focus.bottom_tab = BottomTab::Mixer;
        }
    }
}
