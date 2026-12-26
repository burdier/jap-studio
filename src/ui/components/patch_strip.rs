//! Compact permutation patch. Moving either end swaps two assignments atomically.
//! Keep the transient drag in the window, leaving project history for the drop.
use crate::ui::{DesignSystem, design::blend_color};
use gpui::{
    App, Bounds, DispatchPhase, ElementId, HitboxBehavior, IntoElement, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, PathBuilder, Pixels, Point, Window, canvas, fill,
    point, prelude::*, px, rgb, size,
};
use std::{cell::Cell, rc::Rc};

type XY = (f32, f32);
#[derive(Clone, Copy)]
struct Drag {
    left: bool,
    lane: usize,
    point: XY,
}

pub(in crate::ui) type PatchCallback = Rc<dyn Fn(&[usize; 3], &mut Window, &mut App)>;

fn swap(mut order: [usize; 3], source: usize, dest: usize) -> [usize; 3] {
    if let Some(other) = order.iter().position(|&x| x == dest) {
        order.swap(source, other);
    }
    order
}

pub(in crate::ui) fn patch_strip(
    ds: &DesignSystem,
    id: ElementId,
    order: [usize; 3],
    colors: [u32; 3],
    width: f32,
    pitch: f32,
    set: PatchCallback,
) -> impl IntoElement + use<> {
    let rim = ds.frame_border();
    let well = ds.panel_dark;
    canvas(
        move |bounds, w, cx| {
            let state = w.use_keyed_state(id, cx, |_, _| Rc::new(Cell::new(None::<Drag>)));
            (
                w.insert_hitbox(bounds, HitboxBehavior::Normal),
                state.read(cx).clone(),
            )
        },
        move |bounds, (hit, state), w, _| {
            let at = move |x: f32, y: f32| bounds.origin + point(px(x), px(y));
            let local = move |p: Point<Pixels>| {
                let d = p - bounds.origin;
                (f32::from(d.x), f32::from(d.y))
            };
            let cy = move |i: usize| (i as f32 + 0.5) * pitch;
            let socket = move |(x, y): XY| {
                let i = (y / pitch) as usize;
                let left = x < width * 0.5;
                let dist = (x - if left { 8. } else { width - 8. }).hypot(y - cy(i));
                (i < 3 && dist < 16.).then_some((left, i))
            };
            let source = move |left: bool, row: usize| {
                if left {
                    row
                } else {
                    order.iter().position(|&a| a == row).unwrap_or(0)
                }
            };
            for i in 0..3 {
                let mut a = (8., cy(i));
                let mut b = (width - 8., cy(order[i]));
                for (x, y) in [a, b] {
                    for (d, color) in [(13., rim), (10., colors[i]), (7., well)] {
                        w.paint_quad(
                            fill(
                                Bounds::new(at(x - d / 2., y - d / 2.), size(px(d), px(d))),
                                rgb(color),
                            )
                            .corner_radii(px(d / 2.)),
                        );
                    }
                }
                if let Some(drag) = state.get().filter(|d| d.lane == i) {
                    if drag.left {
                        a = drag.point;
                    } else {
                        b = drag.point;
                    }
                }
                let sag = if (b.1 - a.1).abs() < pitch / 2. {
                    12.
                } else {
                    5.
                };
                for (thickness, ink, dy) in [
                    (5.8, blend_color(colors[i], well, 72), 1.1),
                    (4., colors[i], 0.),
                    (0.9, blend_color(colors[i], 0xffffff, 55), -0.9),
                ] {
                    let mut path = PathBuilder::stroke(px(thickness));
                    path.move_to(at(a.0, a.1 + dy));
                    path.cubic_bezier_to(
                        at(b.0, b.1 + dy),
                        at(a.0 + 23., a.1 + sag + dy),
                        at(b.0 - 23., b.1 + sag + dy),
                    );
                    if let Ok(path) = path.build() {
                        w.paint_path(path, rgb(ink));
                    }
                }
            }
            if state.get().is_some() {
                w.set_window_cursor_style(gpui::CursorStyle::ClosedHand);
            } else {
                w.set_cursor_style(gpui::CursorStyle::OpenHand, &hit);
            }
            // The painted wire itself is a handle too. Sample the same cubic as
            // the painter. At a crossing prefer the last wire painted.
            let pick = move |point: XY| {
                if let Some((side, row)) = socket(point) {
                    return Some((side, source(side, row)));
                }
                let mut best = 8.;
                let mut found = None;
                for (i, &end) in order.iter().enumerate() {
                    let sag = if end == i { 12. } else { 5. };
                    for j in 0..=24 {
                        let t = j as f32 / 24.;
                        let u = 1. - t;
                        let x = 8. * u.powi(3)
                            + 93. * u * u * t
                            + 3. * (width - 31.) * u * t * t
                            + (width - 8.) * t.powi(3);
                        let y =
                            cy(i) + (cy(end) - cy(i)) * t * t * (3. - 2. * t) + 3. * sag * u * t;
                        let d = (x - point.0).hypot(y - point.1);
                        if d <= best {
                            found = Some((t < 0.5, i));
                            best = d;
                        }
                    }
                }
                found
            };
            let down = state.clone();
            let area = hit.clone();
            let reset = set.clone();
            w.on_mouse_event(move |e: &MouseDownEvent, phase, w, cx| {
                if phase != DispatchPhase::Bubble
                    || e.button != MouseButton::Left
                    || !area.is_hovered(w)
                {
                    return;
                }
                let point = local(e.position);
                if e.click_count == 2 {
                    down.set(None);
                    reset(&[0, 1, 2], w, cx);
                } else if let Some((left, lane)) = pick(point) {
                    down.set(Some(Drag { left, lane, point }));
                    w.refresh();
                }
                cx.stop_propagation();
            });
            let motion = state.clone();
            w.on_mouse_event(move |e: &MouseMoveEvent, phase, w, cx| {
                if phase == DispatchPhase::Capture
                    && let Some(mut drag) = motion.get()
                {
                    let (x, y) = local(e.position);
                    drag.point = (x.clamp(0., width), y.clamp(0., 3. * pitch));
                    motion.set(e.dragging().then_some(drag));
                    w.refresh();
                    cx.stop_propagation();
                }
            });
            w.on_mouse_event(move |e: &MouseUpEvent, phase, w, cx| {
                if phase != DispatchPhase::Capture || e.button != MouseButton::Left {
                    return;
                }
                if let Some(drag) = state.take() {
                    if hit.is_hovered_at(e.position, w)
                        && let Some((side, row)) = socket(local(e.position))
                    {
                        let next = swap(order, drag.lane, order[source(side, row)]);
                        if next != order {
                            set(&next, w, cx);
                        }
                    }
                    w.refresh();
                    cx.stop_propagation();
                }
            });
        },
    )
    .w(px(width))
    .h(px(3. * pitch))
    .flex_shrink_0()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lab_drive_swap_preserves_all_connections_and_is_reversible() {
        for order in [[0, 1, 2], [2, 0, 1], [2, 1, 0]] {
            for lane in 0..3 {
                for dest in 0..3 {
                    let next = swap(order, lane, dest);
                    assert_eq!(next[lane], dest);
                    assert_eq!(swap(next, lane, order[lane]), order);
                }
            }
        }
    }
}
