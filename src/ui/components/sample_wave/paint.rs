//! 2D painting of audio peaks, active Start..End window, Loop region, and slice markers.
use super::SampleWaveModel;
use crate::ui::DesignSystem;
use gpui::{Bounds, PathBuilder, Pixels, Window, fill, point, px, rgb, rgba, size};

pub(super) fn paint_wave_surface(
    bounds: Bounds<Pixels>,
    ds: &DesignSystem,
    model: &SampleWaveModel,
    window: &mut Window,
) {
    let w = f32::from(bounds.size.width).max(1.0);
    let h = f32::from(bounds.size.height).max(1.0);
    let x_at = |nx: f32| bounds.left() + px(nx.clamp(0.0, 1.0) * w);
    let border = ds.frame_border();

    // Subtle quarter-beat vertical grid + center zero line.
    for q in [0.25_f32, 0.5, 0.75] {
        window.paint_quad(fill(
            Bounds::new(
                point(x_at(q), bounds.top()),
                size(px(1.0), bounds.size.height),
            ),
            rgba((border << 8) | 0x45),
        ));
    }
    window.paint_quad(fill(
        Bounds::new(
            point(bounds.left(), bounds.top() + px(h * 0.5)),
            size(bounds.size.width, px(1.0)),
        ),
        rgba((ds.muted << 8) | 0x3a),
    ));

    // Sibling slice dividers behind the waveform.
    for slice in &model.slices {
        let sx = x_at(slice.start);
        let sw = (x_at(slice.end) - sx).max(px(1.0));
        if slice.active {
            window.paint_quad(fill(
                Bounds::new(point(sx, bounds.top()), size(sw, px(3.0))),
                rgba((model.accent << 8) | 0xd8),
            ));
        } else if slice.start > 0.002 {
            window.paint_quad(fill(
                Bounds::new(point(sx, bounds.top()), size(px(1.0), bounds.size.height)),
                rgba((ds.muted << 8) | 0x55),
            ));
        }
    }

    // Mirrored audio peaks.
    if model.wave.len() >= 2 {
        let mid_y = h * 0.5;
        let amp = h * 0.44;
        let last = (model.wave.len() - 1) as f32;
        let mut poly = PathBuilder::fill();
        for (i, &[_, hi]) in model.wave.iter().enumerate() {
            let x = bounds.left() + px((i as f32 / last) * w);
            let y = bounds.top() + px(mid_y - hi.clamp(0.0, 1.0) * amp);
            if i == 0 {
                poly.move_to(point(x, y));
            } else {
                poly.line_to(point(x, y));
            }
        }
        for (i, &[lo, _]) in model.wave.iter().enumerate().rev() {
            let x = bounds.left() + px((i as f32 / last) * w);
            let y = bounds.top() + px(mid_y - lo.clamp(-1.0, 0.0) * amp);
            poly.line_to(point(x, y));
        }
        poly.close();
        if let Ok(path) = poly.build() {
            let color = if model.accent != 0 {
                model.accent
            } else {
                ds.accent
            };
            window.paint_path(path, rgba((color << 8) | 0xa8));
        }
    }

    let start = model.start.clamp(0.0, 1.0);
    let end = model.end.clamp(start, 1.0);
    let sx = x_at(start);
    let ex = x_at(end);

    // Dim non-playing regions outside Start..End.
    if start > 0.001 {
        window.paint_quad(fill(
            Bounds::new(bounds.origin, size(sx - bounds.left(), bounds.size.height)),
            rgba((ds.bg << 8) | 0xc2),
        ));
    }
    if end < 0.999 {
        window.paint_quad(fill(
            Bounds::new(
                point(ex, bounds.top()),
                size(bounds.right() - ex, bounds.size.height),
            ),
            rgba((ds.bg << 8) | 0xc2),
        ));
    }

    // Active Start..End top accent rail.
    let accent = if model.accent != 0 {
        model.accent
    } else {
        ds.accent
    };
    let active_w = (ex - sx).max(px(1.0));
    window.paint_quad(fill(
        Bounds::new(point(sx, bounds.top()), size(active_w, px(2.0))),
        rgba((accent << 8) | 0xe6),
    ));

    // Loop region band + bottom-flag handles (LS / LE).
    if model.loop_active {
        let ls = model.loop_start.clamp(start, end);
        let le = model.loop_end.clamp(ls, end);
        let lsx = x_at(ls);
        let lex = x_at(le);
        let lw = (lex - lsx).max(px(1.0));
        let lcolor = if model.loop_color != 0 {
            model.loop_color
        } else {
            ds.cyan
        };
        window.paint_quad(fill(
            Bounds::new(point(lsx, bounds.top()), size(lw, bounds.size.height)),
            rgba((lcolor << 8) | 0x34),
        ));
        window.paint_quad(fill(
            Bounds::new(point(lsx, bounds.bottom() - px(2.0)), size(lw, px(2.0))),
            rgb(lcolor),
        ));
        window.paint_quad(fill(
            Bounds::new(point(lsx, bounds.top()), size(px(2.0), bounds.size.height)),
            rgb(lcolor),
        ));
        window.paint_quad(fill(
            Bounds::new(
                point(lsx, bounds.bottom() - px(10.0)),
                size(px(8.0), px(10.0)),
            ),
            rgb(lcolor),
        ));
        let lex_line = (lex - px(2.0)).max(bounds.left());
        window.paint_quad(fill(
            Bounds::new(
                point(lex_line, bounds.top()),
                size(px(2.0), bounds.size.height),
            ),
            rgb(lcolor),
        ));
        window.paint_quad(fill(
            Bounds::new(
                point(
                    (lex - px(8.0)).max(bounds.left()),
                    bounds.bottom() - px(10.0),
                ),
                size(px(8.0), px(10.0)),
            ),
            rgb(lcolor),
        ));
    }

    // Start handle line + top-right flag; End handle highlighted in orange when Reverse is active.
    let start_color = if model.reverse { ds.muted } else { accent };
    let end_color = if model.reverse { ds.orange } else { accent };
    window.paint_quad(fill(
        Bounds::new(point(sx, bounds.top()), size(px(2.0), bounds.size.height)),
        rgb(start_color),
    ));
    window.paint_quad(fill(
        Bounds::new(point(sx, bounds.top()), size(px(9.0), px(10.0))),
        rgb(start_color),
    ));
    let ex_line = (ex - px(2.0)).max(bounds.left());
    window.paint_quad(fill(
        Bounds::new(
            point(ex_line, bounds.top()),
            size(px(2.0), bounds.size.height),
        ),
        rgb(end_color),
    ));
    window.paint_quad(fill(
        Bounds::new(
            point((ex - px(9.0)).max(bounds.left()), bounds.top()),
            size(px(9.0), px(10.0)),
        ),
        rgb(end_color),
    ));
}
