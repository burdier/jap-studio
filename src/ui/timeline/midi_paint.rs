//! Arrangement rendering of MIDI clips with live playhead pass-through highlights.
use super::{DesignSystem, clip_frame, viewport::Viewport, waveform::paint_clip_control_pill};
use elevate::musical::{clip::MidiClip, pitch::note_name, time::PPQ};
use gpui::{
    App, Bounds, ContentMask, Pixels, TextAlign, TextRun, Window, fill, point, px, rgb, rgba, size,
};

struct MidiPlayheadFlags {
    playing_inside: bool,
    passed_clip: bool,
    playhead: Option<f64>,
}

#[allow(clippy::too_many_arguments)]
pub(super) fn paint_midi(
    clip: &MidiClip,
    selected: bool,
    hover_edge: Option<clip_frame::ClipEdge>,
    playhead: Option<f64>,
    viewport: Viewport,
    bounds: Bounds<Pixels>,
    layout: &crate::ui::track_layout::TrackLayout,
    hilo_names: &[(elevate::musical::track::TrackId, String)],
    design: &DesignSystem,
    window: &mut Window,
    cx: &mut App,
) {
    let width = f64::from(f32::from(bounds.size.width));
    let left = viewport.x_at(clip.start_beat).max(0.0);
    let right = viewport.x_at(clip.end_beat()).min(width);
    if right <= left {
        return;
    }
    let clip_color = design.clip_color(clip.track, clip.props);
    let Some(row) = layout.clip_row(clip.track, clip.id) else {
        return;
    };
    let body_top = bounds.top() + px(row.top);
    let body_height = px((row.height - 3.0).max(12.0));
    let clip_left = bounds.left() + px(left as f32);
    let clip_width = px((right - left) as f32);
    let clip_bounds = Bounds::new(point(clip_left, body_top), size(clip_width, body_height));
    let clip_end = clip.end_beat();
    let flags = MidiPlayheadFlags {
        playing_inside: !clip.props.muted
            && playhead.is_some_and(|beat| beat >= clip.start_beat && beat < clip_end),
        passed_clip: !clip.props.muted && playhead.is_some_and(|beat| beat >= clip_end),
        playhead,
    };

    window.with_content_mask(
        Some(ContentMask {
            bounds: clip_bounds,
        }),
        |window| {
            clip_frame::paint_frame_without_top_border(
                clip_bounds,
                clip_color,
                selected,
                clip.props.muted,
                hover_edge,
                design,
                window,
            );
            paint_playhead_overlay(&flags, left, right, clip_bounds, viewport, design, window);
            let active_pitch = paint_midi_notes(
                clip,
                clip_color,
                &flags,
                left,
                right,
                bounds,
                body_top,
                body_height,
                viewport,
                design,
                window,
            );
            paint_midi_title(
                clip,
                &flags,
                active_pitch,
                clip_bounds,
                hilo_names,
                design,
                window,
                cx,
            );
        },
    );

    paint_clip_control_pill(
        clip_left, body_top, clip_width, clip.props, clip_color, selected, design, window, cx,
    );
}

fn paint_playhead_overlay(
    flags: &MidiPlayheadFlags,
    left: f64,
    right: f64,
    clip_bounds: Bounds<Pixels>,
    viewport: Viewport,
    design: &DesignSystem,
    window: &mut Window,
) {
    if flags.playing_inside
        && let Some(ph) = flags.playhead
    {
        let ph_x = viewport.x_at(ph).clamp(left, right);
        if ph_x > left {
            window.paint_quad(fill(
                Bounds::new(
                    clip_bounds.origin,
                    size(px((ph_x - left) as f32), clip_bounds.size.height),
                ),
                rgba((design.cyan << 8) | 0x16),
            ));
        }
        window.paint_quad(fill(
            Bounds::new(clip_bounds.origin, size(clip_bounds.size.width, px(2.0))),
            rgba((design.cyan << 8) | 0xf0),
        ));
    } else if flags.passed_clip {
        window.paint_quad(fill(
            Bounds::new(clip_bounds.origin, size(clip_bounds.size.width, px(1.5))),
            rgba((design.success << 8) | 0xb0),
        ));
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_midi_notes(
    clip: &MidiClip,
    clip_color: u32,
    flags: &MidiPlayheadFlags,
    left: f64,
    right: f64,
    bounds: Bounds<Pixels>,
    body_top: Pixels,
    body_height: Pixels,
    viewport: Viewport,
    design: &DesignSystem,
    window: &mut Window,
) -> Option<u8> {
    let notes = clip.notes();
    let min_pitch = notes.iter().map(|n| n.pitch).min().unwrap_or(48);
    let max_pitch = notes.iter().map(|n| n.pitch).max().unwrap_or(84);
    let span = f32::from((max_pitch.saturating_sub(min_pitch)).max(12));
    let inner_top = f32::from(body_top) + clip_frame::title_height(design) + 3.0;
    let inner_height = (f32::from(body_height) - (clip_frame::title_height(design) + 5.0)).max(6.0);
    let note_color = if clip.props.muted {
        design.muted
    } else {
        design.clip_ink(clip_color)
    };
    let cycle_beats = clip.cycle_beats();
    let clip_end = clip.end_beat();
    let cycles = if clip.props.looped && cycle_beats > 1e-6 {
        ((clip.duration_beats() / cycle_beats).ceil() as usize).clamp(1, 256)
    } else {
        1
    };
    let mut active_pitch: Option<u8> = None;
    for cycle in 0..cycles {
        let cycle_offset = cycle as f64 * cycle_beats;
        let cycle_end = (clip.start_beat + cycle_offset + cycle_beats).min(clip_end);
        for note in notes {
            let rel_start = note.start.0 as f64 / PPQ as f64 - clip.trim_start;
            if rel_start < 0.0 || rel_start >= cycle_beats {
                continue;
            }
            let start_beat = clip.start_beat + cycle_offset + rel_start;
            let end_beat =
                (start_beat + (note.duration.0 as f64 / PPQ as f64).max(0.05)).min(cycle_end);
            let x0 = viewport.x_at(start_beat).max(left);
            let x1 = viewport.x_at(end_beat).min(right);
            if x1 <= x0 {
                continue;
            }
            let note_muted = clip.props.muted || clip.muted_notes.contains(&note.id);
            let is_active = !note_muted
                && flags.playing_inside
                && flags
                    .playhead
                    .is_some_and(|ph| start_beat <= ph + 1e-6 && ph < end_beat);
            let is_passed =
                !note_muted && !is_active && flags.playhead.is_some_and(|ph| ph >= end_beat);
            if is_active {
                active_pitch = Some(active_pitch.map_or(note.pitch, |p| p.max(note.pitch)));
            }
            let norm = 1.0 - f32::from(note.pitch.saturating_sub(min_pitch)) / span;
            let y = inner_top + norm.clamp(0.0, 1.0) * (inner_height - 4.0);
            let (bar_color, bar_h) = if is_active {
                ((0xffffff << 8) | 0xff, 4.0)
            } else if is_passed {
                ((design.success << 8) | 0xcc, 3.0)
            } else {
                let alpha = if cycle == 0 { 0xff } else { 0xbb };
                ((note_color << 8) | alpha, 3.0)
            };
            if is_active {
                window.paint_quad(
                    fill(
                        Bounds::new(
                            point(bounds.left() + px(x0 as f32) - px(1.0), px(y - 1.5)),
                            size(px(((x1 - x0) as f32).max(2.0) + 2.0), px(6.5)),
                        ),
                        rgba((design.cyan << 8) | 0x88),
                    )
                    .corner_radii(px(2.0)),
                );
            }
            window.paint_quad(
                fill(
                    Bounds::new(
                        point(bounds.left() + px(x0 as f32), px(y)),
                        size(px(((x1 - x0) as f32).max(2.0)), px(bar_h)),
                    ),
                    rgba(bar_color),
                )
                .corner_radii(px(1.5)),
            );
        }
        if cycle > 0 {
            let sx = viewport.x_at(clip.start_beat + cycle_offset);
            if sx >= left && sx <= right {
                window.paint_quad(fill(
                    Bounds::new(
                        point(bounds.left() + px(sx as f32), px(inner_top - 2.0)),
                        size(px(1.2), px(inner_height + 2.0)),
                    ),
                    rgba((design.cyan << 8) | 0x88),
                ));
            }
        }
    }
    active_pitch
}

#[allow(clippy::too_many_arguments)]
fn paint_midi_title(
    clip: &MidiClip,
    flags: &MidiPlayheadFlags,
    active_pitch: Option<u8>,
    clip_bounds: Bounds<Pixels>,
    hilo_names: &[(elevate::musical::track::TrackId, String)],
    design: &DesignSystem,
    window: &mut Window,
    cx: &mut App,
) {
    let mut title = format!("🎹 {} ({})", clip.name, clip.notes().len());
    super::clip_frame::show_take(&mut title, &clip.props, clip.trim_start);
    if let Some(pitch) = active_pitch {
        title.push_str(&format!(" · ● ♪ {}", note_name(pitch)));
    } else if flags.playing_inside {
        title.push_str(" · ● LIVE");
    } else if flags.passed_clip {
        title.push_str(" · ✓");
    }
    if let Some(target) = clip.hilo_target {
        let name = hilo_names
            .iter()
            .find(|(id, _)| *id == target)
            .map_or("Thread", |(_, name)| name.as_str());
        title.push_str(&format!(" → {name}"));
    }
    if clip.props.gain_db.abs() >= 0.1 {
        title.push_str(&format!(" {:+.1}dB", clip.props.gain_db));
    }
    if clip.props.pitch_semitones != 0 {
        title.push_str(&format!(" {:+}st", clip.props.pitch_semitones));
    }
    let title_color = if clip.props.muted {
        design.muted
    } else if active_pitch.is_some() {
        design.cyan
    } else if flags.passed_clip {
        design.success
    } else {
        design.text
    };
    let run = TextRun {
        len: title.len(),
        font: window.text_style().font(),
        color: rgb(title_color).into(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let label =
        window
            .text_system()
            .shape_line(title.into(), px(design.font_size_xs), &[run], None);
    let _ = label.paint(
        point(
            clip_bounds.left()
                + px(
                    if f32::from(clip_bounds.size.width) >= clip_frame::CONTROLS_MIN_WIDTH {
                        clip_frame::TITLE_LEFT
                    } else {
                        6.0
                    },
                ),
            clip_bounds.top() + px(3.0),
        ),
        px(design.font_size_xs + 4.0),
        TextAlign::Left,
        None,
        window,
        cx,
    );
}
