//! Piano roll keyboard, grid, and ruler.
use crate::ui::{
    DesignSystem,
    components::bar_grid,
    piano_roll::geometry::{Grid, KEYBOARD_WIDTH},
    time_grid::musical,
};
use elevate::musical::{keyboard::is_black, pitch::note_name, scale::PitchScale};
use gpui::{App, Bounds, Pixels, TextAlign, TextRun, Window, fill, point, px, rgb, rgba, size};

pub(in crate::ui::views) fn paint_rows(
    grid: &Grid,
    ds: &DesignSystem,
    highlight: bool,
    show_scale_keyboard: bool,
    scale: PitchScale,
    live_keys: &[bool; 128],
    playing_pitches: Option<&[bool; 128]>,
    window: &mut Window,
    cx: &mut App,
) {
    // Both the clip and pattern canvases already clear the grid to panel_dark.
    let (natural, accidental) = if ds.sevenpitch() {
        (ds.panel, ds.text)
    } else {
        (ds.text, ds.panel_dark)
    };
    let keys_left = grid.all.left() + px(8.0);
    let keys_width = KEYBOARD_WIDTH - 14.0;
    rectangle(
        window,
        keys_left,
        grid.notes.top(),
        keys_width,
        f32::from(grid.notes.size.height),
        (natural << 8) | 0xff,
    );
    for pitch in 0..=127 {
        let y = grid.y(pitch);
        if y + px(grid.row_height) <= grid.notes.top() || y >= grid.notes.bottom() {
            continue;
        }
        let black = is_black(pitch);
        if !black {
            rectangle(
                window,
                grid.notes.left(),
                y,
                f32::from(grid.notes.size.width),
                grid.row_height,
                (ds.panel << 8) | 0xff,
            );
        }
        if highlight && scale.contains(pitch) {
            rectangle(
                window,
                grid.notes.left(),
                y,
                f32::from(grid.notes.size.width),
                grid.row_height,
                (ds.accent << 8) | 0x0b,
            );
        }
        rectangle(
            window,
            grid.notes.left(),
            y,
            f32::from(grid.notes.size.width),
            0.5,
            (ds.grid << 8) | 0x3c,
        );
        if black {
            window.paint_quad(
                fill(
                    Bounds::new(
                        point(keys_left, y + px(0.6)),
                        size(px(keys_width * 0.57), px((grid.row_height - 1.2).max(1.0))),
                    ),
                    rgb(accidental),
                )
                .corner_radii(px(1.0)),
            );
        } else {
            rectangle(
                window,
                keys_left,
                y,
                keys_width,
                0.6,
                (ds.muted << 8) | 0x90,
            );
            if (grid.row_height >= ds.font_size_xs || pitch % 12 == 0)
                && !(live_keys[usize::from(pitch)] && grid.row_height >= ds.font_size_xs - 1.0)
            {
                label(
                    window,
                    cx,
                    &note_name(pitch),
                    point(
                        keys_left + px(keys_width - 22.0),
                        y + px((grid.row_height - ds.font_size_xs).max(0.0) / 2.0),
                    ),
                    accidental,
                    ds.font_size_xs - 1.0,
                );
            }
        }
        if show_scale_keyboard && scale.contains(pitch) {
            rectangle(
                window,
                keys_left,
                y,
                keys_width * if black { 0.57 } else { 1.0 },
                grid.row_height,
                (ds.accent << 8) | 0x38,
            );
        }
        if playing_pitches.is_some_and(|pitches| pitches[usize::from(pitch)]) {
            let key_w = keys_width * if black { 0.57 } else { 1.0 };
            rectangle(
                window,
                keys_left,
                y,
                key_w,
                grid.row_height,
                (ds.success << 8) | 0xee,
            );
            rectangle(
                window,
                keys_left + px((key_w - 2.5).max(0.0)),
                y,
                2.5,
                grid.row_height,
                (0xffffff << 8) | 0xf0,
            );
            rectangle(
                window,
                grid.notes.left(),
                y,
                f32::from(grid.notes.size.width),
                grid.row_height,
                (ds.success << 8) | 0x1e,
            );
        }
        if live_keys[usize::from(pitch)] {
            rectangle(
                window,
                keys_left,
                y,
                keys_width * if black { 0.57 } else { 1.0 },
                grid.row_height,
                (ds.cyan << 8) | 0xdd,
            );
            rectangle(
                window,
                grid.notes.left(),
                y,
                f32::from(grid.notes.size.width),
                grid.row_height,
                (ds.cyan << 8) | 0x26,
            );
            if grid.row_height >= ds.font_size_xs - 1.0 {
                label(
                    window,
                    cx,
                    &note_name(pitch),
                    point(
                        keys_left + px(4.),
                        y + px((grid.row_height - ds.font_size_xs).max(0.) * 0.5),
                    ),
                    ds.panel_dark,
                    ds.font_size_xs - 1.0,
                );
            }
        }
    }
    rectangle(
        window,
        grid.all.left(),
        grid.notes.bottom() + px(1.0),
        f32::from(grid.all.size.width),
        1.0,
        (ds.accent << 8) | 0xb0,
    );
}

pub(in crate::ui::views) fn paint_time(
    grid: &Grid,
    ds: &DesignSystem,
    beats: f64,
    meter: elevate::musical::time::Meter,
    resolution: elevate::musical::grid::NoteGrid,
    window: &mut Window,
    cx: &mut App,
) {
    let bar_length = meter.beats_per_bar();
    let width = f64::from(f32::from(grid.notes.size.width)).min(grid.axis().x_at(beats).max(0.0));
    let time_bounds = Bounds::new(
        point(grid.notes.left(), grid.all.top()),
        size(px(width as f32), grid.all.size.height - px(10.0)),
    );
    if bar_length * grid.axis().pixels_per_beat >= 8.0 {
        bar_grid::paint_bands(
            time_bounds,
            grid.axis(),
            bar_length,
            (ds.text << 8) | 0x18,
            window,
        );
    }
    let marks = musical::marks(
        grid.axis(),
        meter,
        width,
        f64::from(ds.font_size_xs),
        Some(resolution),
    );
    let ruler = Bounds::new(
        time_bounds.origin,
        size(time_bounds.size.width, grid.notes.top() - grid.all.top()),
    );
    for (origin, line) in bar_grid::ruler_labels(ruler, grid.axis(), &marks, ds, window) {
        let _ = line.paint(origin, ruler.size.height, TextAlign::Left, None, window, cx);
    }
    for mark in marks {
        let x = grid.notes.left() + px(grid.axis().x_at(mark.beat).round() as f32);
        let (thickness, tick_height, color) = bar_grid::mark_style(mark.kind, ds);
        rectangle(
            window,
            x,
            grid.notes.top(),
            thickness,
            f32::from(time_bounds.bottom() - grid.notes.top()),
            color,
        );
        rectangle(
            window,
            x,
            grid.notes.top() - px(tick_height),
            thickness,
            tick_height,
            color,
        );
    }
    if grid.velocity.size.height > px(0.0) {
        for fraction in [0.25, 0.5, 0.75] {
            rectangle(
                window,
                grid.notes.left(),
                grid.velocity.bottom() - grid.velocity.size.height * fraction,
                f32::from(grid.notes.size.width),
                0.5,
                (ds.grid << 8) | 0x50,
            );
        }
    }
}

pub(in crate::ui::views) fn rectangle(
    window: &mut Window,
    x: Pixels,
    y: Pixels,
    width: f32,
    height: f32,
    color: u32,
) {
    window.paint_quad(fill(
        Bounds::new(point(x, y), size(px(width.max(0.0)), px(height.max(0.0)))),
        rgba(color),
    ));
}

/// A horizontal stroke or flat fill does not need a multisampled path pass.
/// Split off the partially covered edge pixels in device space so fractional
/// zoom, display scale and subpixel note positions retain antialiasing.
pub(super) fn flat_rect(
    window: &mut Window,
    left: Pixels,
    right: Pixels,
    top: Pixels,
    bottom: Pixels,
    color: u32,
) {
    if right <= left || bottom <= top {
        return;
    }
    let scale = window.scale_factor();
    let edges = |start: Pixels, end: Pixels| {
        let a = f32::from(start) * scale;
        let b = f32::from(end) * scale;
        let first = a.ceil().min(b);
        [a, first, b.floor().max(first), b]
    };
    let xs = edges(left, right);
    let ys = edges(top, bottom);
    let base = rgba(color);
    for x in xs.windows(2).filter(|x| x[1] > x[0]) {
        for y in ys.windows(2).filter(|y| y[1] > y[0]) {
            let origin = point(px(x[0].floor() / scale), px(y[0].floor() / scale));
            let end = point(px(x[1].ceil() / scale), px(y[1].ceil() / scale));
            let mut tint = base;
            tint.a *= (x[1] - x[0]).min(1.) * (y[1] - y[0]).min(1.);
            window.paint_quad(fill(Bounds::from_corners(origin, end), tint));
        }
    }
}

pub(in crate::ui::views) fn label(
    window: &mut Window,
    cx: &mut App,
    text: &str,
    origin: gpui::Point<Pixels>,
    color: u32,
    font_size: f32,
) {
    let run = TextRun {
        len: text.len(),
        font: window.text_style().font(),
        color: rgb(color).into(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let line =
        window
            .text_system()
            .shape_line(text.to_string().into(), px(font_size), &[run], None);
    if let Err(error) = line.paint(
        origin,
        px(font_size + 2.0),
        TextAlign::Left,
        None,
        window,
        cx,
    ) {
        eprintln!("Could not draw a piano roll label: {error}");
    }
}
