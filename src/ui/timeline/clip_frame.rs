//! Shared frame and header for audio and MIDI clips.
use super::DesignSystem;
use gpui::{Bounds, Pixels, Window, fill, point, px, rgb, rgba, size};

pub(super) const CONTROL_LEFT: f32 = 4.0;
pub(super) const CONTROL_TOP: f32 = 0.0;
pub(super) const CONTROL_WIDTH: f32 = CONTROL_SLOT * 3.0 + 4.0;
pub(super) const TITLE_LEFT: f32 = CONTROL_LEFT + CONTROL_WIDTH + 6.0;
pub(super) const CONTROL_HEIGHT: f32 = 15.0;
pub(super) const CONTROL_SLOT: f32 = 22.0;
pub(super) const CONTROLS_MIN_WIDTH: f32 = 130.0;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ClipEdge {
    Left,
    Right,
}

/// Keep the pass visible when the clip is deselected or its name is truncated.
pub(super) fn show_take(title: &mut String, props: &elevate::musical::clip::ClipProps, trim: f64) {
    if let Some(stack) = props.takes {
        let current = stack.index(trim);
        if current < stack.count() {
            title.insert_str(0, &format!("↻ {}/{} · ", current + 1, stack.count()));
        }
    }
}

/// Height of the title bar strip inside the clip.
pub(super) fn title_height(design: &DesignSystem) -> f32 {
    (design.font_size_xs + 8.0).max(21.0)
}

fn tint(color: u32, alpha: u32) -> gpui::Rgba {
    rgba((color << 8) | alpha)
}

/// Shared tinted body, two-pixel identity stripe and trim handles.
pub(super) fn paint_frame_without_top_border(
    clip: Bounds<Pixels>,
    color: u32,
    selected: bool,
    muted: bool,
    hover_edge: Option<ClipEdge>,
    design: &DesignSystem,
    window: &mut Window,
) {
    let accent = if muted { design.muted } else { color };
    let frame = if selected {
        2.0
    } else {
        design.clip_border.clamp(0.75, 1.0)
    };
    let side_width = px(frame);
    let inner = Bounds::new(
        point(clip.left() + side_width, clip.top() + side_width),
        size(
            (clip.size.width - side_width * 2.).max(px(1.)),
            (clip.size.height - side_width * 2.).max(px(1.)),
        ),
    );
    let title_h = title_height(design).min(f32::from(inner.size.height) - 1.0);
    let body = if muted {
        design.panel_dark
    } else {
        crate::ui::design::blend_color(design.arrangement_surface(), color, design.clip_tint)
    };
    let body = if selected {
        crate::ui::design::blend_color(body, design.focus_ink(), 14)
    } else {
        body
    };
    let outline = if selected { design.focus_ink() } else { body };
    window.paint_quad(fill(clip, rgb(outline)).corner_radii(px(design.radius_md)));
    window.paint_quad(fill(inner, rgb(body)).corner_radii(px(design.radius_sm)));
    window.paint_quad(fill(
        Bounds::new(inner.origin, size(inner.size.width, px(2.))),
        rgb(if selected { outline } else { accent }),
    ));
    if selected && inner.size.width > px(2.) && title_h > 3. {
        window.paint_quad(fill(
            Bounds::new(
                point(inner.left(), inner.top() + px(2.)),
                size(inner.size.width, px(title_h - 2.)),
            ),
            tint(outline, 0x28),
        ));
    }
    // Vertical handles at both ends to indicate trimming without boxing the clip in.
    let grip_h = (f32::from(inner.size.height) - title_h - 3.0)
        .max(2.0)
        .min((f32::from(inner.size.height) * 0.34).max(5.0));
    let grip_top = inner.top() + px(title_h + 2.0);
    for x in [inner.left() + px(1.0), inner.right() - px(2.0)] {
        window.paint_quad(
            fill(
                Bounds::new(point(x, grip_top), size(px(1.0), px(grip_h))),
                tint(accent, if selected { 0xff } else { 0xc0 }),
            )
            .corner_radii(px(0.5)),
        );
    }
    if let Some(edge) = hover_edge.filter(|_| !muted) {
        let x = match edge {
            ClipEdge::Left => inner.left() + px(1.0),
            ClipEdge::Right => inner.right() - px(5.0),
        };
        let height = (f32::from(inner.bottom() - grip_top) - 1.0).max(1.0);
        window.paint_quad(fill(
            Bounds::new(point(x, grip_top), size(px(4.0), px(height))),
            tint(accent, 0x30),
        ));
        window.paint_quad(fill(
            Bounds::new(point(x + px(1.0), grip_top), size(px(1.0), px(height))),
            tint(accent, 0xf0),
        ));
    }
}
