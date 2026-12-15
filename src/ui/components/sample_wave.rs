//! Interactive sample waveform with draggable Start/End, Loop window, and slice markers.
//! Pure UI component: receives a `SampleWaveModel` and emits `SampleWaveGesture` callbacks.
mod paint;

use crate::ui::DesignSystem;
use gpui::{
    App, DispatchPhase, ElementId, InteractiveElement, IntoElement, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, SharedString, Styled, Window, canvas, div, prelude::*, px, rgb,
};
use std::{cell::Cell, rc::Rc};

const MIN_SPAN: f32 = 0.005;

#[derive(Clone, Debug)]
pub struct SampleSliceMarker {
    pub start: f32,
    pub end: f32,
    pub label: SharedString,
    pub active: bool,
    pub index: usize,
}

#[derive(Clone, Debug, Default)]
pub struct SampleWaveModel {
    /// Normalized `[min, max]` audio peaks (-1..1).
    pub wave: Vec<[f32; 2]>,
    /// Active playback window in `0.0..=1.0`.
    pub start: f32,
    pub end: f32,
    /// Loop window inside `start..=end` (shown when `loop_active` is true).
    pub loop_active: bool,
    pub loop_start: f32,
    pub loop_end: f32,
    pub reverse: bool,
    /// Optional sibling slice markers sharing the same audio source.
    pub slices: Vec<SampleSliceMarker>,
    pub accent: u32,
    pub loop_color: u32,
    pub header: SharedString,
    pub readout: SharedString,
    pub empty_label: SharedString,
    pub hint: SharedString,
    pub height_px: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SampleWaveGesture {
    SetStart(f32),
    SetEnd(f32),
    SetLoopStart(f32),
    SetLoopEnd(f32),
    MoveLoopWindow { start: f32, end: f32 },
    SelectSlice(usize),
    ResetRange,
}

pub type SampleWaveHandler = Rc<dyn Fn(&SampleWaveGesture, &mut Window, &mut App)>;

#[derive(Clone, Copy, Debug, PartialEq)]
enum DragTarget {
    Start,
    End,
    LoopStart,
    LoopEnd,
    LoopBody {
        orig_start: f32,
        orig_end: f32,
        anchor_nx: f32,
    },
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum HitResult {
    Drag(DragTarget),
    Slice(usize),
}

#[derive(Clone, Copy)]
struct DragSession {
    target: DragTarget,
    last_nx: f32,
    value: f32,
    window_start: f32,
    window_end: f32,
    bounds_start: f32,
    bounds_end: f32,
}

pub fn sample_wave_box(
    id: ElementId,
    ds: &DesignSystem,
    model: SampleWaveModel,
    on_gesture: SampleWaveHandler,
) -> impl IntoElement + use<> {
    let height = if model.height_px > 0.0 {
        model.height_px
    } else {
        132.0
    };
    let border = ds.frame_border();
    let header = model.header.clone();
    let readout = model.readout.clone();
    let empty_label = model.empty_label.clone();
    let hint = model.hint.clone();
    let has_wave = !model.wave.is_empty();
    let state_id = id.clone();
    let ds_paint = ds.clone();
    let model_paint = model.clone();
    let model_down = Rc::new(model);

    let on_down = on_gesture.clone();
    let on_move = on_gesture;

    div()
        .id(id)
        .flex()
        .flex_col()
        .gap(px(4.0))
        .w_full()
        .p(px(8.0))
        .bg(rgb(ds.panel_dark))
        .border_1()
        .border_color(rgb(border))
        .rounded(px(4.0))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .text_size(px(ds.caption()))
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_color(rgb(ds.muted))
                        .child(header),
                )
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .font_family("monospace")
                        .text_color(rgb(ds.focus_ink()))
                        .child(readout),
                ),
        )
        .child(
            div()
                .relative()
                .w_full()
                .h(px(height))
                .cursor_pointer()
                .bg(rgb(ds.bg))
                .border_1()
                .border_color(rgb(border))
                .rounded(px(2.0))
                .overflow_hidden()
                .child(
                    canvas(
                        move |bounds, window, cx| {
                            let state = window.use_keyed_state(state_id.clone(), cx, |_, _| {
                                Rc::new(Cell::new(None::<DragSession>))
                            });
                            (
                                bounds.intersect(&window.content_mask().bounds),
                                state.read(cx).clone(),
                            )
                        },
                        move |bounds, (visible, session_cell), window, _cx| {
                            paint::paint_wave_surface(bounds, &ds_paint, &model_paint, window);

                            let down_session = session_cell.clone();
                            let down_model = model_down.clone();
                            let on_down = on_down.clone();
                            window.on_mouse_event(
                                move |event: &MouseDownEvent, phase, window, cx| {
                                    if phase != DispatchPhase::Bubble
                                        || event.button != MouseButton::Left
                                        || !visible.contains(&event.position)
                                    {
                                        return;
                                    }
                                    if event.click_count >= 2 {
                                        down_session.set(None);
                                        on_down(&SampleWaveGesture::ResetRange, window, cx);
                                        return;
                                    }
                                    let width = f32::from(bounds.size.width).max(1.0);
                                    let nx = ((f32::from(event.position.x - bounds.left()))
                                        / width)
                                        .clamp(0.0, 1.0);
                                    let Some(hit) = hit_test(nx, width, &down_model) else {
                                        return;
                                    };
                                    match hit {
                                        HitResult::Slice(idx) => {
                                            down_session.set(None);
                                            on_down(
                                                &SampleWaveGesture::SelectSlice(idx),
                                                window,
                                                cx,
                                            );
                                        }
                                        HitResult::Drag(target) => {
                                            let value = match target {
                                                DragTarget::Start => {
                                                    if event.modifiers.shift {
                                                        down_model.start
                                                    } else {
                                                        nx.min(down_model.end - MIN_SPAN)
                                                            .clamp(0.0, 1.0)
                                                    }
                                                }
                                                DragTarget::End => {
                                                    if event.modifiers.shift {
                                                        down_model.end
                                                    } else {
                                                        nx.max(down_model.start + MIN_SPAN)
                                                            .clamp(0.0, 1.0)
                                                    }
                                                }
                                                DragTarget::LoopStart => {
                                                    if event.modifiers.shift {
                                                        down_model.loop_start
                                                    } else {
                                                        nx.clamp(
                                                            down_model.start,
                                                            (down_model.loop_end - MIN_SPAN)
                                                                .max(down_model.start),
                                                        )
                                                    }
                                                }
                                                DragTarget::LoopEnd => {
                                                    if event.modifiers.shift {
                                                        down_model.loop_end
                                                    } else {
                                                        nx.clamp(
                                                            (down_model.loop_start + MIN_SPAN)
                                                                .min(down_model.end),
                                                            down_model.end,
                                                        )
                                                    }
                                                }
                                                DragTarget::LoopBody { .. } => nx,
                                            };
                                            down_session.set(Some(DragSession {
                                                target,
                                                last_nx: nx,
                                                value,
                                                window_start: down_model.loop_start,
                                                window_end: down_model.loop_end,
                                                bounds_start: down_model.start,
                                                bounds_end: down_model.end,
                                            }));
                                            if !event.modifiers.shift {
                                                emit_target_gesture(
                                                    target,
                                                    value,
                                                    down_model.loop_start,
                                                    down_model.loop_end,
                                                    &on_down,
                                                    window,
                                                    cx,
                                                );
                                            }
                                        }
                                    }
                                },
                            );

                            let move_session = session_cell.clone();
                            let on_move = on_move.clone();
                            window.on_mouse_event(
                                move |event: &MouseMoveEvent, phase, window, cx| {
                                    if phase != DispatchPhase::Bubble {
                                        return;
                                    }
                                    let Some(mut sess) = move_session.get() else {
                                        return;
                                    };
                                    let width = f32::from(bounds.size.width).max(1.0);
                                    let nx = ((f32::from(event.position.x - bounds.left()))
                                        / width)
                                        .clamp(0.0, 1.0);
                                    let scale = if event.modifiers.shift { 0.2 } else { 1.0 };
                                    let delta = (nx - sess.last_nx) * scale;
                                    sess.last_nx = nx;

                                    match sess.target {
                                        DragTarget::Start => {
                                            sess.value = if event.modifiers.shift {
                                                (sess.value + delta).clamp(
                                                    0.0,
                                                    (sess.bounds_end - MIN_SPAN).max(0.0),
                                                )
                                            } else {
                                                nx.clamp(0.0, (sess.bounds_end - MIN_SPAN).max(0.0))
                                            };
                                            move_session.set(Some(sess));
                                            on_move(
                                                &SampleWaveGesture::SetStart(sess.value),
                                                window,
                                                cx,
                                            );
                                        }
                                        DragTarget::End => {
                                            sess.value = if event.modifiers.shift {
                                                (sess.value + delta).clamp(
                                                    (sess.bounds_start + MIN_SPAN).min(1.0),
                                                    1.0,
                                                )
                                            } else {
                                                nx.clamp(
                                                    (sess.bounds_start + MIN_SPAN).min(1.0),
                                                    1.0,
                                                )
                                            };
                                            move_session.set(Some(sess));
                                            on_move(
                                                &SampleWaveGesture::SetEnd(sess.value),
                                                window,
                                                cx,
                                            );
                                        }
                                        DragTarget::LoopStart => {
                                            let hi =
                                                (sess.window_end - MIN_SPAN).max(sess.bounds_start);
                                            sess.value = if event.modifiers.shift {
                                                (sess.value + delta).clamp(sess.bounds_start, hi)
                                            } else {
                                                nx.clamp(sess.bounds_start, hi)
                                            };
                                            move_session.set(Some(sess));
                                            on_move(
                                                &SampleWaveGesture::SetLoopStart(sess.value),
                                                window,
                                                cx,
                                            );
                                        }
                                        DragTarget::LoopEnd => {
                                            let lo =
                                                (sess.window_start + MIN_SPAN).min(sess.bounds_end);
                                            sess.value = if event.modifiers.shift {
                                                (sess.value + delta).clamp(lo, sess.bounds_end)
                                            } else {
                                                nx.clamp(lo, sess.bounds_end)
                                            };
                                            move_session.set(Some(sess));
                                            on_move(
                                                &SampleWaveGesture::SetLoopEnd(sess.value),
                                                window,
                                                cx,
                                            );
                                        }
                                        DragTarget::LoopBody {
                                            orig_start,
                                            orig_end,
                                            anchor_nx,
                                        } => {
                                            let (ns, ne) = if event.modifiers.shift {
                                                slide_window(
                                                    sess.window_start,
                                                    sess.window_end,
                                                    delta,
                                                    sess.bounds_start,
                                                    sess.bounds_end,
                                                )
                                            } else {
                                                slide_window(
                                                    orig_start,
                                                    orig_end,
                                                    nx - anchor_nx,
                                                    sess.bounds_start,
                                                    sess.bounds_end,
                                                )
                                            };
                                            sess.window_start = ns;
                                            sess.window_end = ne;
                                            move_session.set(Some(sess));
                                            on_move(
                                                &SampleWaveGesture::MoveLoopWindow {
                                                    start: ns,
                                                    end: ne,
                                                },
                                                window,
                                                cx,
                                            );
                                        }
                                    }
                                },
                            );

                            let up_session = session_cell;
                            window.on_mouse_event(
                                move |event: &MouseUpEvent, phase, _window, _cx| {
                                    if phase == DispatchPhase::Bubble
                                        && event.button == MouseButton::Left
                                    {
                                        up_session.set(None);
                                    }
                                },
                            );
                        },
                    )
                    .size_full(),
                )
                .when(!has_wave && !empty_label.is_empty(), |el| {
                    el.child(
                        div()
                            .absolute()
                            .inset_0()
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(px(11.0))
                            .text_color(rgb(ds.muted))
                            .child(empty_label),
                    )
                }),
        )
        .when(!hint.is_empty(), |el| {
            el.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .text_size(px(ds.caption().min(9.5)))
                    .text_color(rgb(ds.muted))
                    .child(hint),
            )
        })
}

fn emit_target_gesture(
    target: DragTarget,
    value: f32,
    loop_start: f32,
    loop_end: f32,
    on_gesture: &SampleWaveHandler,
    window: &mut Window,
    cx: &mut App,
) {
    match target {
        DragTarget::Start => on_gesture(&SampleWaveGesture::SetStart(value), window, cx),
        DragTarget::End => on_gesture(&SampleWaveGesture::SetEnd(value), window, cx),
        DragTarget::LoopStart => on_gesture(&SampleWaveGesture::SetLoopStart(value), window, cx),
        DragTarget::LoopEnd => on_gesture(&SampleWaveGesture::SetLoopEnd(value), window, cx),
        DragTarget::LoopBody { .. } => on_gesture(
            &SampleWaveGesture::MoveLoopWindow {
                start: loop_start,
                end: loop_end,
            },
            window,
            cx,
        ),
    }
}

fn slide_window(start: f32, end: f32, delta: f32, min_bound: f32, max_bound: f32) -> (f32, f32) {
    let span = (end - start)
        .max(MIN_SPAN)
        .min((max_bound - min_bound).max(MIN_SPAN));
    let new_start = (start + delta).clamp(min_bound, (max_bound - span).max(min_bound));
    (new_start, (new_start + span).min(max_bound))
}

fn hit_test(nx: f32, width_px: f32, model: &SampleWaveModel) -> Option<HitResult> {
    let tol = (10.0 / width_px.max(40.0)).clamp(0.012, 0.045);
    let mut best: Option<(f32, DragTarget)> = None;
    let mut consider = |pos: f32, target: DragTarget, bias: f32| {
        let dist = (nx - pos).abs();
        if dist <= tol {
            let score = dist + bias;
            if best.is_none_or(|(b, _)| score < b) {
                best = Some((score, target));
            }
        }
    };

    if model.loop_active {
        consider(model.loop_start, DragTarget::LoopStart, 0.0);
        consider(model.loop_end, DragTarget::LoopEnd, 0.0);
    }
    consider(model.start, DragTarget::Start, 0.001);
    consider(model.end, DragTarget::End, 0.001);

    if let Some((_, target)) = best {
        return Some(HitResult::Drag(target));
    }

    if model.loop_active && nx > model.loop_start && nx < model.loop_end {
        return Some(HitResult::Drag(DragTarget::LoopBody {
            orig_start: model.loop_start,
            orig_end: model.loop_end,
            anchor_nx: nx,
        }));
    }

    // Clicking on an inactive sibling slice switches directly to that pad.
    if let Some(slice) = model
        .slices
        .iter()
        .find(|s| !s.active && nx >= s.start && nx <= s.end)
    {
        return Some(HitResult::Slice(slice.index));
    }

    // Otherwise drag whichever active boundary (Start or End) is closer.
    let target = if (nx - model.start).abs() <= (nx - model.end).abs() {
        DragTarget::Start
    } else {
        DragTarget::End
    };
    Some(HitResult::Drag(target))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_model() -> SampleWaveModel {
        SampleWaveModel {
            start: 0.1,
            end: 0.8,
            loop_active: true,
            loop_start: 0.25,
            loop_end: 0.55,
            slices: vec![
                SampleSliceMarker {
                    start: 0.0,
                    end: 0.1,
                    label: "A01".into(),
                    active: false,
                    index: 0,
                },
                SampleSliceMarker {
                    start: 0.1,
                    end: 0.8,
                    label: "A02".into(),
                    active: true,
                    index: 1,
                },
            ],
            ..Default::default()
        }
    }

    #[test]
    fn hit_test_prefers_handles_loop_body_and_inactive_slices() {
        let model = sample_model();
        assert_eq!(
            hit_test(0.1, 400.0, &model),
            Some(HitResult::Drag(DragTarget::Start))
        );
        assert_eq!(
            hit_test(0.8, 400.0, &model),
            Some(HitResult::Drag(DragTarget::End))
        );
        assert_eq!(
            hit_test(0.25, 400.0, &model),
            Some(HitResult::Drag(DragTarget::LoopStart))
        );
        assert_eq!(
            hit_test(0.55, 400.0, &model),
            Some(HitResult::Drag(DragTarget::LoopEnd))
        );
        assert!(matches!(
            hit_test(0.4, 400.0, &model),
            Some(HitResult::Drag(DragTarget::LoopBody { .. }))
        ));
        assert_eq!(hit_test(0.05, 400.0, &model), Some(HitResult::Slice(0)));
    }

    #[test]
    fn slide_window_clamps_within_active_start_and_end() {
        let (s, e) = slide_window(0.25, 0.55, 0.5, 0.1, 0.8);
        assert!((s - 0.5).abs() < 1e-5);
        assert!((e - 0.8).abs() < 1e-5);

        let (s2, e2) = slide_window(0.25, 0.55, -0.5, 0.1, 0.8);
        assert!((s2 - 0.1).abs() < 1e-5);
        assert!((e2 - 0.4).abs() < 1e-5);
    }
}
