//! Hit testing and continuous edits for dials without an instrument drag session.
use crate::ui::components::slider::{FractionSet, Reset};
use gpui::{
    DispatchPhase, ElementId, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, Pixels, canvas, prelude::*,
};
use std::{cell::Cell, rc::Rc};
#[derive(Clone, Copy)]
struct KnobDragState {
    last_x: Pixels,
    last_y: Pixels,
    fraction: f32,
}

pub(in crate::ui) fn drag_surface(
    state_id: ElementId,
    fraction: f32,
    map_armed: bool,
    on_move: FractionSet,
    reset_dbl: Reset,
) -> impl IntoElement + use<> {
    let clamped = fraction.clamp(0., 1.);
    let on_down = on_move.clone();
    canvas(
        move |bounds, window, cx| {
            let state = window.use_keyed_state(state_id.clone(), cx, |_, _| {
                Rc::new(Cell::new(None::<KnobDragState>))
            });
            let visible = bounds.intersect(&window.content_mask().bounds);
            (visible, state.read(cx).clone())
        },
        move |_bounds, (visible, drag_cell), window, _| {
            let down_cell = drag_cell.clone();
            let on_down = on_down.clone();
            let reset_dbl = reset_dbl.clone();
            window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                if phase != DispatchPhase::Bubble
                    || event.button != MouseButton::Left
                    || !visible.contains(&event.position)
                {
                    return;
                }
                if map_armed {
                    down_cell.set(None);
                    on_down(&clamped, window, cx);
                    return;
                }
                if event.click_count >= 2 {
                    down_cell.set(None);
                    reset_dbl(&(), window, cx);
                    return;
                }
                down_cell.set(Some(KnobDragState {
                    last_x: event.position.x,
                    last_y: event.position.y,
                    fraction: clamped,
                }));
            });

            let move_cell = drag_cell.clone();
            let on_move = on_move.clone();
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                if phase != DispatchPhase::Capture {
                    return;
                }
                let Some(mut session) = move_cell.get() else {
                    return;
                };
                if !event.dragging() {
                    move_cell.set(None);
                    return;
                }
                let dy = f32::from(session.last_y - event.position.y);
                let dx = f32::from(event.position.x - session.last_x) * 0.35;
                session.fraction = (session.fraction
                    + super::drag_delta(dy + dx, event.modifiers.shift))
                .clamp(0., 1.);
                session.last_x = event.position.x;
                session.last_y = event.position.y;
                move_cell.set(Some(session));
                on_move(&session.fraction, window, cx);
            });

            let up_cell = drag_cell;
            window.on_mouse_event(move |event: &MouseUpEvent, phase, _, _| {
                if phase == DispatchPhase::Capture && event.button == MouseButton::Left {
                    up_cell.set(None);
                }
            });
        },
    )
    .absolute()
    .inset_0()
    .size_full()
}
