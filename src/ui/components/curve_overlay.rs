//! Reusable 2D canvas for parameterized curves, draggable nodes, and connected stems.
//! Callers provide the curve shape; this component handles axes, painting, and gestures.
pub mod paint;
pub mod shapes;

use crate::ui::DesignSystem;
use gpui::{
    App, Bounds, DispatchPhase, ElementId, InteractiveElement, IntoElement, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, ScrollEvent, SharedString, Styled,
    Window, canvas, div, prelude::*, px, rgb,
};
use std::{cell::Cell, rc::Rc};

#[derive(Clone, Debug)]
pub struct CurvePath {
    pub points: Vec<(f32, f32)>,
    pub color: u32,
    pub stroke_px: f32,
    pub fill_alpha: u8,
}

#[derive(Clone, Debug)]
pub struct CurveAnchor {
    pub x: f32,
    pub y: f32,
    pub stem: bool,
    pub crosshair: bool,
    pub color: u32,
}

#[derive(Clone, Debug, Default)]
pub struct CurveModel {
    pub axes: super::frequency::Axes,
    pub grid_x: Vec<f32>,
    pub grid_y: Vec<f32>,
    pub baseline: Option<f32>,
    /// Normalized `[min, max]` audio peaks (-1..1), drawn mirrored in the background.
    pub wave: Vec<[f32; 2]>,
    /// Leading `0..1` fraction of the waveform that does not play (dimmed).
    pub wave_dim_until: f32,
    pub spectrum: Vec<super::frequency::Trace>,
    pub curves: Vec<CurvePath>,
    pub anchors: Vec<CurveAnchor>,
    pub header: SharedString,
    pub readout: SharedString,
    pub x_labels: Vec<SharedString>,
    pub height_px: f32,
}

#[derive(Clone, Copy, Debug)]
pub enum CurveGesture {
    /// Drag or click of a normalized node `x, y` in `0.0..=1.0`.
    Move {
        x: f32,
        y: f32,
        anchor: Option<usize>,
    },
    /// Scroll wheel over the canvas to adjust the secondary axis or Q/tension.
    Wheel {
        delta: f32,
        fine: bool,
        anchor: Option<usize>,
    },
    /// Double-click to restore the node's default values.
    Reset,
    /// End of gesture (allows preparing resources off the RT thread on release).
    Commit,
}

pub type GestureHandler = Rc<dyn Fn(&CurveGesture, &mut Window, &mut App)>;

#[derive(Clone, Copy)]
struct DragSession {
    anchor: Option<usize>,
    last_pos: Point<Pixels>,
    x: f32,
    y: f32,
}

pub fn interactive_curve_box(
    id: ElementId,
    ds: &DesignSystem,
    model: CurveModel,
    on_gesture: GestureHandler,
) -> impl IntoElement + use<> {
    let element_id = id.clone();
    let border = ds.frame_border();
    // Compact device displays (`height_px <= 96`) and Pre/Post spectrum overlays use a tight
    // 1-line readout bar with gesture hints in the tooltip, preventing 2-line header wrapping.
    let axes_both = matches!(model.axes, super::frequency::Axes::Both);
    let compact = axes_both || (model.height_px > 0.0 && model.height_px <= 96.0);
    let height = if model.height_px > 0.0 {
        if axes_both && model.height_px > 92.0 {
            76.0
        } else {
            model.height_px
        }
    } else if compact {
        76.0
    } else {
        134.0
    };
    let header = model.header.clone();
    let tip = header.clone();
    let show_inline_header = !axes_both && (!compact || header.len() <= 28);
    let readout = model.readout.clone();
    let x_labels = model.x_labels.clone();

    div()
        .id(element_id)
        .flex()
        .flex_col()
        .gap(px(if compact { 2. } else { 4. }))
        .w_full()
        .p(px(if compact { 4. } else { 8. }))
        .when(compact && !tip.is_empty(), |el| {
            el.line_height(px(13.)).tooltip(move |window, cx| {
                gpui::component::tooltip::Tooltip::new(tip.clone()).build(window, cx)
            })
        })
        .rounded(px(ds.radius_sm))
        .bg(rgb(ds.panel_dark))
        .border_1()
        .border_color(rgb(border))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(4.))
                .text_size(px(ds.caption() - if compact { 0.5 } else { 0.0 }))
                .when(show_inline_header, |row| {
                    row.child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_color(rgb(ds.muted))
                            .child(header),
                    )
                })
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .font_family("monospace")
                        .text_color(rgb(ds.focus_ink()))
                        .child(readout),
                ),
        )
        .child(interactive_curve_surface(
            id, ds, model, height, false, on_gesture,
        ))
        .when(!x_labels.is_empty(), |el| {
            el.child(
                div()
                    .flex()
                    .justify_between()
                    .text_size(px(ds.caption() - if compact { 0.5 } else { 0.0 }))
                    .line_height(px(if compact { 11. } else { 14. }))
                    .text_color(rgb(ds.muted))
                    .children(x_labels.into_iter().map(|s| div().child(s))),
            )
        })
}

/// A plot without the header and footer, also used by compact instrument panels.
pub fn interactive_curve_surface(
    id: ElementId,
    ds: &DesignSystem,
    model: CurveModel,
    height: f32,
    shift_wheel_only: bool,
    on_gesture: GestureHandler,
) -> gpui::Div {
    let state_id = id;

    let anchors: Rc<[CurveAnchor]> = model.anchors.clone().into();
    let on_down = on_gesture.clone();
    let on_move = on_gesture.clone();
    let on_up = on_gesture.clone();
    let on_wheel = on_gesture;

    let ds_paint = ds.clone();

    let wheel_anchors = anchors.clone();
    let area = Rc::new(Cell::new(Bounds::<Pixels>::default()));
    let wheel_area = area.clone();
    div()
        .w_full()
        .h(px(height))
        .cursor_pointer()
        .child(
            canvas(
                move |bounds, window, cx| {
                    let state = window.use_keyed_state(state_id.clone(), cx, |_, _| {
                        Rc::new(Cell::new(None::<DragSession>))
                    });
                    area.set(bounds);
                    (
                        bounds.intersect(&window.content_mask().bounds),
                        state.read(cx).clone(),
                    )
                },
                move |bounds, (visible, session_cell), window, cx| {
                    paint::paint_model(bounds, &ds_paint, &model, window, cx);

                    let down_session = session_cell.clone();
                    let down_anchors = anchors.clone();
                    let on_down = on_down.clone();
                    window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                        if phase != DispatchPhase::Bubble
                            || event.button != MouseButton::Left
                            || !visible.contains(&event.position)
                        {
                            return;
                        }
                        if event.click_count >= 2 {
                            down_session.set(None);
                            on_down(&CurveGesture::Reset, window, cx);
                            return;
                        }
                        let (nx, ny) = normalized_point(bounds, event.position);
                        let anchor = nearest_anchor(&down_anchors, bounds, event.position);
                        let (x, y) = if event.modifiers.shift {
                            anchor.map_or((nx, ny), |i| (down_anchors[i].x, down_anchors[i].y))
                        } else {
                            (nx, ny)
                        };
                        down_session.set(Some(DragSession {
                            anchor,
                            last_pos: event.position,
                            x,
                            y,
                        }));
                        on_down(&CurveGesture::Move { x, y, anchor }, window, cx);
                    });

                    let move_session = session_cell.clone();
                    let on_move = on_move.clone();
                    window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                        if phase != DispatchPhase::Capture {
                            return;
                        }
                        let Some(mut session) = move_session.get() else {
                            return;
                        };
                        if !event.dragging() {
                            move_session.set(None);
                            on_move(&CurveGesture::Commit, window, cx);
                            return;
                        }
                        let w = f32::from(bounds.size.width).max(1.0);
                        let h = f32::from(bounds.size.height).max(1.0);
                        if event.modifiers.shift {
                            let dx = f32::from(event.position.x - session.last_pos.x) / w * 0.15;
                            let dy = f32::from(session.last_pos.y - event.position.y) / h * 0.15;
                            session.x = (session.x + dx).clamp(0.0, 1.0);
                            session.y = (session.y + dy).clamp(0.0, 1.0);
                        } else {
                            let (nx, ny) = normalized_point(bounds, event.position);
                            session.x = nx;
                            session.y = ny;
                        }
                        session.last_pos = event.position;
                        move_session.set(Some(session));
                        on_move(
                            &CurveGesture::Move {
                                anchor: session.anchor,
                                x: session.x,
                                y: session.y,
                            },
                            window,
                            cx,
                        );
                    });

                    let up_session = session_cell;
                    let on_up = on_up.clone();
                    window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                        if phase == DispatchPhase::Capture
                            && event.button == MouseButton::Left
                            && up_session.take().is_some()
                        {
                            on_up(&CurveGesture::Commit, window, cx);
                        }
                    });
                },
            )
            .size_full(),
        )
        .on_scroll(move |event: &ScrollEvent, window, cx| {
            if shift_wheel_only && !event.modifiers.shift {
                return;
            }
            let scroll = event.delta.pixel_delta(px(20.));
            if scroll.x.abs() > scroll.y.abs() {
                return;
            }
            let delta = f32::from(scroll.y);
            if delta.abs() <= f32::EPSILON {
                return;
            }
            cx.stop_propagation();
            on_wheel(
                &CurveGesture::Wheel {
                    anchor: nearest_anchor(&wheel_anchors, wheel_area.get(), event.position),
                    delta: delta.signum(),
                    fine: event.modifiers.shift,
                },
                window,
                cx,
            );
        })
}

pub(in crate::ui) fn normalized_point(
    bounds: Bounds<Pixels>,
    position: Point<Pixels>,
) -> (f32, f32) {
    let w = f32::from(bounds.size.width).max(1.0);
    let h = f32::from(bounds.size.height).max(1.0);
    let nx = (f32::from(position.x - bounds.left()) / w).clamp(0.0, 1.0);
    let ny = (1.0 - f32::from(position.y - bounds.top()) / h).clamp(0.0, 1.0);
    (nx, ny)
}

// Distance in screen pixels avoids bias toward one axis in wide rack panels.
fn nearest_anchor(
    anchors: &[CurveAnchor],
    bounds: Bounds<Pixels>,
    position: Point<Pixels>,
) -> Option<usize> {
    let (x, y) = normalized_point(bounds, position);
    let dist = |a: &CurveAnchor| {
        ((a.x - x) * f32::from(bounds.size.width)).powi(2)
            + ((a.y - y) * f32::from(bounds.size.height)).powi(2)
    };
    anchors
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| dist(a).total_cmp(&dist(b)))
        .map(|(i, _)| i)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nearest_node_uses_screen_distance_and_flipped_y() {
        let bounds = Bounds::new(
            gpui::point(px(20.), px(40.)),
            gpui::size(px(400.), px(100.)),
        );
        let node = |x, y| CurveAnchor {
            x,
            y,
            crosshair: false,
            stem: false,
            color: 0,
        };
        let anchors = [node(0.35, 0.8), node(0.5, 0.5), node(0.35, 0.1)];
        // Pointer at (0.45,0.8) is 40 px from the first node and 36 from the second.
        assert_eq!(
            nearest_anchor(&anchors, bounds, gpui::point(px(200.), px(60.))),
            Some(1)
        );
        assert_eq!(
            nearest_anchor(&anchors, bounds, gpui::point(px(160.), px(130.))),
            Some(2)
        );
        assert_eq!(nearest_anchor(&[], bounds, bounds.origin), None);
    }
}
