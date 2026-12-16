//! Non-destructive clip trimming by dragging edges. The file and pattern are untouched:
//! only `trim_start`/`trim_len` change, so the clip can always be extended again.
use super::{DragKind, Timeline};
use crate::{
    audio::AudioClip,
    ui::time_grid::{TimeGrid, TimeSpan},
};
use elevate::musical::clip::ClipId;
use gpui::{Pixels, Point};

/// Sensitive hit zone along each edge, in pixels.
pub(super) const EDGE_PX: f64 = 7.0;
/// Minimum visible length of a clip (1/128 note = 15 ticks at 480 PPQ).
const MIN_BEATS: f64 = 1.0 / 32.0;

#[derive(Clone, Copy)]
pub(super) struct TrimPeer {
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
    pub(super) kind: DragKind,
    anchor_id: ClipId,
    left: bool,
    /// Timeline position of the left edge at drag start.
    start0: f64,
    /// Initial start trim and visible length, in beats.
    trim0: f64,
    len0: f64,
    /// Total length of the source (file or pattern) in beats.
    source: f64,
    /// If internally looped, the right edge can be stretched past 1 cycle.
    looped: bool,
    grab_beat: f64,
    peers: Vec<TrimPeer>,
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
    let [mut fade_in, mut fade_out] = clip.processing.edit.fades;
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
            kind: anchor.kind,
            anchor_id: anchor.id,
            left,
            start0: anchor.start0,
            trim0: anchor.trim0,
            len0: anchor.len0,
            source: anchor.source,
            looped: anchor.looped,
            grab_beat: beat,
            peers,
        });
        true
    }

    /// Applies the trim based on pointer position. Returns the anchor clip's track index.
    pub(super) fn apply_trim(&mut self, position: Point<Pixels>) -> Option<usize> {
        let beats_per_second = self.tempo.beats_per_second();
        let drag = self.trim_drag.as_ref()?.clone();
        let step = self.active_grid_step();
        let delta = self.pointer_beat(position) - drag.grab_beat;
        let grid = self.viewport.grid();
        let anchor_peer = TrimPeer {
            kind: drag.kind,
            id: drag.anchor_id,
            start0: drag.start0,
            trim0: drag.trim0,
            len0: drag.len0,
            source: drag.source,
            looped: drag.looped,
        };
        let (start, trim, len) = compute_edge_trim(grid, step, delta, drag.left, &anchor_peer);
        let edge_delta = if drag.left {
            start - drag.start0
        } else {
            len - drag.len0
        };
        let anchor_track = match drag.kind {
            DragKind::Midi => {
                let clip = self.midi_clip.as_mut()?;
                clip.start_beat = start;
                clip.trim_start = trim;
                clip.trim_len = Some(len);
                clip.track
            }
            DragKind::Audio => {
                let clip = self.clip.as_mut()?;
                apply_audio_trim(clip, start, trim, len, beats_per_second)
            }
        };
        for peer in &drag.peers {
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
                        apply_audio_trim(clip, p_start, p_trim, p_len, beats_per_second);
                    }
                }
            }
        }
        if !drag.peers.is_empty() || drag.kind == DragKind::Audio {
            self.mark_history_dirty();
        }
        Some(anchor_track)
    }
}
