//! Arrangement Paint Sample brush: click or drag to stamp the selected sample on grid snap or free.
use super::{DawApp, file_import::imported_audio_shared};
use crate::audio::{AudioClip, AudioFile};
use elevate::explorer::EntryKind;
use gpui::{AppContext, Context, Pixels, Point, Task};
use std::{path::PathBuf, sync::Arc};

const MAX_DRAG_GRID_CELLS: usize = 128;

#[derive(Clone, Debug)]
pub(crate) struct PaintPreview {
    pub label: String,
    pub duration_beats: Option<f64>,
    pub bypass_snap: bool,
}

#[derive(Clone, Debug)]
pub(in crate::ui) struct PaintStroke {
    track: usize,
    last_cell: Option<i64>,
    last_free_beat: f64,
    count: usize,
    name: String,
}

#[derive(Default)]
pub(in crate::ui) struct PaintSampleTool {
    pub active: bool,
    cached: Option<(PathBuf, Arc<AudioFile>)>,
    decoding: Option<PathBuf>,
    pending_stamp: Option<(Option<usize>, f64)>,
    decode_task: Option<Task<()>>,
    pub stroke: Option<PaintStroke>,
}

/// Snaps `raw_beat` to the active grid cell start when `grid_step > 0.0`, or leaves it free.
pub(in crate::ui) fn quantize_paint_beat(raw_beat: f64, grid_step: f64) -> (f64, f64) {
    let raw = raw_beat.max(0.0);
    if grid_step > 0.0 && grid_step.is_finite() {
        let cell = (raw / grid_step).floor().max(0.0);
        (cell * grid_step, grid_step)
    } else {
        (raw, 0.0)
    }
}

/// Lists contiguous grid cell indices swept between `prev` and `curr` (inclusive, bounded).
pub(in crate::ui) fn interpolated_grid_cells(prev: i64, curr: i64) -> Vec<i64> {
    if curr >= prev {
        (prev..=curr).take(MAX_DRAG_GRID_CELLS).collect()
    } else {
        (curr..=prev).rev().take(MAX_DRAG_GRID_CELLS).collect()
    }
}

impl DawApp {
    pub(in crate::ui) fn toggle_paint_sample(&mut self) {
        if self.paint_sample.active {
            self.exit_paint_sample();
            return;
        }
        self.paint_sample.active = true;
        self.timeline.region_tool = false;
        self.timeline.automation_mode = false;
        self.timeline.end_automation_drag();
        self.timeline.end_clip_drag();
        self.paint_sample.stroke = None;
        self.paint_sample.pending_stamp = None;
        self.center_view = super::CenterView::Arrangement;
        let snap_hint = if self.timeline.active_grid_step() > 0.0 {
            format!("Snap {}", self.timeline.snap.label())
        } else {
            "Free".into()
        };
        self.status_message = format!(
            "Paint Sample ({snap_hint}) · click or drag on Arrangement · Right-click clip: erase · Esc: exit"
        );
    }

    pub(in crate::ui) fn exit_paint_sample(&mut self) {
        if !self.paint_sample.active
            && self.paint_sample.stroke.is_none()
            && self.timeline.paint_preview.is_none()
        {
            return;
        }
        self.paint_sample.active = false;
        self.paint_sample.stroke = None;
        self.paint_sample.pending_stamp = None;
        self.timeline.paint_preview = None;
        self.status_message = "Normal Selection tool".into();
    }

    pub(in crate::ui) fn sync_paint_preview(&mut self, cx: &mut Context<Self>) {
        if !self.paint_sample.active || !self.arrangement_visible() {
            self.timeline.paint_preview = None;
            return;
        }
        if let Some((path, name, cached)) = self.selected_paint_sample_info(cx) {
            if let Some(p) = path.as_ref()
                && cached.is_none()
            {
                self.ensure_paint_sample_decoded(p.clone(), cx);
            }
            let bpm = self.timeline.tempo.bpm();
            let duration_beats = cached.as_ref().map(|file| {
                let beats = file.duration() * bpm / 60.0;
                if beats.is_finite() && beats > 0.0 {
                    beats
                } else {
                    1.0
                }
            });
            let mode = if self.timeline.active_grid_step() > 0.0 {
                format!("Snap {}", self.timeline.snap.label())
            } else {
                "Free".into()
            };
            self.timeline.paint_preview = Some(PaintPreview {
                label: format!("{name} · {mode}"),
                duration_beats,
                bypass_snap: false,
            });
        } else {
            self.timeline.paint_preview = Some(PaintPreview {
                label: "Select audio sample in Explorer".into(),
                duration_beats: None,
                bypass_snap: false,
            });
        }
    }

    pub(in crate::ui) fn begin_paint_sample(
        &mut self,
        position: Point<Pixels>,
        bypass_snap: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some((track_opt, beat, step)) = self.timeline.paint_beat_and_track(
            position,
            self.ds.track_header_height,
            self.tracks.len(),
            bypass_snap,
        ) else {
            return false;
        };
        let Some((path, name, cached)) = self.selected_paint_sample_info(cx) else {
            self.status_message =
                "Select an audio sample in Explorer or click an audio clip before painting".into();
            return true;
        };
        let Some(file) = cached else {
            if let Some(path) = path {
                self.paint_sample.pending_stamp = Some((track_opt, beat));
                self.ensure_paint_sample_decoded(path, cx);
                self.status_message = format!("Loading {name}…");
            }
            return true;
        };
        let Some(track) = self.resolve_or_create_paint_track(track_opt, &name) else {
            return true;
        };
        self.select_track(track, false, false);
        let stamped = self.stamp_audio_at(track, beat, step, &file);
        self.paint_sample.stroke = Some(PaintStroke {
            track,
            last_cell: (step > 0.0).then_some((beat / step).round() as i64),
            last_free_beat: beat,
            count: usize::from(stamped),
            name,
        });
        if stamped {
            self.publish_clip_edit();
        }
        true
    }

    pub(in crate::ui) fn move_paint_sample(
        &mut self,
        position: Point<Pixels>,
        bypass_snap: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.paint_sample.active || self.paint_sample.stroke.is_none() {
            return false;
        }
        let Some((track_opt, beat, step)) = self.timeline.paint_beat_and_track(
            position,
            self.ds.track_header_height,
            self.tracks.len(),
            bypass_snap,
        ) else {
            return false;
        };
        let Some((_, _, Some(file))) = self.selected_paint_sample_info(cx) else {
            return false;
        };
        let mut stroke = self.paint_sample.stroke.take().expect("checked");
        if let Some(row) = track_opt
            && row != stroke.track
            && self.track_accepts_clips(row)
        {
            stroke.track = row;
            stroke.last_cell = None;
            self.select_track(row, false, false);
        }
        let mut added = false;
        if step > 0.0 {
            let curr_cell = (beat / step).round() as i64;
            let cells = match stroke.last_cell {
                Some(prev) => interpolated_grid_cells(prev, curr_cell),
                None => vec![curr_cell],
            };
            for cell in cells {
                let target_beat = (cell.max(0) as f64) * step;
                if self.stamp_audio_at(stroke.track, target_beat, step, &file) {
                    stroke.count += 1;
                    added = true;
                }
            }
            stroke.last_cell = Some(curr_cell);
        } else {
            let bpm = self.timeline.tempo.bpm();
            let stride = (file.duration() * bpm / 60.0).clamp(0.25, 4.0);
            if (beat - stroke.last_free_beat).abs() >= stride
                && self.stamp_audio_at(stroke.track, beat, 0.0, &file)
            {
                stroke.last_free_beat = beat;
                stroke.count += 1;
                added = true;
            }
        }
        self.paint_sample.stroke = Some(stroke);
        if added {
            self.publish_clip_edit();
        }
        added
    }

    pub(in crate::ui) fn finish_paint_sample(&mut self) -> bool {
        let Some(stroke) = self.paint_sample.stroke.take() else {
            return false;
        };
        if stroke.count == 0 {
            return false;
        }
        self.publish_clip_edit();
        self.commit_history_now("Paint sample");
        self.status_message = if stroke.count == 1 {
            format!("Painted {} on track {}", stroke.name, stroke.track + 1)
        } else {
            format!(
                "Painted {} × {} on track {}",
                stroke.count,
                stroke.name,
                stroke.track + 1
            )
        };
        true
    }

    pub(in crate::ui) fn paint_sample_at_empty_arrangement(&mut self, cx: &mut Context<Self>) {
        let Some((path, name, cached)) = self.selected_paint_sample_info(cx) else {
            self.status_message =
                "Select an audio sample in Explorer before painting on Arrangement".into();
            return;
        };
        let Some(file) = cached else {
            if let Some(path) = path {
                self.paint_sample.pending_stamp = Some((None, 0.0));
                self.ensure_paint_sample_decoded(path, cx);
                self.status_message = format!("Loading {name}…");
            }
            return;
        };
        if let Some(track) = self.resolve_or_create_paint_track(None, &name) {
            self.select_track(track, false, false);
            if self.stamp_audio_at(track, 0.0, self.timeline.active_grid_step(), &file) {
                self.publish_clip_edit();
                self.commit_history_now("Paint sample");
                self.status_message = format!("Painted {name} on track {}", track + 1);
            }
        }
    }

    pub(in crate::ui) fn erase_paint_sample_at(&mut self, position: Point<Pixels>) -> bool {
        if !self
            .timeline
            .activate_audio_clip_at(position, self.ds.track_header_height)
        {
            return false;
        }
        let Some(clip) = self.timeline.active_audio() else {
            return false;
        };
        if clip.props.locked {
            self.status_message = self.tr("clip.locked").into();
            return true;
        }
        let clip_id = clip.id;
        self.timeline.selected_midi.clear();
        self.timeline.selected_audio = vec![clip_id];
        self.delete_active_clip(super::timeline::DragKind::Audio);
        true
    }

    fn selected_paint_sample_info(
        &mut self,
        cx: &mut Context<Self>,
    ) -> Option<(Option<PathBuf>, String, Option<Arc<AudioFile>>)> {
        if let Some(path) = self.explorer.view.read(cx).selected_file()
            && EntryKind::for_file(&path) == EntryKind::Audio
        {
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| "Sample".into());
            let cached = self
                .paint_sample
                .cached
                .as_ref()
                .filter(|(p, _)| p == &path)
                .map(|(_, f)| f.clone())
                .or_else(|| {
                    self.timeline
                        .audio_clips()
                        .find(|clip| clip.file.source_path.as_ref() == Some(&path))
                        .map(|clip| clip.file.clone())
                });
            if let Some(ref file) = cached {
                self.paint_sample.cached = Some((path.clone(), file.clone()));
            }
            return Some((Some(path), name, cached));
        }
        self.timeline.active_audio().map(|clip| {
            (
                clip.file.source_path.clone(),
                clip.name.clone(),
                Some(clip.file.clone()),
            )
        })
    }

    fn ensure_paint_sample_decoded(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if self.paint_sample.decoding.as_ref() == Some(&path) {
            return;
        }
        self.paint_sample.decoding = Some(path.clone());
        let decode = cx.background_spawn(async move {
            let result = AudioFile::decode(&path);
            (path, result)
        });
        self.paint_sample.decode_task = Some(cx.spawn(async move |this, cx| {
            let (path, result) = decode.await;
            let _ = this.update(cx, |this, cx| {
                this.paint_sample.decode_task = None;
                if this.paint_sample.decoding.as_ref() == Some(&path) {
                    this.paint_sample.decoding = None;
                }
                match result {
                    Ok(file) => {
                        let file = Arc::new(file);
                        this.paint_sample.cached = Some((path, file.clone()));
                        if let Some((track_opt, beat)) = this.paint_sample.pending_stamp.take()
                            && this.paint_sample.active
                            && let Some(track) =
                                this.resolve_or_create_paint_track(track_opt, &file.name)
                        {
                            this.select_track(track, false, false);
                            let step = this.timeline.active_grid_step();
                            if this.stamp_audio_at(track, beat, step, &file) {
                                this.publish_clip_edit();
                                this.commit_history_now("Paint sample");
                                this.status_message =
                                    format!("Painted {} on track {}", file.name, track + 1);
                            }
                        }
                        this.sync_paint_preview(cx);
                    }
                    Err(error) => {
                        this.paint_sample.pending_stamp = None;
                        this.status_message = format!("Could not load sample: {error}");
                    }
                }
                cx.notify();
            });
        }));
    }

    fn resolve_or_create_paint_track(
        &mut self,
        track_opt: Option<usize>,
        sample_name: &str,
    ) -> Option<usize> {
        if let Some(track) = track_opt {
            if self.track_accepts_clips(track) {
                return Some(track);
            }
            self.status_message =
                "Selected track is a folder/group — click an audio track or empty space".into();
            return None;
        }
        if self.tracks.len() >= 256 {
            self.status_message = "Arrangement supports up to 256 tracks".into();
            return None;
        }
        self.insert_audio_track_at_end();
        let target = self.tracks.len().checked_sub(1)?;
        let stem = std::path::Path::new(sample_name)
            .file_stem()
            .and_then(|s| s.to_str())
            .filter(|s| !s.is_empty())
            .unwrap_or(sample_name);
        self.tracks[target].name = stem.to_string().into();
        self.track_revision = self.track_revision.wrapping_add(1);
        Some(target)
    }

    fn stamp_audio_at(
        &mut self,
        track: usize,
        beat: f64,
        grid_step: f64,
        file: &Arc<AudioFile>,
    ) -> bool {
        let eps = if grid_step > 0.0 {
            (grid_step * 0.25).clamp(1e-4, 0.05)
        } else {
            1e-4
        };
        let duplicate = self.timeline.audio_clips().any(|clip| {
            clip.track == track
                && (clip.start_beat - beat).abs() < eps
                && (Arc::ptr_eq(&clip.file, file)
                    || (file.source_path.is_some() && clip.file.source_path == file.source_path))
        });
        if duplicate {
            return false;
        }
        let clip: AudioClip = imported_audio_shared(Arc::clone(file), track, beat);
        self.timeline.selected_midi.clear();
        self.timeline.selected_audio = vec![clip.id];
        self.timeline.insert_audio_clip(clip);
        self.timeline.set_edit_beat(beat);
        self.sync_roll_cursor_from_timeline();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::{interpolated_grid_cells, quantize_paint_beat};

    #[test]
    fn quantize_paint_beat_respects_snap_and_free_modes() {
        let approx = |actual: (f64, f64), expected: (f64, f64)| {
            assert!((actual.0 - expected.0).abs() < 1e-9);
            assert!((actual.1 - expected.1).abs() < 1e-9);
        };
        approx(quantize_paint_beat(2.87, 0.5), (2.5, 0.5));
        approx(quantize_paint_beat(1.99, 1.0), (1.0, 1.0));
        approx(quantize_paint_beat(-0.4, 0.25), (0.0, 0.25));
        approx(quantize_paint_beat(3.173, 0.0), (3.173, 0.0));
    }

    #[test]
    fn interpolated_grid_cells_sweeps_forward_and_backward() {
        assert_eq!(interpolated_grid_cells(2, 5), vec![2, 3, 4, 5]);
        assert_eq!(interpolated_grid_cells(5, 2), vec![5, 4, 3, 2]);
        assert_eq!(interpolated_grid_cells(4, 4), vec![4]);
    }
}
