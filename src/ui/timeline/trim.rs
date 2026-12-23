//! Non-destructive clip trimming by dragging edges. The file and pattern are untouched:
//! only `trim_start`/`trim_len` change, so the clip can always be extended again.
use super::{DragKind, Timeline};
use crate::{
    audio::AudioClip,
    ui::time_grid::{TimeGrid, TimeSpan},
};
use elevate::musical::{clip::ClipId, sample_edit::ClipFade};
use gpui::{Pixels, Point};
use std::sync::Arc;

/// Sensitive hit zone along each edge, in pixels.
pub(super) const EDGE_PX: f64 = 7.0;
/// Minimum visible length of a clip (1/128 note = PPQ / 32 ticks).
const MIN_BEATS: f64 = 1.0 / 32.0;

// Keep seconds and optional lengths verbatim. Reconstructing them from beats
// would lose the distinction between a full source and an explicit trim.
#[derive(Clone, Copy)]
pub(super) struct AudioWindow {
    id: ClipId,
    start: f64,
    offset: f64,
    len: Option<f64>,
    fades: [ClipFade; 2],
}

impl AudioWindow {
    pub(super) fn capture(clip: &AudioClip) -> Self {
        Self {
            id: clip.id,
            start: clip.start_beat,
            offset: clip.trim_start,
            len: clip.trim_len,
            fades: clip.processing.edit.fades,
        }
    }

    pub(super) fn restore(self, timeline: &mut Timeline) {
        if let Some(c) = timeline.audio_clips_mut().find(|c| c.id == self.id) {
            c.start_beat = self.start;
            c.trim_start = self.offset;
            c.trim_len = self.len;
            c.processing.edit.fades = self.fades;
        }
    }
}

#[derive(Clone, Copy)]
struct TrimPeer {
    audio: Option<AudioWindow>,
    kind: DragKind,
    id: ClipId,
    start0: f64,
    trim0: f64,
    len0: f64,
    source: f64,
    looped: bool,
}

#[derive(Clone)]
pub(super) struct TrimDrag {
    anchor: TrimPeer,
    left: bool,
    grab_beat: f64,
    grab_x: Pixels,
    pub(super) moved: bool,
    peers: Arc<[TrimPeer]>,
}

impl TrimDrag {
    pub(super) fn kind(&self) -> DragKind {
        self.anchor.kind
    }

    pub(super) fn restore_audio(&self, timeline: &mut Timeline) {
        for peer in std::iter::once(&self.anchor).chain(self.peers.iter()) {
            if let Some(window) = peer.audio {
                window.restore(timeline);
            }
        }
    }
}

fn compute_edge_trim(
    grid: TimeGrid,
    step: f64,
    delta: f64,
    left: bool,
    peer: &TrimPeer,
) -> (f64, f64, f64) {
    let span = TimeSpan {
        start: peer.start0,
        end: peer.start0 + peer.len0,
    };
    if left {
        let lowest = (peer.start0 - peer.trim0).max(0.0);
        let resized = grid.resize_start(span, delta, lowest, MIN_BEATS, step);
        let shift = resized.start - peer.start0;
        (resized.start, peer.trim0 + shift, resized.length())
    } else {
        let longest = if peer.looped {
            2048.0_f64.max(peer.len0 + 256.0)
        } else {
            (peer.source - peer.trim0).max(MIN_BEATS)
        };
        let resized = grid.resize_end(span, delta, peer.start0 + longest, MIN_BEATS, step);
        (peer.start0, peer.trim0, resized.length())
    }
}

fn apply_audio_trim(
    clip: &mut AudioClip,
    original: &AudioWindow,
    start: f64,
    trim_beats: f64,
    len_beats: f64,
    beats_per_second: f64,
) -> usize {
    let new_trim_start = trim_beats / beats_per_second;
    let new_len_secs = len_beats / beats_per_second;
    clip.start_beat = start;
    clip.trim_start = new_trim_start;
    clip.trim_len = Some(new_len_secs);
    let origin_us = (new_trim_start * 1e6).round() as i64;
    let end_us = ((new_trim_start + new_len_secs) * 1e6).round() as i64;
    // A temporarily short preview may clamp either fade. Always start from
    // the original lengths so moving the edge back restores the curve.
    let [mut fade_in, mut fade_out] = original.fades;
    if fade_in.active() {
        let dur = fade_in.end_us - fade_in.start_us;
        fade_in.start_us = origin_us;
        fade_in.end_us = (origin_us + dur).min(end_us);
        if fade_in.end_us <= fade_in.start_us {
            fade_in = Default::default();
        }
    }
    if fade_out.active() {
        let dur = fade_out.end_us - fade_out.start_us;
        fade_out.end_us = end_us;
        fade_out.start_us = (end_us - dur).max(origin_us);
        if fade_in.active() && fade_out.start_us < fade_in.end_us {
            fade_out.start_us = fade_in.end_us;
        }
        if fade_out.end_us <= fade_out.start_us {
            fade_out = Default::default();
        }
    }
    clip.processing.edit.fades = [fade_in, fade_out];
    clip.track
}

impl Timeline {
    pub(in crate::ui) fn is_trimming(&self) -> bool {
        self.trim_drag.is_some()
    }

    fn pointer_beat(&self, position: Point<Pixels>) -> f64 {
        let bounds = self.lanes_bounds.get();
        self.viewport
            .beat_at(f64::from(f32::from(position.x - bounds.left())))
    }

    /// Starts trimming if the click lands near the active clip's edge. Returns `true` if started.
    pub(super) fn begin_trim(&mut self, position: Point<Pixels>, track_height: f32) -> bool {
        let beats_per_second = self.tempo.beats_per_second();
        let bpm = self.tempo.bpm();
        let beat = self.pointer_beat(position);
        let bounds = self.lanes_bounds.get();
        let y = f32::from(position.y - bounds.top());
        let Some(row) = self.row_at_y(y, track_height) else {
            return false;
        };
        let track = row.track;
        let candidate = if let Some(c) = &self.midi_clip
            && track == c.track
            && self.hits_layer(row, y, c.id)
            && beat >= c.start_beat
            && beat < c.end_beat()
        {
            (!c.props.locked).then_some(TrimPeer {
                audio: None,
                kind: DragKind::Midi,
                id: c.id,
                start0: c.start_beat,
                trim0: c.trim_start,
                len0: c.duration_beats(),
                source: c.pattern_beats(),
                looped: c.props.looped,
            })
        } else if let Some(c) = &self.clip
            && track == c.track
            && self.hits_layer(row, y, c.id)
            && beat >= c.start_beat
            && beat < c.end_beat(bpm)
        {
            (!c.props.locked).then_some(TrimPeer {
                audio: Some(AudioWindow::capture(c)),
                kind: DragKind::Audio,
                id: c.id,
                start0: c.start_beat,
                trim0: c.trim_start * beats_per_second,
                len0: c.length_beats(bpm),
                source: c.file.duration() * beats_per_second,
                looped: c.props.looped,
            })
        } else {
            None
        };
        let Some(anchor) = candidate else {
            return false;
        };
        let edge = self.viewport.grid().edge_beats(EDGE_PX, anchor.len0);
        let left = beat - anchor.start0 <= edge;
        let right = anchor.start0 + anchor.len0 - beat <= edge;
        if !left && !right {
            return false;
        }
        let in_group = self.selected_audio.len() + self.selected_midi.len() > 1
            && match anchor.kind {
                DragKind::Midi => self.selected_midi.contains(&anchor.id),
                DragKind::Audio => self.selected_audio.contains(&anchor.id),
            };
        let mut peers = Vec::new();
        let mut midi_gesture_ids = Vec::new();
        if anchor.kind == DragKind::Midi {
            midi_gesture_ids.push(anchor.id);
        }
        if in_group {
            for c in self.midi_clips().filter(|c| {
                c.id != anchor.id && !c.props.locked && self.selected_midi.contains(&c.id)
            }) {
                midi_gesture_ids.push(c.id);
                peers.push(TrimPeer {
                    audio: None,
                    kind: DragKind::Midi,
                    id: c.id,
                    start0: c.start_beat,
                    trim0: c.trim_start,
                    len0: c.duration_beats(),
                    source: c.pattern_beats(),
                    looped: c.props.looped,
                });
            }
            for c in self.audio_clips().filter(|c| {
                c.id != anchor.id && !c.props.locked && self.selected_audio.contains(&c.id)
            }) {
                peers.push(TrimPeer {
                    audio: Some(AudioWindow::capture(c)),
                    kind: DragKind::Audio,
                    id: c.id,
                    start0: c.start_beat,
                    trim0: c.trim_start * beats_per_second,
                    len0: c.length_beats(bpm),
                    source: c.file.duration() * beats_per_second,
                    looped: c.props.looped,
                });
            }
        }
        if !midi_gesture_ids.is_empty() {
            self.begin_midi_gesture(&midi_gesture_ids);
        }
        self.trim_drag = Some(TrimDrag {
            anchor,
            left,
            grab_beat: beat,
            grab_x: position.x,
            moved: false,
            peers: peers.into(),
        });
        true
    }

    /// Applies the trim based on pointer position. Returns the anchor clip's track index.
    pub(super) fn apply_trim(&mut self, position: Point<Pixels>) -> Option<usize> {
        let beats_per_second = self.tempo.beats_per_second();
        let drag = self.trim_drag.as_mut()?;
        if !drag.moved && (position.x - drag.grab_x).abs() < gpui::px(3.0) {
            return None;
        }
        drag.moved = true;
        let drag = drag.clone();
        let step = self.active_grid_step();
        let delta = self.pointer_beat(position) - drag.grab_beat;
        let grid = self.viewport.grid();
        let anchor = &drag.anchor;
        let (start, trim, len) = compute_edge_trim(grid, step, delta, drag.left, anchor);
        let edge_delta = if drag.left {
            start - anchor.start0
        } else {
            len - anchor.len0
        };
        let anchor_track = match anchor.kind {
            DragKind::Midi => {
                let clip = self.midi_clip.as_mut().filter(|c| c.id == anchor.id)?;
                clip.start_beat = start;
                clip.trim_start = trim;
                clip.trim_len = Some(len);
                clip.track
            }
            DragKind::Audio => {
                let clip = self.clip.as_mut().filter(|c| c.id == anchor.id)?;
                apply_audio_trim(
                    clip,
                    anchor.audio.as_ref()?,
                    start,
                    trim,
                    len,
                    beats_per_second,
                )
            }
        };
        for peer in drag.peers.iter() {
            let (p_start, p_trim, p_len) =
                compute_edge_trim(grid, 0.0, edge_delta, drag.left, peer);
            match peer.kind {
                DragKind::Midi => {
                    if let Some(clip) = self.midi_clips_mut().find(|c| c.id == peer.id) {
                        clip.start_beat = p_start;
                        clip.trim_start = p_trim;
                        clip.trim_len = Some(p_len);
                    }
                }
                DragKind::Audio => {
                    if let Some(clip) = self.audio_clips_mut().find(|c| c.id == peer.id) {
                        apply_audio_trim(
                            clip,
                            peer.audio.as_ref()?,
                            p_start,
                            p_trim,
                            p_len,
                            beats_per_second,
                        );
                    }
                }
            }
        }
        if !drag.peers.is_empty() || anchor.kind == DragKind::Audio {
            self.mark_history_dirty();
        }
        Some(anchor_track)
    }
}
