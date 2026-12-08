//! Sober Drum Rack chain lane headers for the step sequencer.
use crate::ui::{
    DawApp,
    components::{
        button::{etched_grain, machined_bevel, machined_fill},
        meter::track_peak_meter,
    },
    design::blend_color,
    pattern_editor::{DrumLaneMenu, PatternAction},
};
use elevate::musical::{
    drums::{DrumPiece, OffsetMode},
    pitch::note_name,
    time::PPQ,
};
use gpui::{
    Context, CursorStyle, Div, FontWeight, MouseButton, Stateful, component::tooltip::Tooltip, div,
    prelude::*, px, relative, rgb, rgba,
};

pub(super) const NAME_WIDTH: f32 = 208.0;

impl DawApp {
    /// Matte chain lane header with left color indicator, pitch, timing offset, peak meter, and delete.
    pub(super) fn render_drum_lane_head(
        &self,
        lane: usize,
        color: u32,
        selected_lane: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let ds = &self.ds;
        let editor = &self.pattern_editor;
        let piece = &editor.session.kit.pieces[lane];
        let piece_id = piece.id;
        let root = piece.base_note();
        let peak = self
            .player
            .as_ref()
            .map_or(0.0, |player| player.drum_piece_peak(piece.id));
        let lane_bg = if selected_lane {
            blend_color(ds.panel, ds.panel_hover, 75)
        } else {
            ds.panel
        };
        let lane_hover = blend_color(ds.panel_hover, color, if ds.is_dark() { 8 } else { 5 });
        let lane_divider = if ds.is_dark() { 0xffffff12 } else { 0x0f172a16 };

        let max = DrumPiece::MAX_TIMING_OFFSET;
        let offset = editor.piece_timing_offset(piece_id, piece.timing_offset);
        let mode = piece.timing_mode;
        let mode_color = match mode {
            OffsetMode::Fixed => ds.muted,
            OffsetMode::EachNote => ds.cyan,
            OffsetMode::Random => ds.accent,
        };
        let ms = f64::from(offset) * 60_000.0 / (self.timeline.tempo.bpm() * PPQ as f64);
        let tip = format!(
            "Timing {:+} ms ({:+} ticks) · {} · drag left/right or scroll · double-click: 0",
            ms.round() as i32,
            offset,
            mode.label()
        );
        let norm = (f32::from(offset) / f32::from(max)).clamp(-1.0, 1.0);
        let mag = norm.abs();
        let bar_color = if mag >= 0.72 {
            ds.danger
        } else if mag >= 0.42 {
            ds.warning
        } else {
            ds.cyan
        };
        let bar_left = if norm < 0.0 { 0.5 + norm * 0.5 } else { 0.5 };
        let bar_width = mag * 0.5;

        div()
            .id(("drum-lane-head", piece_id.0 as usize))
            .relative()
            .w(px(NAME_WIDTH))
            .h_full()
            .flex_shrink_0()
            .flex()
            .items_center()
            .bg(machined_fill(ds, lane_bg))
            .shadow(machined_bevel(ds, selected_lane))
            .border_r_1()
            .border_color(rgba(lane_divider))
            .hover(move |style| style.bg(rgb(lane_hover)))
            .cursor_pointer()
            .child(etched_grain(ds))
            .child(div().w(px(3.0)).h_full().flex_shrink_0().bg(rgb(color)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .px(px(6.0))
                    .flex()
                    .items_center()
                    .gap(px(5.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(11.0))
                            .font_weight(if selected_lane {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::MEDIUM
                            })
                            .text_color(rgb(ds.text))
                            .child(piece.name.clone()),
                    )
                    .child(
                        div()
                            .font_family("monospace")
                            .text_size(px(9.5))
                            .text_color(rgb(ds.muted))
                            .child(note_name(root)),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(3.0))
                            .flex_shrink_0()
                            .child(
                                div()
                                    .id(("drum-inline-offset", piece_id.0 as usize))
                                    .relative()
                                    .w(px(30.0))
                                    .h(px(10.0))
                                    .flex_shrink_0()
                                    .rounded(px(2.0))
                                    .bg(rgb(ds.panel_dark))
                                    .border_1()
                                    .border_color(if mag >= 0.72 {
                                        rgb(ds.danger)
                                    } else {
                                        rgba(lane_divider)
                                    })
                                    .overflow_hidden()
                                    .cursor(CursorStyle::ResizeLeftRight)
                                    .tooltip(move |window, cx| {
                                        Tooltip::new(tip.clone()).build(window, cx)
                                    })
                                    .when(bar_width > 0.005, |bar| {
                                        bar.child(
                                            div()
                                                .absolute()
                                                .top(px(1.5))
                                                .bottom(px(1.5))
                                                .left(relative(bar_left))
                                                .w(relative(bar_width))
                                                .bg(rgb(bar_color)),
                                        )
                                    })
                                    .child(
                                        div()
                                            .absolute()
                                            .top_0()
                                            .bottom_0()
                                            .left(relative(0.5))
                                            .w(px(1.0))
                                            .bg(rgba((ds.muted << 8) | 0x60)),
                                    )
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(
                                            move |this, event: &gpui::MouseDownEvent, _, cx| {
                                                if event.click_count == 2 {
                                                    this.apply_pattern_action(
                                                        PatternAction::PieceTimingOffset {
                                                            piece: piece_id,
                                                            value: 0,
                                                        },
                                                    );
                                                } else {
                                                    this.begin_drum_timing_drag(
                                                        piece_id,
                                                        offset,
                                                        event.position.x,
                                                    );
                                                }
                                                cx.stop_propagation();
                                                cx.notify();
                                            },
                                        ),
                                    )
                                    .on_scroll(cx.listener(
                                        move |this, event: &gpui::ScrollEvent, _, cx| {
                                            let delta =
                                                f32::from(event.delta.pixel_delta(px(16.0)).y);
                                            if delta != 0.0 {
                                                let step =
                                                    if event.modifiers.shift { 1 } else { 6 };
                                                let value = (offset
                                                    + delta.signum() as i16 * step)
                                                    .clamp(-max, max);
                                                this.apply_pattern_action(
                                                    PatternAction::PieceTimingOffset {
                                                        piece: piece_id,
                                                        value,
                                                    },
                                                );
                                                cx.stop_propagation();
                                                cx.notify();
                                            }
                                        },
                                    )),
                            )
                            .child(
                                div()
                                    .id(("drum-inline-offset-mode", piece_id.0 as usize))
                                    .flex_shrink_0()
                                    .px(px(3.0))
                                    .py(px(1.0))
                                    .rounded(px(2.0))
                                    .bg(rgb(ds.panel_dark))
                                    .border_1()
                                    .border_color(rgba(if mode == OffsetMode::Fixed {
                                        lane_divider
                                    } else {
                                        (mode_color << 8) | 0x48
                                    }))
                                    .text_size(px(8.5))
                                    .text_color(rgb(mode_color))
                                    .cursor_pointer()
                                    .tooltip(|window, cx| {
                                        Tooltip::new(
                                            "Timing mode: Fixed · Each note (groove) · Random (click to cycle)",
                                        )
                                        .build(window, cx)
                                    })
                                    .child(mode.short_label())
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, _, _, cx| {
                                            this.apply_pattern_action(
                                                PatternAction::CyclePieceTimingMode {
                                                    piece: piece_id,
                                                },
                                            );
                                            cx.stop_propagation();
                                            cx.notify();
                                        }),
                                    ),
                            ),
                    )
                    .child(track_peak_meter(ds, peak))
                    .child(
                        div()
                            .id(("drum-remove-piece", piece_id.0 as usize))
                            .w(px(16.0))
                            .h(px(16.0))
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(2.0))
                            .text_size(px(11.0))
                            .text_color(rgb(ds.muted))
                            .opacity(0.65)
                            .cursor_pointer()
                            .hover({
                                let danger = ds.danger;
                                move |style| {
                                    style
                                        .opacity(1.0)
                                        .bg(rgba((danger << 8) | 0x22))
                                        .text_color(rgb(danger))
                                }
                            })
                            .tooltip(|window, cx| {
                                Tooltip::new("Remove kit piece").build(window, cx)
                            })
                            .child("×")
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, _, cx| {
                                    this.apply_pattern_action(PatternAction::RemovePiece(lane));
                                    cx.stop_propagation();
                                    cx.notify();
                                }),
                            ),
                    ),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| {
                    this.pattern_editor.show_roll(lane);
                    cx.notify();
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, event: &gpui::MouseDownEvent, _, cx| {
                    this.pattern_editor.cursor_lane = lane;
                    this.pattern_editor.lane_menu = Some(DrumLaneMenu {
                        lane,
                        step: None,
                        position: event.position,
                    });
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
    }
}
