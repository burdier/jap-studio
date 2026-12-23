//! Picking, dragging, and scrolling. Uses the same viewport as paint.rs.
use super::{
    ClipDrag, ClipHover, DragKind, DragStart, Timeline, TimelineArea, clip_frame::ClipEdge,
    trim::EDGE_PX,
};
use crate::ui::navigation::{Navigation, pinch_factor, scroll_navigation};
use gpui::{PinchEvent, Pixels, Point, ScrollEvent, px};

impl Timeline {
    #[cfg(feature = "p2p")]
    pub(in crate::ui) fn editing_project_clips(&self) -> bool {
        self.overlap.dragging()
            || self.clip_drag.is_some()
            || self.trim_drag.is_some()
            || self.slip_drag.is_some()
            || self.midi_box.is_some()
            || self.tempo_drag.is_some()
    }

    #[cfg(feature = "p2p")]
    pub(in crate::ui) fn active_clip_presence(&self) -> Option<(u64, &str, &'static str)> {
        let (kind, verb) = if let Some(ref drag) = self.trim_drag {
            (drag.kind(), "Trimming")
        } else if let Some(ref drag) = self.slip_drag {
            (drag.kind, "Slipping content")
        } else if let Some(drag) = self.clip_drag {
            (drag.kind, if drag.moved { "Moving" } else { "Selection" })
        } else if self.focused_audio.is_some() {
            let id = self.focused_audio?;
            let c = self
                .clip
                .iter()
                .chain(&self.other_audio_clips)
                .find(|c| c.id == id)?;
            return Some((c.id.value(), &c.name, "Selection"));
        } else {
            let c = self
                .midi_clip
                .as_ref()
                .filter(|c| self.selected_midi.contains(&c.id))?;
            return Some((c.id.value(), &c.name, "Selection"));
        };
        match kind {
            DragKind::Audio => self
                .clip
                .as_ref()
                .map(|c| (c.id.value(), c.name.as_str(), verb)),
            DragKind::Midi => self
                .midi_clip
                .as_ref()
                .map(|c| (c.id.value(), c.name.as_str(), verb)),
        }
    }

    /// Starts dragging or trimming the clip under the pointer.
    pub(crate) fn begin_clip_drag(
        &mut self,
        position: Point<Pixels>,
        track_height: f32,
    ) -> DragStart {
        self.begin_clip_drag_inner(position, track_height, true)
    }

    /// Starts dragging a freshly cloned clip directly (Alt+drag) without triggering trim.
    pub(crate) fn begin_cloned_clip_drag(
        &mut self,
        position: Point<Pixels>,
        track_height: f32,
    ) -> DragStart {
        self.begin_clip_drag_inner(position, track_height, false)
    }

    fn begin_clip_drag_inner(
        &mut self,
        position: Point<Pixels>,
        track_height: f32,
        allow_trim: bool,
    ) -> DragStart {
        self.clip_drag = None;
        self.clip_drag_origin = None;
        self.group_drag = None;
        self.pending_extract = None;
        self.slip_drag = None;
        let bounds = self.lanes_bounds.get();
        if !bounds.contains(&position) {
            return DragStart::NoClipUnderPointer;
        }
        if allow_trim && self.begin_trim(position, track_height) {
            return DragStart::Started;
        }
        let beat = self
            .viewport
            .beat_at(f64::from(f32::from(position.x - bounds.left())));
        let y = f32::from(position.y - bounds.top());
        let Some(row) = self.row_at_y(y, track_height) else {
            return DragStart::NoClipUnderPointer;
        };
        let track = row.track;
        let total_selected = self.selected_audio.len() + self.selected_midi.len();
        if let Some(midi_clip) = &self.midi_clip
            && track == midi_clip.track
            && self.hits_layer(row, y, midi_clip.id)
            && beat >= midi_clip.start_beat
            && beat < midi_clip.end_beat()
        {
            if midi_clip.props.locked {
                return DragStart::BlockedByLock;
            }
            let grab_offset = beat - midi_clip.start_beat;
            let orig = (midi_clip.start_beat, midi_clip.track);
            if total_selected > 1
                && self.selected_midi.contains(&midi_clip.id)
                && !self.selected_audio.is_empty()
            {
                if self.start_group_drag(midi_clip.start_beat, midi_clip.track) {
                    self.clip_drag = Some(ClipDrag {
                        pointer_origin: position,
                        grab_offset,
                        moved: false,
                        kind: DragKind::Midi,
                    });
                    self.clip_drag_origin = Some(orig);
                    return DragStart::Started;
                }
                return DragStart::NoClipUnderPointer;
            }
            let targets = self.midi_edit_targets();
            if self.begin_midi_gesture(&targets) {
                self.clip_drag = Some(ClipDrag {
                    pointer_origin: position,
                    grab_offset,
                    moved: false,
                    kind: DragKind::Midi,
                });
                self.clip_drag_origin = Some(orig);
                return DragStart::Started;
            }
            return if self
                .midi_clips()
                .any(|clip| targets.contains(&clip.id) && clip.props.locked)
            {
                DragStart::BlockedByLock
            } else {
                DragStart::NoClipUnderPointer
            };
        }
        if let Some(clip) = &self.clip
            && track == clip.track
            && self.hits_layer(row, y, clip.id)
            && beat >= clip.start_beat
            && beat < clip.end_beat(self.tempo.bpm())
        {
            if clip.props.locked {
                return DragStart::BlockedByLock;
            }
            let grab_offset = beat - clip.start_beat;
            let orig = (clip.start_beat, clip.track);
            if total_selected > 1 && self.selected_audio.contains(&clip.id) {
                if self.start_group_drag(clip.start_beat, clip.track) {
                    self.clip_drag = Some(ClipDrag {
                        pointer_origin: position,
                        grab_offset,
                        moved: false,
                        kind: DragKind::Audio,
                    });
                    self.clip_drag_origin = Some(orig);
                    return DragStart::Started;
                }
                return DragStart::NoClipUnderPointer;
            }
            self.clip_drag = Some(ClipDrag {
                pointer_origin: position,
                grab_offset,
                moved: false,
                kind: DragKind::Audio,
            });
            self.clip_drag_origin = Some(orig);
            return DragStart::Started;
        }
        DragStart::NoClipUnderPointer
    }

    fn start_group_drag(&mut self, anchor_beat: f64, anchor_track: usize) -> bool {
        let audio: Vec<_> = self
            .clip
            .iter()
            .chain(&self.other_audio_clips)
            .filter(|c| !c.props.locked && self.selected_audio.contains(&c.id))
            .map(|c| (c.id, c.start_beat, c.track))
            .collect();
        let midi: Vec<_> = self
            .midi_clips()
            .filter(|c| !c.props.locked && self.selected_midi.contains(&c.id))
            .map(|c| (c.id, c.start_beat, c.track))
            .collect();
        if audio.len() + midi.len() <= 1 {
            return false;
        }
        if !midi.is_empty() {
            let midi_ids: Vec<_> = midi.iter().map(|(id, _, _)| *id).collect();
            self.begin_midi_gesture(&midi_ids);
        }
        self.group_drag = Some(super::GroupDrag {
            anchor_beat,
            anchor_track,
            audio,
            midi,
        });
        true
    }
    /// Shifts `orig` by `clip_delta` clip-capable tracks, skipping groups and sends.
    pub(super) fn shift_clip_track(
        tracks: &[elevate::musical::track::Track],
        orig: usize,
        clip_delta: isize,
    ) -> Option<usize> {
        let clip_tracks: Vec<usize> = tracks
            .iter()
            .enumerate()
            .filter_map(|(i, t)| t.accepts_clips().then_some(i))
            .collect();
        let pos = clip_tracks.iter().position(|&i| i == orig)?;
        let next = pos.checked_add_signed(clip_delta)?;
        clip_tracks.get(next).copied()
    }

    /// Distance measured in clip-capable tracks between `from` and `to`.
    pub(super) fn clip_track_delta(
        tracks: &[elevate::musical::track::Track],
        from: usize,
        to: usize,
    ) -> Option<isize> {
        let clip_tracks: Vec<usize> = tracks
            .iter()
            .enumerate()
            .filter_map(|(i, t)| t.accepts_clips().then_some(i))
            .collect();
        let a = clip_tracks.iter().position(|&i| i == from)?;
        let b = clip_tracks.iter().position(|&i| i == to)?;
        Some(b as isize - a as isize)
    }

    fn clip_drag_source_group(
        &self,
        tracks: &[elevate::musical::track::Track],
    ) -> Option<elevate::musical::track::TrackId> {
        let (_, orig_track) = self.clip_drag_origin?;
        tracks.get(orig_track).and_then(|t| t.parent)
    }

    fn apply_group_drag(
        &mut self,
        position: Point<Pixels>,
        dest_index: Option<usize>,
        tracks: &[elevate::musical::track::Track],
    ) -> bool {
        let Some(mut drag) = self.clip_drag else {
            return false;
        };
        if !drag.moved
            && (position.x - drag.pointer_origin.x).abs() < px(3.0)
            && (position.y - drag.pointer_origin.y).abs() < px(3.0)
        {
            return false;
        }
        let bounds = self.lanes_bounds.get();
        let beat = self.viewport.beat_at(f64::from(position.x - bounds.left()));
        let raw_anchor = self.magnet_start((beat - drag.grab_offset).max(0.0));
        let group = self.group_drag.as_ref().unwrap();
        let min_start = group
            .audio
            .iter()
            .chain(&group.midi)
            .map(|&(_, start, _)| start)
            .fold(f64::INFINITY, f64::min);
        let delta_beat = (raw_anchor - group.anchor_beat).max(-min_start);
        let clip_delta = dest_index
            .and_then(|dest| Self::clip_track_delta(tracks, group.anchor_track, dest))
            .unwrap_or(0);
        let mapped_audio: Option<Vec<_>> = group
            .audio
            .iter()
            .map(|&(id, start, orig)| {
                Self::shift_clip_track(tracks, orig, clip_delta)
                    .map(|trk| (id, start + delta_beat, trk))
            })
            .collect();
        let mapped_midi: Option<Vec<_>> = group
            .midi
            .iter()
            .map(|&(id, start, orig)| {
                Self::shift_clip_track(tracks, orig, clip_delta)
                    .map(|trk| (id, start + delta_beat, trk))
            })
            .collect();
        let (audio_moves, midi_moves) = match (mapped_audio, mapped_midi) {
            (Some(a), Some(m)) => (a, m),
            _ => (
                group
                    .audio
                    .iter()
                    .map(|&(id, start, orig)| (id, start + delta_beat, orig))
                    .collect(),
                group
                    .midi
                    .iter()
                    .map(|&(id, start, orig)| (id, start + delta_beat, orig))
                    .collect(),
            ),
        };
        for clip in self.clip.iter_mut().chain(&mut self.other_audio_clips) {
            if let Some(&(_, start, trk)) = audio_moves.iter().find(|(id, _, _)| *id == clip.id) {
                clip.start_beat = start;
                clip.track = trk;
            }
        }
        for clip in self.midi_clips_mut() {
            if let Some(&(_, start, trk)) = midi_moves.iter().find(|(id, _, _)| *id == clip.id) {
                clip.start_beat = start;
                clip.track = trk;
            }
        }
        self.edit_beat = (self.group_drag.as_ref().unwrap().anchor_beat + delta_beat).max(0.0);
        drag.moved = true;
        self.clip_drag = Some(drag);
        true
    }

    pub(crate) fn move_clip_in_tracks(
        &mut self,
        position: Point<Pixels>,
        height: f32,
        tracks: &[elevate::musical::track::Track],
    ) -> Option<usize> {
        let bounds = self.lanes_bounds.get();
        if self.midi_box.is_some() {
            self.update_midi_box(position, height);
            return None;
        }
        if height > 0.0
            && !tracks.is_empty()
            && self.trim_drag.is_none()
            && self.slip_drag.is_none()
        {
            let y_rel = f32::from(position.y - bounds.top());
            let total_height = self
                .layout
                .as_ref()
                .map_or(tracks.len() as f32 * height, |l| l.height);
            let below_all_tracks = y_rel > total_height + 6.0;
            let index = self.drag_track_at_y(y_rel, height, tracks.len())?;
            let source_group = self.clip_drag_source_group(tracks);
            let extract_target = if let Some(group_id) = source_group
                && (below_all_tracks
                    || (!tracks[index].accepts_clips()
                        && tracks[index].kind == elevate::musical::track::TrackKind::Group))
            {
                Some(super::PendingClipExtract::FromGroup(group_id))
            } else if below_all_tracks {
                // Allows extracting clips from a Z2/Z3 layer or from the last track into a new track.
                Some(super::PendingClipExtract::ToNewTrack)
            } else {
                None
            };
            self.pending_extract = extract_target;
            if extract_target.is_some() || !tracks[index].accepts_clips() {
                if self.group_drag.is_some() {
                    return self
                        .apply_group_drag(position, None, tracks)
                        .then_some(index);
                }
                if let Some(mut drag) = self.clip_drag
                    && drag.kind == DragKind::Midi
                    && self
                        .midi_gesture
                        .as_ref()
                        .is_some_and(|gesture| gesture.clips.len() > 1)
                {
                    if !drag.moved
                        && (position.x - drag.pointer_origin.x).abs() < px(3.0)
                        && (position.y - drag.pointer_origin.y).abs() < px(3.0)
                    {
                        return None;
                    }
                    let beat = self.viewport.beat_at(f64::from(position.x - bounds.left()));
                    let anchor_track = self.midi_clip.as_ref()?.track;
                    let result =
                        self.move_midi_group(beat - drag.grab_offset, anchor_track, tracks);
                    if result.is_some() {
                        drag.moved = true;
                        self.clip_drag = Some(drag);
                    }
                    return result;
                }
                return self.move_clip_with_track(position, height, tracks.len(), false);
            }
            if self.group_drag.is_some() {
                return self
                    .apply_group_drag(position, Some(index), tracks)
                    .then_some(index);
            }
            if let Some(mut drag) = self.clip_drag
                && drag.kind == DragKind::Midi
                && self
                    .midi_gesture
                    .as_ref()
                    .is_some_and(|gesture| gesture.clips.len() > 1)
            {
                if !drag.moved
                    && (position.x - drag.pointer_origin.x).abs() < px(3.0)
                    && (position.y - drag.pointer_origin.y).abs() < px(3.0)
                {
                    return None;
                }
                let beat = self.viewport.beat_at(f64::from(position.x - bounds.left()));
                let result = self.move_midi_group(beat - drag.grab_offset, index, tracks);
                if result.is_some() {
                    drag.moved = true;
                    self.clip_drag = Some(drag);
                }
                return result;
            }
        }
        self.move_clip(position, height, tracks.len())
    }
    pub(crate) fn move_clip(
        &mut self,
        position: Point<Pixels>,
        track_height: f32,
        track_count: usize,
    ) -> Option<usize> {
        self.move_clip_with_track(position, track_height, track_count, true)
    }

    fn move_clip_with_track(
        &mut self,
        position: Point<Pixels>,
        track_height: f32,
        track_count: usize,
        allow_track_change: bool,
    ) -> Option<usize> {
        if self.slip_drag.is_some() {
            return self.apply_slip(position);
        }
        if self.trim_drag.is_some() {
            return self.apply_trim(position);
        }
        let mut drag = self.clip_drag?;
        if track_count == 0
            || (!drag.moved
                && (position.x - drag.pointer_origin.x).abs() < px(3.0)
                && (position.y - drag.pointer_origin.y).abs() < px(3.0))
        {
            return None;
        }
        drag.moved = true;
        self.clip_drag = Some(drag);
        let grab_offset = drag.grab_offset;
        let kind = drag.kind;
        let bounds = self.lanes_bounds.get();
        let beat = self
            .viewport
            .beat_at(f64::from(f32::from(position.x - bounds.left())));
        let track = if allow_track_change {
            self.drag_track_at_y(
                f32::from(position.y - bounds.top()),
                track_height,
                track_count,
            )?
        } else {
            match kind {
                DragKind::Audio => self.clip.as_ref()?.track,
                DragKind::Midi => self.midi_clip.as_ref()?.track,
            }
        };
        match kind {
            DragKind::Audio => {
                let start = self.magnet_start(beat - grab_offset);
                let clip = self.clip.as_mut()?;
                clip.start_beat = start;
                clip.track = track;
                self.edit_beat = start;
            }
            DragKind::Midi => {
                let start = self.magnet_start(beat - grab_offset);
                let clip = self.midi_clip.as_mut()?;
                clip.start_beat = start;
                clip.track = track;
                self.edit_beat = start;
            }
        }
        Some(track)
    }
    /// Free start position unless near a visible grid line, where it snaps.
    pub(super) fn magnet_start(&mut self, raw: f64) -> f64 {
        let raw = raw.max(0.0);
        let step = self.active_grid_step();
        if !(step > 0.0) {
            self.snap_guide.track(raw, None);
            return raw;
        }
        let grid = self.viewport.grid();
        let hit = grid.magnet(raw, step);
        let start = hit.filter(|hit| hit.captured).map_or(raw, |hit| hit.target);
        self.snap_guide.track(start, hit);
        start
    }

    pub(in crate::ui) fn active_drag_automation_moves(
        &self,
        tracks: &[elevate::musical::track::Track],
    ) -> Vec<super::automation_follow::ClipAutomationMove> {
        use super::automation_follow::ClipAutomationMove;
        if !self.clip_drag.is_some_and(|drag| drag.moved) {
            return Vec::new();
        }
        let bpm = self.tempo.bpm();
        let mut moves = Vec::new();
        if let Some(group) = &self.group_drag {
            for &(id, orig_start, orig_track) in &group.audio {
                if let Some(clip) = self.audio_clips().find(|c| c.id == id)
                    && let (Some(src), Some(dest)) = (
                        tracks.get(orig_track).map(|t| t.id),
                        tracks.get(clip.track).map(|t| t.id),
                    )
                    && (src != dest || (clip.start_beat - orig_start).abs() > 1e-6)
                {
                    let len = clip.length_beats(bpm);
                    moves.push(ClipAutomationMove {
                        src_track: src,
                        src_start: orig_start,
                        src_end: orig_start + len,
                        dest_track: dest,
                        dest_start: clip.start_beat,
                    });
                }
            }
            for &(id, orig_start, orig_track) in &group.midi {
                if let Some(clip) = self.midi_clips().find(|c| c.id == id)
                    && let (Some(src), Some(dest)) = (
                        tracks.get(orig_track).map(|t| t.id),
                        tracks.get(clip.track).map(|t| t.id),
                    )
                    && (src != dest || (clip.start_beat - orig_start).abs() > 1e-6)
                {
                    let len = clip.duration_beats();
                    moves.push(ClipAutomationMove {
                        src_track: src,
                        src_start: orig_start,
                        src_end: orig_start + len,
                        dest_track: dest,
                        dest_start: clip.start_beat,
                    });
                }
            }
            return moves;
        }
        let Some(drag) = self.clip_drag else {
            return moves;
        };
        match drag.kind {
            DragKind::Midi => {
                if let Some(before) = &self.midi_gesture {
                    for orig in &before.clips {
                        if let Some(clip) = self.midi_clips().find(|c| c.id == orig.id)
                            && let (Some(src), Some(dest)) = (
                                tracks.get(orig.track).map(|t| t.id),
                                tracks.get(clip.track).map(|t| t.id),
                            )
                            && (src != dest || (clip.start_beat - orig.start_beat).abs() > 1e-6)
                        {
                            moves.push(ClipAutomationMove {
                                src_track: src,
                                src_start: orig.start_beat,
                                src_end: orig.end_beat(),
                                dest_track: dest,
                                dest_start: clip.start_beat,
                            });
                        }
                    }
                }
            }
            DragKind::Audio => {
                if let (Some((orig_start, orig_track)), Some(clip)) =
                    (self.clip_drag_origin, self.clip.as_ref())
                    && let (Some(src), Some(dest)) = (
                        tracks.get(orig_track).map(|t| t.id),
                        tracks.get(clip.track).map(|t| t.id),
                    )
                    && (src != dest || (clip.start_beat - orig_start).abs() > 1e-6)
                {
                    let len = clip.length_beats(bpm);
                    moves.push(ClipAutomationMove {
                        src_track: src,
                        src_start: orig_start,
                        src_end: orig_start + len,
                        dest_track: dest,
                        dest_start: clip.start_beat,
                    });
                }
            }
        }
        moves
    }
    pub(in crate::ui) fn clip_moved(&self) -> bool {
        self.clip_drag.is_some_and(|drag| drag.moved)
            || self.trim_drag.as_ref().is_some_and(|drag| drag.moved)
            || self.slip_drag.as_ref().is_some_and(|drag| drag.moved)
    }
    pub(in crate::ui) fn is_dragging_clip(&self) -> bool {
        self.clip_drag.is_some_and(|drag| drag.moved) || self.slip_drag.is_some()
    }
    pub(in crate::ui) fn active_clip_drag_kind(&self) -> Option<DragKind> {
        self.clip_drag
            .and_then(|drag| drag.moved.then_some(drag.kind))
    }
    pub(in crate::ui) fn pending_extract(&self) -> Option<super::PendingClipExtract> {
        self.pending_extract
    }
    pub(in crate::ui) fn take_extract(&mut self) -> Option<super::PendingClipExtract> {
        self.pending_extract.take()
    }
    pub(in crate::ui) fn dragged_clip_ids(
        &self,
    ) -> (
        Vec<elevate::musical::clip::ClipId>,
        Vec<elevate::musical::clip::ClipId>,
    ) {
        if let Some(group) = &self.group_drag {
            return (
                group.audio.iter().map(|(id, _, _)| *id).collect(),
                group.midi.iter().map(|(id, _, _)| *id).collect(),
            );
        }
        match self.clip_drag.map(|drag| drag.kind) {
            Some(DragKind::Audio) => (self.clip.iter().map(|c| c.id).collect(), Vec::new()),
            Some(DragKind::Midi) => (Vec::new(), self.midi_edit_targets()),
            None => (Vec::new(), Vec::new()),
        }
    }
    /// Returns the dragged clip to its original position (useful when dropping onto the Sampler).
    pub(in crate::ui) fn restore_clip_drag_origin(&mut self) {
        self.pending_extract = None;
        let Some(drag) = self.clip_drag else {
            return;
        };
        let kind = drag.kind;
        if let Some(group) = self.group_drag.take() {
            for (id, start, trk) in group.audio {
                if let Some(c) = self
                    .clip
                    .iter_mut()
                    .chain(&mut self.other_audio_clips)
                    .find(|c| c.id == id)
                {
                    c.start_beat = start;
                    c.track = trk;
                }
            }
            for (id, start, trk) in group.midi {
                if let Some(c) = self.midi_clips_mut().find(|c| c.id == id) {
                    c.start_beat = start;
                    c.track = trk;
                }
            }
            return;
        }
        if let Some((start, trk)) = self.clip_drag_origin {
            match kind {
                DragKind::Audio => {
                    if let Some(c) = &mut self.clip {
                        c.start_beat = start;
                        c.track = trk;
                    }
                }
                DragKind::Midi => {
                    if !self.rollback_midi_gesture()
                        && let Some(c) = &mut self.midi_clip
                    {
                        c.start_beat = start;
                        c.track = trk;
                    }
                }
            }
        }
    }
    pub(crate) fn end_clip_drag(&mut self) -> bool {
        let slip = self.finish_slip_selection();
        let edited = self.commit_midi_gesture();
        let selected = self.finish_midi_box();
        if self.clip_drag.is_some_and(|drag| drag.moved) {
            self.snap_guide.release();
        } else {
            self.snap_guide.land(None);
        }
        self.clip_drag = None;
        self.clip_drag_origin = None;
        self.group_drag = None;
        self.pending_extract = None;
        self.cancel_pending_clip_click();
        self.trim_drag = None;
        self.snap_bypass = false;
        self.slip_drag = None;
        self.region_drag = None;
        self.loop_drag = None;
        self.hover_dragging = false;
        let gain = self.overlap.finish_gain();
        let fade = self.fade_drag.take().is_some();
        edited || selected || slip || gain || fade
    }
    pub(crate) fn hover_track(&self) -> Option<usize> {
        self.hover_track
    }
    pub(crate) fn hover_dragging(&self) -> bool {
        self.hover_dragging || self.clip_drag.is_some()
    }
    pub(crate) fn hovering_clip_edge(&self) -> bool {
        self.trim_drag.is_some() || self.hover_clip.is_some_and(|hover| hover.edge.is_some())
    }
    pub(crate) fn update_hover(
        &mut self,
        position: Point<Pixels>,
        dragging: bool,
        track_height: f32,
        track_count: usize,
    ) -> bool {
        let bounds = self.lanes_bounds.get();
        let y_rel = f32::from(position.y - bounds.top());
        let x_ok = position.x >= px(0.0) && position.x <= bounds.right();
        let next_track = if x_ok && y_rel >= 0.0 && track_height > 0.0 {
            self.row_at_y(y_rel, track_height)
                .map(|r| r.track)
                .filter(|i| *i < track_count)
        } else {
            None
        };
        let next_drag = next_track.is_some() && (dragging || self.clip_drag.is_some());
        let next_clip = self.clip_hover_at(position, track_height);
        let probe_point = next_clip
            .filter(|hit| {
                !dragging
                    && self
                        .clip
                        .iter()
                        .chain(&self.other_audio_clips)
                        .any(|clip| clip.id == hit.id)
            })
            .map(|_| position);
        let point_changed = self.probe.pointer != probe_point;
        self.probe.pointer = probe_point;
        let changed = point_changed
            || self.hover_track != next_track
            || self.hover_dragging != next_drag
            || self.hover_clip != next_clip;
        self.hover_track = next_track;
        self.hover_dragging = next_drag;
        self.hover_clip = next_clip;
        changed
    }

    pub(super) fn clip_hover_at(
        &self,
        position: Point<Pixels>,
        track_height: f32,
    ) -> Option<ClipHover> {
        let bounds = self.lanes_bounds.get();
        if !bounds.contains(&position) {
            return None;
        }
        let y = f32::from(position.y - bounds.top());
        let row = self.row_at_y(y, track_height)?;
        let beat = self
            .viewport
            .beat_at(f64::from(f32::from(position.x - bounds.left())));
        let hit = |id, clip_track, start, end, locked| {
            if clip_track != row.track
                || !self.hits_layer(row, y, id)
                || beat < start
                || beat >= end
            {
                return None;
            }
            let edge_beats = self.viewport.grid().edge_beats(EDGE_PX, end - start);
            let edge = if locked {
                None
            } else if beat - start <= edge_beats {
                Some(ClipEdge::Left)
            } else if end - beat <= edge_beats {
                Some(ClipEdge::Right)
            } else {
                None
            };
            Some(ClipHover { id, edge })
        };
        if let Some(clip) = self.midi_clip.as_ref()
            && let Some(hover) = hit(
                clip.id,
                clip.track,
                clip.start_beat,
                clip.end_beat(),
                clip.props.locked,
            )
        {
            return Some(hover);
        }
        for clip in self.other_midi_clips.iter().rev() {
            if let Some(hover) = hit(
                clip.id,
                clip.track,
                clip.start_beat,
                clip.end_beat(),
                clip.props.locked,
            ) {
                return Some(hover);
            }
        }
        if let Some(clip) = self.clip.as_ref()
            && let Some(hover) = hit(
                clip.id,
                clip.track,
                clip.start_beat,
                clip.end_beat(self.tempo.bpm()),
                clip.props.locked,
            )
        {
            return Some(hover);
        }
        self.other_audio_clips.iter().rev().find_map(|clip| {
            hit(
                clip.id,
                clip.track,
                clip.start_beat,
                clip.end_beat(self.tempo.bpm()),
                clip.props.locked,
            )
        })
    }
    /// Returns `true` if the pointer is over a clip's top title bar
    /// (as in Ableton Live, the title bar always lets you drag the clip even when the Region tool is active).
    pub(crate) fn is_over_clip_title(
        &self,
        position: Point<Pixels>,
        track_height: f32,
        design: &super::DesignSystem,
    ) -> bool {
        let bounds = self.lanes_bounds.get();
        if !bounds.contains(&position) {
            return false;
        }
        let y = f32::from(position.y - bounds.top());
        let Some(row) = self.row_at_y(y, track_height) else {
            return false;
        };
        let title_h = super::clip_frame::title_height(design);
        if y - Self::lane_top(row, y) > title_h {
            return false;
        }
        let beat = self
            .viewport
            .beat_at(f64::from(f32::from(position.x - bounds.left())));
        let bpm = self.tempo.bpm();
        self.midi_clips().any(|c| {
            c.track == row.track
                && self.hits_layer(row, y, c.id)
                && beat >= c.start_beat
                && beat < c.end_beat()
        }) || self.clip.iter().chain(&self.other_audio_clips).any(|c| {
            c.track == row.track
                && self.hits_layer(row, y, c.id)
                && beat >= c.start_beat
                && beat < c.end_beat(bpm)
        })
    }

    pub(crate) fn beat_at_position(
        &self,
        position: Point<Pixels>,
        area: TimelineArea,
    ) -> Option<f64> {
        let bounds = self.bounds(area).get();
        bounds.contains(&position).then(|| {
            self.viewport
                .beat_at(f64::from(position.x - bounds.left()))
                .max(0.0)
        })
    }

    pub(crate) fn place_cursor(
        &mut self,
        position: Point<Pixels>,
        area: TimelineArea,
        track_height: f32,
        track_count: usize,
    ) -> Option<usize> {
        self.edit_beat = self.beat_at_position(position, area)?;
        if area == TimelineArea::Lanes {
            let bounds = self.bounds(area).get();
            let track = self
                .row_at_y(f32::from(position.y - bounds.top()), track_height)?
                .track;
            (track < track_count).then_some(track)
        } else {
            None
        }
    }
    /// Scrolls time horizontally and returns the vertical delta for the shared track scroll.
    pub(crate) fn scroll(&mut self, event: &ScrollEvent, area: TimelineArea) -> f32 {
        match scroll_navigation(event) {
            Navigation::Zoom(factor) => {
                let x = f64::from(f32::from(event.position.x - self.bounds(area).get().left()));
                self.viewport.zoom_at(x, factor);
                0.0
            }
            Navigation::Pan { x, y } => {
                let amount = if area != TimelineArea::Lanes && x.abs() < y.abs() {
                    y
                } else {
                    x
                };
                if amount.abs() > 2.0 && self.playhead.is_some() {
                    self.follow_playhead = false;
                }
                self.viewport.first_beat =
                    (self.viewport.first_beat - amount / self.viewport.pixels_per_beat).max(0.0);
                if area == TimelineArea::Lanes {
                    y as f32
                } else {
                    0.0
                }
            }
        }
    }

    pub(crate) fn pinch(&mut self, event: &PinchEvent, area: TimelineArea) {
        if let Some(factor) = pinch_factor(event) {
            let x = f64::from(f32::from(event.position.x - self.bounds(area).get().left()));
            self.viewport.zoom_at(x, factor);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::timeline::PendingClipExtract;
    use elevate::musical::{
        clip::{ClipId, MidiClip},
        model::Pattern,
        time::{PPQ, Tick},
        track::{Track, TrackKind},
    };
    use gpui::{Bounds, size};

    #[test]
    fn clip_track_delta_and_shift_jump_over_folder_group_rows() {
        let root_a = Track::new("Root A", TrackKind::Audio);
        let root_b = Track::new("Root B", TrackKind::Audio);
        let group = Track::new("Group", TrackKind::Group);
        let mut child_a = Track::new("Child A", TrackKind::Audio);
        child_a.parent = Some(group.id);
        let mut child_b = Track::new("Child B", TrackKind::Audio);
        child_b.parent = Some(group.id);
        let tracks = [root_a, root_b, group, child_a, child_b];

        // Shifting from Child A (3) toward Root B (1) is -1 clip-track step,
        // so Child B (4) skips over the Group header (2) to Root B (1)
        // and Child A lands on Root A (0).
        let delta = Timeline::clip_track_delta(&tracks, 3, 1).unwrap();
        assert_eq!(delta, -1);
        assert_eq!(Timeline::shift_clip_track(&tracks, 3, -2), Some(0));
        assert_eq!(Timeline::shift_clip_track(&tracks, 4, -2), Some(1));
        assert_eq!(Timeline::shift_clip_track(&tracks, 1, 1), Some(3));
    }

    #[test]
    fn arrangement_follow_playhead_scrolls_and_yields_to_active_drags() {
        let mut timeline = Timeline::new(40.0);
        timeline.lanes_bounds.set(Bounds::new(
            Point::new(px(0.0), px(0.0)),
            size(px(400.0), px(120.0)),
        ));
        // Visible span = 400 / 40 = 10 beats. Threshold = 8.8 beats.
        timeline.playhead = Some(9.5);
        timeline.follow_arrangement_playhead();
        assert!((timeline.viewport.first_beat - 8.0).abs() < 1e-6);

        // Loops back near beat 0.
        timeline.playhead = Some(0.5);
        timeline.follow_arrangement_playhead();
        assert_eq!(timeline.viewport.first_beat, 0.0);

        // Never hijacks viewport while user disabled follow or is dragging a clip.
        timeline.follow_playhead = false;
        timeline.playhead = Some(25.0);
        timeline.follow_arrangement_playhead();
        assert_eq!(timeline.viewport.first_beat, 0.0);
    }

    #[test]
    fn dragging_grouped_clip_onto_group_header_or_below_marks_extract() {
        let group = Track::new("Group", TrackKind::Group);
        let mut child = Track::new("Child", TrackKind::Audio);
        child.parent = Some(group.id);
        let tracks = [group.clone(), child];

        let mut timeline = Timeline::new(40.0);
        timeline.lanes_bounds.set(Bounds::new(
            Point::new(px(0.0), px(0.0)),
            size(px(800.0), px(120.0)),
        ));
        let clip = MidiClip::new("MIDI", 1, 0.0, Pattern::new(Tick(4 * PPQ)).unwrap());
        timeline.insert_midi_clip(clip);

        // Drag start on the child track (row 1, Y = 50).
        timeline.begin_clip_drag(Point::new(px(20.0), px(50.0)), 40.0);
        // Dragging over the Group header (row 0, Y = 10) marks extraction.
        timeline.move_clip_in_tracks(Point::new(px(60.0), px(10.0)), 40.0, &tracks);
        assert_eq!(
            timeline.pending_extract(),
            Some(PendingClipExtract::FromGroup(group.id))
        );

        // Dragging below all tracks (Y = 100 > 80 + 6) also marks extraction.
        timeline.move_clip_in_tracks(Point::new(px(80.0), px(100.0)), 40.0, &tracks);
        assert_eq!(
            timeline.pending_extract(),
            Some(PendingClipExtract::FromGroup(group.id))
        );
    }

    #[test]
    fn tejer_eq_z_band_rows_allow_picking_and_dragging_parent_clip() {
        use crate::ui::track_layout::{TrackLayout, TrackRow};
        let tracks = [Track::new("Lead", TrackKind::Audio)];
        let mut timeline = Timeline::new(40.0);
        timeline.lanes_bounds.set(Bounds::new(
            Point::new(px(0.0), px(0.0)),
            size(px(800.0), px(200.0)),
        ));
        let clip = MidiClip::new("MIDI", 0, 1.0, Pattern::new(Tick(4 * PPQ)).unwrap());
        let clip_id = clip.id;
        timeline.insert_midi_clip(clip);

        // Simulates a track with 1 clip lane + 2 Weave EQ bands (Z1 at y=40..80, Z2 at y=80..120).
        timeline.layout = Some(TrackLayout {
            rows: vec![TrackRow {
                track: 0,
                lanes: 3,
                bands: 2,
                selected_band: Some(0),
                top: 0.0,
                height: 120.0,
            }],
            height: 120.0,
            ..Default::default()
        });

        // Clicking and dragging inside row Z1 (y = 55) should activate and move the parent clip,
        // without falsely triggering the `[i|M|L]` pill (which only exists on the top lane).
        assert!(
            timeline
                .hit_clip_bar(Point::new(px(48.0), px(46.0)), 40.0)
                .is_none()
        );
        assert!(timeline.activate_midi_clip_at(Point::new(px(100.0), px(55.0)), 40.0));
        assert_eq!(
            timeline.begin_clip_drag(Point::new(px(100.0), px(55.0)), 40.0),
            DragStart::Started
        );
        timeline.move_clip_in_tracks(Point::new(px(180.0), px(55.0)), 40.0, &tracks);
        assert_eq!(timeline.midi_clip.as_ref().unwrap().id, clip_id);
        assert!((timeline.midi_clip.as_ref().unwrap().start_beat - 3.0).abs() < 1e-6);
    }

    #[test]
    fn begin_clip_drag_reports_locked_only_when_targeted_clip_is_locked() {
        let mut timeline = Timeline::new(40.0);
        timeline.lanes_bounds.set(Bounds::new(
            Point::new(px(0.0), px(0.0)),
            size(px(800.0), px(120.0)),
        ));
        assert_eq!(
            timeline.begin_clip_drag(Point::new(px(40.0), px(20.0)), 40.0),
            DragStart::NoClipUnderPointer
        );

        let mut locked = MidiClip::new("Lock", 0, 0.0, Pattern::new(Tick(4 * PPQ)).unwrap());
        locked.props.locked = true;
        timeline.insert_midi_clip(locked);
        assert_eq!(
            timeline.begin_clip_drag(Point::new(px(40.0), px(20.0)), 40.0),
            DragStart::BlockedByLock
        );

        // If begin_midi_gesture fails for a reason other than lock (targets without clips),
        // it must not falsely report BlockedByLock.
        let mut unlocked = MidiClip::new("Open", 0, 0.0, Pattern::new(Tick(4 * PPQ)).unwrap());
        let id = unlocked.id;
        timeline.midi_clip = Some(unlocked.clone());
        unlocked.props.locked = false;
        timeline.selected_midi = vec![id, ClipId::fresh()];
        assert_eq!(
            timeline.begin_clip_drag(Point::new(px(40.0), px(20.0)), 40.0),
            DragStart::Started
        );
        // Forces a begin_midi_gesture failure by leaving selected_midi with only a nonexistent ID
        // that artificially contains id in selected_midi -> tested when it matches no clip:
        timeline.selected_midi = vec![ClipId::fresh()];
        timeline.midi_clip.as_mut().unwrap().props.locked = false;
        // Without a selection that includes the active clip, midi_edit_targets uses the active one and starts.
        // With a second selected locked clip it does report BlockedByLock.
        let mut partner = MidiClip::new("Partner", 0, 8.0, Pattern::new(Tick(4 * PPQ)).unwrap());
        partner.props.locked = true;
        let partner_id = partner.id;
        timeline.other_midi_clips.push(partner);
        timeline.selected_midi = vec![id, partner_id];
        assert_eq!(
            timeline.begin_clip_drag(Point::new(px(40.0), px(20.0)), 40.0),
            DragStart::BlockedByLock
        );
    }

    #[test]
    fn z2_layer_clip_can_clone_and_drag_out_below_all_tracks() {
        use crate::ui::track_layout::{TrackLayout, TrackRow};
        let tracks = [Track::new("Track Z", TrackKind::Audio)];
        let mut timeline = Timeline::new(40.0);
        timeline.lanes_bounds.set(Bounds::new(
            Point::new(px(0.0), px(0.0)),
            size(px(800.0), px(200.0)),
        ));
        let clip_a = MidiClip::new("A", 0, 0.0, Pattern::new(Tick(4 * PPQ)).unwrap());
        let clip_b = MidiClip::new("B", 0, 0.0, Pattern::new(Tick(4 * PPQ)).unwrap());
        let id_a = clip_a.id;
        let id_b = clip_b.id;
        timeline.insert_midi_clip(clip_a);
        timeline.insert_midi_clip(clip_b);

        let mut layout = TrackLayout {
            rows: vec![TrackRow {
                track: 0,
                lanes: 2,
                bands: 0,
                selected_band: None,
                top: 0.0,
                height: 80.0,
            }],
            height: 80.0,
            ..Default::default()
        };
        layout.assign_layers(vec![(0, 0.0, 4.0, id_a), (0, 0.0, 4.0, id_b)]);
        let b_slot = layout.clip_slot(layout.rows[0], id_b);
        assert_eq!(b_slot, 1);

        // Simulates Alt+drag on the clip in Z2 (slot 1): the clone inherits slot 1 and drags.
        let clone = timeline.midi_clip.as_ref().unwrap().duplicate();
        let clone_id = clone.id;
        layout.copy_clip_slot(id_b, clone_id);
        timeline.layout = Some(layout);
        timeline.insert_midi_clip(clone);
        assert_eq!(
            timeline.begin_cloned_clip_drag(Point::new(px(40.0), px(60.0)), 40.0),
            DragStart::Started
        );
        timeline.move_clip_in_tracks(Point::new(px(120.0), px(100.0)), 40.0, &tracks);
        assert_eq!(
            timeline.pending_extract(),
            Some(PendingClipExtract::ToNewTrack)
        );
        assert!((timeline.midi_clip.as_ref().unwrap().start_beat - 2.0).abs() < 1e-6);
    }
}
