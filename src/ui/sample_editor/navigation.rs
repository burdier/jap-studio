//! Dock lifecycle, frame coordinates, trimming and range navigation.
use super::{AudioClip, AudioPage, DawApp, DragKind, SampleTool};
use crate::ui::{
    CenterView,
    workspace_focus::{BottomTab, Panel},
};
use gpui::Pixels;

impl DawApp {
    pub(in crate::ui) fn close_audio_editor(&mut self) {
        let e = &mut self.timeline.sample_editor;
        e.silence();
        e.id = None;
        e.draft = None;
        e.chords = None;
        e.anchor = None;
        e.navigating = false;
        e.waveform = Default::default();
    }

    pub(in crate::ui) fn shown_sample(&self) -> Option<&AudioClip> {
        self.edited_sample()
            .filter(|_| self.panel_showing(Panel::Audio))
    }

    pub(in crate::ui) fn edited_sample(&self) -> Option<&AudioClip> {
        self.timeline.active_audio().filter(|c| {
            Some(c.id) == self.timeline.sample_editor.id
                && Some(c.id) == self.timeline.focused_audio
        })
    }
    pub(in crate::ui) fn show_selected_editor(&mut self, kind: DragKind) {
        self.fx.editor_track = None;
        self.fx.tejer = None;
        self.fx.cut_draft = None;
        match kind {
            DragKind::Midi => {
                self.timeline.sample_editor.silence();
                self.timeline.sample_editor.draft = None;
                self.ensure_piano_roll();
                self.reveal_piano_roll_tab();
            }
            DragKind::Audio => {
                let Some(id) = self.timeline.active_audio().map(|c| c.id) else {
                    return;
                };
                let e = &mut self.timeline.sample_editor;
                if e.id != Some(id) {
                    e.chords = None;
                    e.tool = SampleTool::Select;
                    e.tab = AudioPage::Edit;
                    e.hover_frame = None;
                    e.tuning = None;
                    e.selection = None;
                    e.zoom = None;
                    e.anchor = None;
                    e.silence();
                }
                e.id = Some(id);
                e.draft = None;
                if self.center_view != CenterView::Arrangement {
                    self.set_center_view(CenterView::Arrangement);
                }
                self.workspace_focus.bottom_tab = BottomTab::Audio;
                self.workspace_focus.active = Panel::Audio;
                if self.workspace_focus.expanded.is_some() {
                    self.workspace_focus.expanded = Some(Panel::Audio);
                }
            }
        }
    }
    pub(in crate::ui) fn sample_position(&self, x: Pixels) -> Option<usize> {
        let c = self.shown_sample()?;
        let e = &self.timeline.sample_editor;
        let (a, b) = e.span(c, e.zoom);
        let bounds = e.bounds.get();
        let frac =
            (f32::from(x - bounds.left()) / f32::from(bounds.size.width).max(1.)).clamp(0., 1.);
        Some(a + ((b - a) as f64 * f64::from(frac)).round() as usize)
    }

    /// Splits the audio clip in Arrangement at the exact frame clicked with Scissors.
    pub(in crate::ui) fn split_sample_at_frame(&mut self, frame: usize) {
        let Some(c) = self.shown_sample() else {
            return;
        };
        if c.props.locked {
            self.status_message = "Clip locked".into();
            return;
        }
        let rate = f64::from(c.file.sample_rate).max(1.0);
        let bps = self.timeline.tempo.beats_per_second();
        let sec_in_file = frame as f64 / rate;
        let offset_sec = sec_in_file - c.trim_start;
        if offset_sec <= 0.005 || offset_sec >= c.length_seconds() - 0.005 {
            self.status_message = "Place the scissors inside the waveform body".into();
            return;
        }
        let beat = c.start_beat + offset_sec * bps;
        self.timeline.sample_editor.selection = None;
        self.timeline.sample_editor.zoom = None;
        self.timeline.sample_editor.anchor = None;
        self.split_arrangement_clip(DragKind::Audio, beat);
    }

    /// Crops/trims the audio clip in Arrangement to the current selection `[a, b]`.
    pub(in crate::ui) fn crop_sample_to_selection(&mut self) {
        let Some((a, b)) = self.timeline.sample_editor.selection else {
            self.status_message = "Select a range on the waveform to crop".into();
            return;
        };
        let sample_id = self.timeline.sample_editor.id;
        let focused = self.timeline.focused_audio;
        let bps = self.timeline.tempo.beats_per_second();
        let Some(c) = self
            .timeline
            .active_audio_mut()
            .filter(|c| Some(c.id) == sample_id && Some(c.id) == focused)
        else {
            return;
        };
        if c.props.locked {
            self.status_message = "Clip locked".into();
            return;
        }
        let rate = f64::from(c.file.sample_rate).max(1.0);
        let new_start_sec = a as f64 / rate;
        let new_len_sec = (b.saturating_sub(a)) as f64 / rate;
        if new_len_sec < 0.01 {
            return;
        }
        let delta_sec = (new_start_sec - c.trim_start).max(0.0);
        c.start_beat += delta_sec * bps;
        c.trim_start = new_start_sec;
        c.trim_len = Some(new_len_sec);
        let e = &mut self.timeline.sample_editor;
        e.selection = None;
        e.zoom = None;
        e.anchor = None;
        e.silence();
        self.publish_clip_edit();
        self.status_message = format!("Clip cropped to {:.0} ms", new_len_sec * 1000.0);
    }

    /// Zoom in (`factor < 1.0`) or zoom out (`factor > 1.0`) centered on `anchor_frame`.
    pub(in crate::ui) fn zoom_sample_by(&mut self, factor: f64, anchor_frame: Option<usize>) {
        let Some(c) = self.shown_sample() else {
            return;
        };
        let (lo, hi) = self.timeline.sample_editor.visible(c);
        let full = hi.saturating_sub(lo);
        if full <= 64 {
            return;
        }
        let (va, vb) = self
            .timeline
            .sample_editor
            .span(c, self.timeline.sample_editor.zoom);
        let cur_len = vb.saturating_sub(va).max(1);
        let target_len = ((cur_len as f64 * factor).round() as usize).clamp(64, full);
        if target_len >= full {
            self.timeline.sample_editor.zoom = None;
            return;
        }
        let anchor = anchor_frame.unwrap_or((va + vb) / 2).clamp(va, vb);
        let ratio = (anchor.saturating_sub(va)) as f64 / cur_len as f64;
        let left_span = (target_len as f64 * ratio).round() as usize;
        let new_a = anchor
            .saturating_sub(left_span)
            .clamp(lo, hi.saturating_sub(target_len));
        let new_b = (new_a + target_len).min(hi);
        self.timeline.sample_editor.zoom = Some((new_a, new_b));
    }
}
