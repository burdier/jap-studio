//! Compact rotary FX knob with vertical drag (Shift: fine), wheel, reset, map intercept, and modulation arcs.
use crate::ui::{
    DesignSystem,
    components::{
        knob::{KnobSpec, ModKnobArc, rotary_knob_with_mods},
        slider::{FractionSet, Reset},
    },
};
use gpui::{
    App, DispatchPhase, ElementId, FontWeight, IntoElement, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, Pixels, ScrollEvent, SharedString, Window, canvas, div,
    prelude::*, px, rgb, rgba,
};
use std::{cell::Cell, rc::Rc};

const MAP_AMBER: u32 = 0xf59e0b;

#[derive(Clone, Copy)]
struct KnobDragState {
    last_x: Pixels,
    last_y: Pixels,
    fraction: f32,
}

pub(in crate::ui) struct FxKnobConfig<'a> {
    pub id: ElementId,
    pub label: SharedString,
    pub value_text: String,
    pub fraction: f32,
    pub bipolar: bool,
    pub color: u32,
    pub width: f32,
    pub diameter: f32,
    pub map_armed: bool,
    pub mods: &'a [ModKnobArc],
}

pub(in crate::ui) fn fx_knob(
    ds: &DesignSystem,
    cfg: FxKnobConfig<'_>,
    on_set: FractionSet,
    on_reset: Reset,
) -> impl IntoElement + use<> {
    let clamped = cfg.fraction.clamp(0.0, 1.0);
    let accent = if cfg.map_armed { MAP_AMBER } else { cfg.color };
    let knob_id = cfg.id.clone();
    let state_id = ElementId::from((cfg.id, "drag"));

    let on_down = on_set.clone();
    let on_move = on_set.clone();
    let on_wheel = on_set;
    let reset_dbl = on_reset.clone();
    let reset_lbl = on_reset;
    let map_armed = cfg.map_armed;

    let label_el = div()
        .w_full()
        .text_center()
        .truncate()
        .text_size(px(9.0))
        .font_weight(FontWeight::MEDIUM)
        .text_color(rgb(if map_armed { MAP_AMBER } else { ds.muted }))
        .cursor_pointer()
        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
            if !map_armed {
                reset_lbl(&(), window, cx);
                cx.stop_propagation();
            }
        })
        .child(cfg.label);

    let dial = div()
        .relative()
        .w(px(cfg.diameter))
        .h(px(cfg.diameter))
        .flex()
        .items_center()
        .justify_center()
        .child(rotary_knob_with_mods(
            ds,
            KnobSpec {
                fraction: clamped,
                bipolar: cfg.bipolar,
                color: accent,
                diameter: cfg.diameter,
            },
            cfg.mods,
        ))
        .child(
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
                        let sens = if event.modifiers.shift {
                            1.0 / 600.0
                        } else {
                            1.0 / 135.0
                        };
                        session.fraction = (session.fraction + (dy + dx) * sens).clamp(0.0, 1.0);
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
            .size_full(),
        );

    let readout_el = div()
        .w_full()
        .text_center()
        .truncate()
        .font_family("monospace")
        .text_size(px(8.5))
        .text_color(rgb(if map_armed { MAP_AMBER } else { accent }))
        .child(cfg.value_text);

    div()
        .id(knob_id)
        .w(px(cfg.width))
        .flex_shrink_0()
        .py(px(2.5))
        .px(px(2.0))
        .rounded(px(ds.radius_sm))
        .flex()
        .flex_col()
        .items_center()
        .gap(px(1.5))
        .border_1()
        .border_color(rgba(if map_armed {
            (MAP_AMBER << 8) | 0xaa
        } else {
            0x00000000
        }))
        .when(map_armed, |el| el.bg(rgba((MAP_AMBER << 8) | 0x16)))
        .when(!map_armed, |el| {
            el.hover(|s| s.bg(rgba((ds.panel << 8) | 0x99)))
        })
        .cursor(if map_armed {
            gpui::CursorStyle::PointingHand
        } else {
            gpui::CursorStyle::ResizeUpDown
        })
        .on_scroll(
            move |event: &ScrollEvent, window: &mut Window, cx: &mut App| {
                let scroll = event.delta.pixel_delta(px(20.0));
                let delta = f32::from(scroll.y);
                if delta == 0.0 {
                    return;
                }
                let step = if event.modifiers.shift { 0.01 } else { 0.04 };
                let next = (clamped + delta.signum() * step).clamp(0.0, 1.0);
                on_wheel(&next, window, cx);
                cx.stop_propagation();
            },
        )
        .child(label_el)
        .child(dial)
        .child(readout_el)
}
