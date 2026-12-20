//! External file drop preview shadow. Does not load files or modify clips/cursor.
use super::{DesignSystem, Timeline, viewport::Viewport};
use elevate::explorer::EntryKind;
use gpui::{
    App, Bounds, ContentMask, Pixels, TextAlign, TextRun, Window, fill, point, px, rgb, rgba, size,
};
use std::path::PathBuf;

#[derive(Clone)]
pub(crate) struct ImportPreview {
    label: String,
}

impl Timeline {
    pub(crate) fn preview_import(&mut self, paths: &[PathBuf]) {
        self.import_preview = match paths {
            [path] => {
                let kind = match EntryKind::for_file(path) {
                    EntryKind::Midi => "MIDI",
                    EntryKind::LilyPond => "LilyPond",
                    EntryKind::Audio => "Audio",
                    _ => {
                        self.import_preview = None;
                        return;
                    }
                };
                Some(ImportPreview {
                    label: format!(
                        "{kind} · {}",
                        path.file_name().unwrap_or_default().to_string_lossy()
                    ),
                })
            }
            paths
                if paths.len() > 1
                    && paths
                        .iter()
                        .all(|path| EntryKind::for_file(path) == EntryKind::Audio) =>
            {
                Some(ImportPreview {
                    label: format!("{} audio files · new tracks", paths.len()),
                })
            }
            _ => None,
        };
    }
}

#[cfg(test)]
fn target(
    viewport: Viewport,
    bounds: Bounds<Pixels>,
    position: gpui::Point<Pixels>,
    height: f32,
    count: usize,
) -> Option<(usize, f64)> {
    if height <= 0.0 || !bounds.contains(&position) {
        return None;
    }
    let track = (f32::from(position.y - bounds.top()) / height).floor() as usize;
    let beat = viewport
        .beat_at(f64::from(f32::from(position.x - bounds.left())))
        .max(0.0);
    (track < count).then_some((track, beat))
}

impl ImportPreview {
    pub(super) fn paint(
        &self,
        viewport: Viewport,
        bounds: Bounds<Pixels>,
        layout: &crate::ui::track_layout::TrackLayout,
        beats_per_bar: f64,
        design: &DesignSystem,
        window: &mut Window,
        cx: &mut App,
    ) {
        let position = window.mouse_position();
        // The canvas spans all tracks; only the visible scrolled area is accepted.
        if !window.content_mask().bounds.contains(&position) {
            return;
        }
        if !bounds.contains(&position) {
            return;
        }
        let local_y = f32::from(position.y - bounds.top());
        let (color, row_top, row_height) = match layout.at_y(local_y) {
            Some(row) => (design.track_color(row.track), row.top, row.height),
            None => (
                design.accent,
                layout
                    .height
                    .min((f32::from(bounds.size.height) - 36.0).max(0.0)),
                36.0,
            ),
        };
        let beat = viewport
            .beat_at(f64::from(f32::from(position.x - bounds.left())))
            .max(0.0);
        // One-bar entry marker, not an estimate of file duration.
        let text = format!("{} · drop here", self.label);
        paint_ghost_box(
            viewport,
            bounds,
            row_top,
            row_height,
            color,
            beat,
            beats_per_bar,
            &text,
            design,
            window,
            cx,
        );
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn paint_sample_ghost(
    preview: &crate::ui::paint_sample::PaintPreview,
    viewport: Viewport,
    bounds: Bounds<Pixels>,
    layout: &crate::ui::track_layout::TrackLayout,
    grid_step: f64,
    design: &DesignSystem,
    window: &mut Window,
    cx: &mut App,
) {
    let position = window.mouse_position();
    if !window.content_mask().bounds.contains(&position) || !bounds.contains(&position) {
        return;
    }
    let local_y = f32::from(position.y - bounds.top());
    let (color, row_top, row_height) = match layout.at_y(local_y) {
        Some(row) => (design.track_color(row.track), row.top, row.height),
        None => (
            design.orange,
            layout
                .height
                .min((f32::from(bounds.size.height) - 36.0).max(0.0)),
            36.0,
        ),
    };
    let raw_beat = viewport
        .beat_at(f64::from(f32::from(position.x - bounds.left())))
        .max(0.0);
    let step = if preview.bypass_snap { 0.0 } else { grid_step };
    let (beat, _) = crate::ui::paint_sample::quantize_paint_beat(raw_beat, step);
    let width_beats = preview
        .duration_beats
        .unwrap_or_else(|| if step > 0.0 { step } else { 1.0 })
        .max(0.0625);
    let text = format!("✎ {}", preview.label);
    paint_ghost_box(
        viewport,
        bounds,
        row_top,
        row_height,
        color,
        beat,
        width_beats,
        &text,
        design,
        window,
        cx,
    );
}

#[allow(clippy::too_many_arguments)]
fn paint_ghost_box(
    viewport: Viewport,
    bounds: Bounds<Pixels>,
    row_top: f32,
    row_height: f32,
    color: u32,
    beat: f64,
    width_beats: f64,
    text: &str,
    design: &DesignSystem,
    window: &mut Window,
    cx: &mut App,
) {
    let x = bounds.left() + px(viewport.x_at(beat) as f32);
    let y = bounds.top() + px(row_top + 4.0);
    let rect = Bounds::new(
        point(x, y),
        size(
            px((viewport.pixels_per_beat * width_beats).max(8.0) as f32),
            px((row_height - 8.0).max(1.0)),
        ),
    );
    window.paint_quad(fill(rect, rgba((color << 8) | 0x34)));
    window.paint_quad(fill(
        Bounds::new(rect.origin, size(px(2.0), rect.size.height)),
        rgb(color),
    ));
    for offset in (0..f32::from(rect.size.width) as usize).step_by(10) {
        for edge_y in [rect.top(), rect.bottom() - px(1.0)] {
            window.paint_quad(fill(
                Bounds::new(point(x + px(offset as f32), edge_y), size(px(5.0), px(1.0))),
                rgba((color << 8) | 0xbb),
            ));
        }
    }
    let run = TextRun {
        len: text.len(),
        font: window.text_style().font(),
        color: rgb(design.text).into(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let line = window.text_system().shape_line(
        text.to_owned().into(),
        px(design.font_size_xs),
        &[run],
        None,
    );
    window.with_content_mask(Some(ContentMask { bounds: rect }), |window| {
        let _ = line.paint(
            point(x + px(6.0), y + px(4.0)),
            px(design.font_size_xs + 5.0),
            TextAlign::Left,
            None,
            window,
            cx,
        );
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::timeline::TimelineArea;

    #[test]
    fn preview_and_drop_agree_after_zoom_and_vertical_scroll_without_moving_cursor() {
        let mut timeline = Timeline::new(64.0);
        timeline.viewport.first_beat = 12.5;
        timeline.edit_beat = 3.0;
        let bounds = Bounds::new(point(px(220.0), px(-80.0)), size(px(800.0), px(576.0)));
        timeline.lanes_bounds.set(bounds);
        let position = point(px(353.0), px(90.0));
        let (track, beat) = target(timeline.viewport, bounds, position, 72.0, 8).unwrap();
        timeline.preview_import(&[PathBuf::from("take.MID")]);
        assert!(timeline.import_preview.is_some());
        assert_eq!(timeline.edit_beat(), 3.0);
        assert_eq!(
            timeline.place_cursor(position, TimelineArea::Lanes, 72.0, 8),
            Some(track)
        );
        assert_eq!(timeline.edit_beat(), beat);
        assert_eq!(track, 2);
        assert!(
            target(
                timeline.viewport,
                bounds,
                point(px(100.0), px(90.0)),
                72.0,
                8
            )
            .is_none()
        );
        timeline.preview_import(&[PathBuf::from("take.WAV")]);
        assert!(timeline.import_preview.is_some());
        timeline.preview_import(&[PathBuf::from("take.txt")]);
        assert!(timeline.import_preview.is_none());
        timeline.preview_import(&[PathBuf::from("one.mid"), PathBuf::from("two.wav")]);
        assert!(timeline.import_preview.is_none());
        timeline.preview_import(&[PathBuf::from("one.wav"), PathBuf::from("two.FLAC")]);
        assert!(
            timeline
                .import_preview
                .as_ref()
                .is_some_and(|preview| preview.label == "2 audio files · new tracks")
        );
    }
}
