//! Note frame: thin stroke, subtle GPU drop shadow, and resize handle.
use super::grid_background::rectangle;
use crate::ui::DesignSystem;
use gpui::{Bounds, BoxShadow, Pixels, Window, fill, px, rgb, rgba};

#[cfg(feature = "p2p")]
pub(super) fn paint_peer(
    grid: &crate::ui::piano_roll::geometry::Grid,
    note: crate::collaboration::live::NotePresence,
    alias: &str,
    ds: &DesignSystem,
    window: &mut Window,
    cx: &mut gpui::App,
) {
    use elevate::musical::time::Tick;
    use gpui::{ContentMask, TextAlign, TextRun, point, size};
    let bounds = grid.note_bounds(Tick(note.start), Tick(note.duration), note.pitch);
    if bounds.right() <= grid.notes.left()
        || bounds.left() >= grid.notes.right()
        || bounds.bottom() <= grid.notes.top()
        || bounds.top() >= grid.notes.bottom()
    {
        return;
    }
    window.with_content_mask(Some(ContentMask { bounds: grid.notes }), |window| {
        window.paint_quad(
            fill(bounds, rgba((ds.cyan << 8) | 0x68))
                .corner_radii(px(1.5))
                .border_widths(px(1.5))
                .border_color(rgb(ds.cyan)),
        );
        let run = TextRun {
            len: alias.len(),
            font: window.text_style().font(),
            color: rgb(ds.panel_dark).into(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let line = window.text_system().shape_line(
            alias.to_owned().into(),
            px(ds.font_size_xs),
            &[run],
            None,
        );
        let height = px(ds.font_size_xs + 5.0);
        let width = (line.width + px(8.0)).min(grid.notes.size.width);
        let x = bounds
            .left()
            .clamp(grid.notes.left(), grid.notes.right() - width);
        let y = if bounds.top() - height >= grid.notes.top() {
            bounds.top() - height
        } else {
            bounds.bottom()
        };
        window.paint_quad(
            fill(Bounds::new(point(x, y), size(width, height)), rgb(ds.cyan)).corner_radii(px(2.0)),
        );
        let _ = line.paint(
            point(x + px(4.0), y),
            height,
            TextAlign::Left,
            None,
            window,
            cx,
        );
    });
}

#[derive(Clone, Copy)]
pub(in crate::ui::views) struct NoteFrameStyle {
    pub color: u32,
    pub velocity: u8,
    pub selected: bool,
    pub muted: bool,
    pub hovered: bool,
    pub resize_edge: bool,
    pub has_expression: bool,
    pub playing: bool,
}

fn mix_rgb(a: u32, b: u32, t: f32) -> u32 {
    let t = t.clamp(0.0, 1.0);
    let blend = |shift: u32| -> u32 {
        let ca = ((a >> shift) & 0xff) as f32;
        let cb = ((b >> shift) & 0xff) as f32;
        (ca + (cb - ca) * t).round().clamp(0.0, 255.0) as u32
    };
    (blend(16) << 16) | (blend(8) << 8) | blend(0)
}

pub(in crate::ui::views) fn note_body_color(style: NoteFrameStyle, ds: &DesignSystem) -> u32 {
    if style.muted {
        return mix_rgb(ds.panel_dark, ds.muted, 0.45);
    }
    let vel = f32::from(style.velocity.clamp(1, 127)) / 127.0;
    let base = mix_rgb(ds.panel_dark, style.color, 0.42 + 0.58 * vel);
    if style.playing && ds.sevenpitch() {
        ds.orange
    } else if style.playing {
        mix_rgb(mix_rgb(base, ds.cyan, 0.42), 0xffffff, 0.34)
    } else if style.selected {
        mix_rgb(base, ds.text, 0.32)
    } else if style.hovered {
        mix_rgb(base, ds.text, 0.14)
    } else {
        base
    }
}

pub(in crate::ui::views) fn paint(
    bounds: Bounds<Pixels>,
    style: NoteFrameStyle,
    ds: &DesignSystem,
    window: &mut Window,
) {
    let radius = px(2.0);
    let width = f32::from(bounds.size.width);
    let height = f32::from(bounds.size.height);
    let vel = f32::from(style.velocity.clamp(1, 127)) / 127.0;
    let body = note_body_color(style, ds);

    if !style.muted && !ds.sevenpitch() {
        let shadow_color = if style.playing {
            rgba((ds.cyan << 8) | 0x98)
        } else {
            let shadow_alpha = if style.selected {
                0x5c
            } else if style.hovered {
                0x48
            } else {
                0x36
            };
            rgba(shadow_alpha)
        };
        let blur = if style.playing {
            7.0
        } else if style.selected {
            4.5
        } else {
            3.0
        };
        window.paint_drop_shadows(
            bounds,
            radius.into(),
            &[BoxShadow::new(
                px(0.0),
                px(if style.playing { 0.0 } else { 1.5 }),
                shadow_color.into(),
            )
            .blur_radius(px(blur))],
        );
    }

    let border_color = if style.playing && !style.muted {
        rgba((0xffffff << 8) | 0xf4)
    } else if style.selected {
        rgba((ds.text << 8) | 0xee)
    } else if style.hovered {
        rgba((ds.text << 8) | 0xa8)
    } else if style.muted {
        rgba((ds.muted << 8) | 0x60)
    } else {
        rgba((ds.panel_dark << 8) | 0xc8)
    };
    let border_w = if style.playing && !style.muted {
        1.8
    } else if style.selected {
        1.4
    } else {
        0.8
    };
    let body_rgba = if style.muted {
        rgba((body << 8) | 0x98)
    } else {
        rgb(body).into()
    };

    window.paint_quad(
        fill(bounds, body_rgba)
            .corner_radii(radius)
            .border_widths(px(border_w))
            .border_color(border_color),
    );

    if style.muted {
        if width >= 8.0 && height >= 4.0 {
            rectangle(
                window,
                bounds.left() + px(2.0),
                bounds.top() + px((height * 0.5).floor()),
                (width - 4.0).max(0.0),
                1.0,
                (ds.text << 8) | 0x45,
            );
        }
    } else {
        // Top highlight bevel and bottom shadow to give each note physical depth.
        if !ds.sevenpitch() && width >= 4.0 && height >= 5.0 {
            rectangle(
                window,
                bounds.left() + px(1.0),
                bounds.top() + px(border_w),
                (width - 2.0).max(0.0),
                1.0,
                (0xffffff << 8) | if style.selected { 0x64 } else { 0x36 },
            );
            rectangle(
                window,
                bounds.left() + px(1.0),
                bounds.bottom() - px(border_w + 1.2),
                (width - 2.0).max(0.0),
                1.2,
                0x0000003e,
            );
        }

        // Left attack edge to distinguish exact note starts in chords or rapid passages.
        if width >= 5.0 && height >= 4.0 {
            let cap_color = if style.playing {
                0xffffff
            } else {
                mix_rgb(style.color, ds.text, 0.45)
            };
            let cap_w: f32 = if style.playing { 3.0 } else { 2.0 };
            rectangle(
                window,
                bounds.left() + px(border_w),
                bounds.top() + px(border_w),
                cap_w.min((width - border_w * 2.0).max(0.0)),
                (height - border_w * 2.0).max(0.0),
                (cap_color << 8) | if style.playing { 0xf5 } else { 0xd0 },
            );
        }

        // Internal velocity indicator along the bottom of the note.
        if width >= 8.0 && height >= 7.0 {
            let meter_w = ((width - 4.0) * vel).max(2.0);
            let meter_color = mix_rgb(style.color, ds.text, 0.55);
            rectangle(
                window,
                bounds.left() + px(2.0),
                bounds.bottom() - px(border_w + 2.2),
                meter_w,
                1.5,
                (meter_color << 8) | 0x98,
            );
        }

        // Subtle dot when the note has custom expression (pan, probability, MPE, pitch).
        if style.has_expression && width >= 14.0 && height >= 7.0 {
            let dot = px(3.0);
            let dot_x = bounds.right() - px(if style.resize_edge { 9.0 } else { 5.5 });
            let dot_y = bounds.top() + px(2.5);
            window.paint_quad(
                fill(
                    Bounds::new(gpui::point(dot_x, dot_y), gpui::size(dot, dot)),
                    rgb(ds.cyan),
                )
                .corner_radii(dot * 0.5),
            );
        }
    }

    if !style.hovered && !style.resize_edge {
        return;
    }
    let handle = width.min(7.0);
    rectangle(
        window,
        bounds.right() - px(handle),
        bounds.top() + px(0.7),
        (handle - 0.7).max(0.0),
        (height - 1.4).max(0.0),
        (ds.text << 8) | if style.resize_edge { 0x38 } else { 0x18 },
    );
    if style.resize_edge && width >= 6.0 && height >= 6.0 {
        let grip_h = (height - 4.0).max(1.0);
        rectangle(
            window,
            bounds.right() - px(2.2),
            bounds.top() + px(2.0),
            1.0,
            grip_h,
            (ds.text << 8) | 0xd8,
        );
        if width >= 10.0 {
            rectangle(
                window,
                bounds.right() - px(4.4),
                bounds.top() + px(2.0),
                1.0,
                grip_h,
                (ds.text << 8) | 0x90,
            );
        }
    }
}
