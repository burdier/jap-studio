//! GPU-native rotary knob for TCP headers and instruments.
//! Arcs are rendered with continuous vector geometry: no dotted trails.
mod gesture;
use crate::ui::{DesignSystem, design::blend_color};
pub(in crate::ui) use gesture::drag_surface;
use gpui::{
    Bounds, Div, FontWeight, IntoElement, PathBuilder, SharedString, canvas, div, fill, point,
    prelude::*, px, rgb, rgba, size,
};

const START_ANGLE_DEG: f32 = 135.0;
const END_ANGLE_DEG: f32 = 405.0;

#[derive(Clone, Copy)]
pub(in crate::ui) struct KnobSpec {
    pub fraction: f32,
    pub bipolar: bool,
    pub color: u32,
    pub diameter: f32,
}

#[derive(Clone, Copy)]
pub(in crate::ui) struct ModKnobArc {
    pub start_fraction: f32,
    pub end_fraction: f32,
    pub color: u32,
}

/// All continuous dials use a full turn over 160 logical pixels.
pub(in crate::ui) fn drag_delta(pixels: f32, fine: bool) -> f32 {
    pixels / if fine { 1600. } else { 160. }
}

pub(in crate::ui) fn wheel_step(fine: bool) -> f32 {
    if fine { 0.01 } else { 0.04 }
}

pub(in crate::ui) fn frame(ds: &DesignSystem, width: f32) -> Div {
    let hover = blend_color(ds.panel, ds.text, 6);
    div()
        .w(px(width))
        .min_w_0()
        .flex_shrink_0()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(1.5))
        .py(px(2.))
        .px(px(2.))
        .rounded(px(ds.radius_sm))
        .border_1()
        .border_color(rgba(0))
        .cursor(gpui::CursorStyle::ResizeUpDown)
        .hover(move |s| s.bg(rgb(hover)))
}

pub(in crate::ui) fn label(ds: &DesignSystem, text: impl Into<SharedString>) -> Div {
    div()
        .w_full()
        .truncate()
        .text_center()
        .font_weight(FontWeight::MEDIUM)
        .text_size(px(ds.caption()))
        .line_height(px(ds.caption() + 2.))
        .text_color(rgb(ds.muted))
        .child(text.into())
}

pub(in crate::ui) fn readout(ds: &DesignSystem, text: impl Into<SharedString>, color: u32) -> Div {
    div()
        .w_full()
        .truncate()
        .text_center()
        .font_family("monospace")
        .text_size(px(ds.caption() - 0.5))
        .line_height(px(ds.caption() + 2.))
        .text_color(rgb(blend_color(
            color,
            ds.text,
            if ds.is_dark() { 24 } else { 38 },
        )))
        .child(text.into())
}

pub(in crate::ui) fn labeled_knob(
    ds: &DesignSystem,
    width: f32,
    title: impl Into<SharedString>,
    value: impl Into<SharedString>,
    spec: KnobSpec,
    mods: &[ModKnobArc],
) -> Div {
    frame(ds, width)
        .child(label(ds, title))
        .child(rotary_knob_with_mods(ds, spec, mods))
        .child(readout(ds, value, spec.color))
}

pub(in crate::ui) fn rotary_knob(ds: &DesignSystem, spec: KnobSpec) -> impl IntoElement + use<> {
    rotary_knob_with_mods(ds, spec, &[])
}

pub(in crate::ui) fn rotary_knob_with_mods(
    ds: &DesignSystem,
    spec: KnobSpec,
    mods: &[ModKnobArc],
) -> impl IntoElement + use<> {
    let track = blend_color(ds.panel_dark, ds.text, 20);
    let cap = blend_color(ds.panel, ds.text, 8);
    let needle = ds.text;
    let fraction = spec.fraction.clamp(0.0, 1.0);
    let diameter = spec.diameter.max(14.0);
    let mod_arcs: Vec<ModKnobArc> = mods.iter().copied().take(4).collect();
    canvas(
        move |_, _, _| (),
        move |bounds, (), window, _| {
            let cx = bounds.left() + bounds.size.width * 0.5;
            let cy = bounds.top() + bounds.size.height * 0.5;
            let r =
                (f32::from(bounds.size.width).min(f32::from(bounds.size.height)) * 0.5).max(7.0);
            let has_mods = !mod_arcs.is_empty();
            let track_r = if has_mods { r - 3.3 } else { r - 1.8 };
            let track_w = track_w(r);
            let body_r = (track_r - 2.6).max(4.4);
            let cap_r = (body_r - 0.9).max(3.2);

            let needle_angle = angle_deg(fraction);
            let (active_from, active_to) = active_range(fraction, spec.bipolar);

            // 1. Outer track: smooth continuous stroke.
            stroke_arc(
                window,
                cx,
                cy,
                track_r,
                START_ANGLE_DEG,
                END_ANGLE_DEG,
                track_w,
                rgb(track),
            );

            // 1b. Vital-style modulation depth arcs on outer halo track.
            for arc in &mod_arcs {
                let lo = arc.start_fraction.min(arc.end_fraction).clamp(0.0, 1.0);
                let hi = arc.start_fraction.max(arc.end_fraction).clamp(0.0, 1.0);
                if hi - lo > 0.005 {
                    let mod_r = (r - 1.1).max(track_r + 1.2);
                    stroke_arc(
                        window,
                        cx,
                        cy,
                        mod_r,
                        angle_deg(lo),
                        angle_deg(hi),
                        2.5,
                        rgba((arc.color << 8) | 0x36),
                    );
                    stroke_arc(
                        window,
                        cx,
                        cy,
                        mod_r,
                        angle_deg(lo),
                        angle_deg(hi),
                        1.5,
                        rgba((arc.color << 8) | 0xf0),
                    );
                    dot(
                        window,
                        point_at(cx, cy, mod_r, angle_deg(arc.end_fraction.clamp(0.0, 1.0))),
                        1.5,
                        rgb(arc.color),
                    );
                }
            }

            // 2. Active arc with subtle glow; the cap dot marks the exact value.
            if active_to - active_from > f32::EPSILON {
                stroke_arc(
                    window,
                    cx,
                    cy,
                    track_r,
                    angle_deg(active_from),
                    angle_deg(active_to),
                    track_w * 1.8,
                    rgba((spec.color << 8) | 0x1d),
                );
                stroke_arc(
                    window,
                    cx,
                    cy,
                    track_r,
                    angle_deg(active_from),
                    angle_deg(active_to),
                    track_w,
                    rgba((spec.color << 8) | 0xe4),
                );
            }
            dot(
                window,
                point_at(cx, cy, track_r, needle_angle),
                track_w * 0.48,
                rgba((spec.color << 8) | 0xf2),
            );

            // Matte face and a single high-contrast pointer at every density.
            dot(window, point(cx, cy), body_r, rgb(track));
            dot(window, point(cx, cy), cap_r, rgb(cap));
            stroke_line(
                window,
                point_at(cx, cy, cap_r * 0.18, needle_angle),
                point_at(cx, cy, cap_r * 0.92, needle_angle),
                (track_w * 0.65).max(1.3),
                rgb(needle),
            );
        },
    )
    .w(px(diameter))
    .h(px(diameter))
}

/// Minimum legible stroke width proportional to knob size.
fn track_w(r: f32) -> f32 {
    (r * 0.2).clamp(2.1, 2.75)
}

fn angle_deg(value: f32) -> f32 {
    START_ANGLE_DEG + value * (END_ANGLE_DEG - START_ANGLE_DEG)
}

/// Visible arc range: continuous for volume and center-zero for pan.
fn active_range(value: f32, bipolar: bool) -> (f32, f32) {
    if bipolar {
        (value.min(0.5), value.max(0.5))
    } else {
        (0.0, value)
    }
}

fn point_at(
    cx: gpui::Pixels,
    cy: gpui::Pixels,
    radius: f32,
    angle_deg: f32,
) -> gpui::Point<gpui::Pixels> {
    let rad = angle_deg.to_radians();
    point(cx + px(rad.cos() * radius), cy + px(rad.sin() * radius))
}

fn dot(
    window: &mut gpui::Window,
    center: gpui::Point<gpui::Pixels>,
    radius: f32,
    color: impl Into<gpui::Background>,
) {
    window.paint_quad(
        fill(
            Bounds::new(
                point(center.x - px(radius), center.y - px(radius)),
                size(px(radius * 2.0), px(radius * 2.0)),
            ),
            color,
        )
        .corner_radii(px(radius)),
    );
}

/// Draws the arc as continuous vector geometry in 90° segments.
fn stroke_arc(
    window: &mut gpui::Window,
    cx: gpui::Pixels,
    cy: gpui::Pixels,
    radius: f32,
    start_deg: f32,
    end_deg: f32,
    width: f32,
    color: impl Into<gpui::Background>,
) {
    if end_deg <= start_deg {
        return;
    }
    let mut builder = PathBuilder::stroke(px(width));
    let mut cursor = start_deg;
    builder.move_to(point_at(cx, cy, radius, cursor));
    while end_deg > cursor {
        let next = (cursor + 90.0).min(end_deg);
        builder.arc_to(
            point(px(radius), px(radius)),
            px(0.0),
            false,
            true,
            point_at(cx, cy, radius, next),
        );
        cursor = next;
    }
    if let Ok(path) = builder.build() {
        window.paint_path(path, color);
    }
}

fn stroke_line(
    window: &mut gpui::Window,
    origin: gpui::Point<gpui::Pixels>,
    end: gpui::Point<gpui::Pixels>,
    width: f32,
    color: impl Into<gpui::Background>,
) {
    let mut builder = PathBuilder::stroke(px(width));
    builder.move_to(origin);
    builder.line_to(end);
    if let Ok(path) = builder.build() {
        window.paint_path(path, color);
    }
}
