//! Kit ruler and clean Live 13-style drum chain lanes.
use super::lane_head::NAME_WIDTH;
use super::pad::drum_mini_roll;
#[cfg(feature = "p2p")]
use super::pad::paint_step_peer;
use crate::ui::{
    DawApp, DesignSystem,
    components::button::recessed_fill,
    design::blend_color,
    explorer::ExplorerSampleDrag,
    pattern_editor::{DrumLaneMenu, PatternAction},
};
use elevate::musical::{
    drums::{DrumPattern, DrumPiece},
    time::{Meter, PPQ},
};
use gpui::{Context, Div, FontWeight, MouseButton, Stateful, div, prelude::*, px, rgb, rgba};
#[cfg(feature = "p2p")]
use gpui::{canvas, point, size};

pub(super) fn beat_surface(ds: &DesignSystem, meter: Meter, at: i64) -> u32 {
    let beat = (at % meter.ticks_per_bar()) / meter.ticks_per_beat();
    blend_color(ds.panel_dark, ds.panel, if beat % 2 == 0 { 65 } else { 20 })
}

pub(super) fn beat_line(ds: &DesignSystem, meter: Meter, at: i64) -> u32 {
    if at % meter.ticks_per_bar() == 0 {
        blend_color(ds.border, ds.text, 28)
    } else {
        ds.border
    }
}

impl DawApp {
    pub(super) fn render_drum_steps(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let ds = &self.ds;
        let editor = &self.pattern_editor;
        let playing = self.pattern_play_step();
        let meter = self.timeline.meter;
        let play_at = self
            .drum_pattern_playhead()
            .map(|beat| (beat * PPQ as f64) as i64);

        // Compact unified bar/beat ruler for the visible page (100% width, no horizontal scroll).
        let beat_stride = meter.ticks_per_beat().max(1);
        let bar_ticks = meter.ticks_per_bar().max(1);
        let (_, page_start, page_end) = editor.visible_step_window(meter, play_at);
        let page_span = (page_end - page_start).max(1);
        let piece_count = editor.session.kit.pieces.len();
        let grid_divider = if ds.is_dark() { 0xffffff10 } else { 0x0f172a14 };
        let beat_ruler = div()
            .flex()
            .w_full()
            .h(px(22.0))
            .flex_shrink_0()
            .bg(recessed_fill(ds, ds.panel_dark))
            .border_b_1()
            .border_color(rgba(grid_divider))
            .items_center()
            .child(
                div()
                    .w(px(NAME_WIDTH))
                    .h_full()
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .px(px(10.0))
                    .border_r_1()
                    .border_color(rgba(grid_divider))
                    .text_size(px(9.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(ds.muted))
                    .child(format!("KIT · {piece_count}")),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .items_center()
                    .children(
                        (page_start..page_end)
                            .step_by(beat_stride as usize)
                            .map(|at| {
                                let active = play_at
                                    .is_some_and(|play| (at..at + beat_stride).contains(&play));
                                let is_bar_start = at % bar_ticks == 0;
                                let is_bar_divider = at > page_start && is_bar_start;
                                let bar_num = at / bar_ticks + 1;
                                let beat_num = (at % bar_ticks) / beat_stride + 1;
                                let label = if is_bar_start {
                                    format!("{bar_num}")
                                } else {
                                    format!("{bar_num}.{beat_num}")
                                };
                                let frac = beat_stride.min(page_end - at) as f32 / page_span as f32;
                                div()
                                    .relative()
                                    .h_full()
                                    .flex_grow(frac)
                                    .flex_basis(px(0.0))
                                    .min_w_0()
                                    .flex()
                                    .items_center()
                                    .px(px(6.0))
                                    .when(is_bar_divider, |el| el.border_l_2())
                                    .when(!is_bar_divider && at > page_start, |el| el.border_l_1())
                                    .border_color(rgb(beat_line(ds, meter, at)))
                                    .bg(rgb(beat_surface(ds, meter, at)))
                                    .when(active, |el| {
                                        el.child(
                                            div()
                                                .absolute()
                                                .top_0()
                                                .left_0()
                                                .right_0()
                                                .h(px(2.0))
                                                .bg(rgb(ds.cyan)),
                                        )
                                    })
                                    .font_family("monospace")
                                    .text_size(px(10.0))
                                    .font_weight(if is_bar_start || active {
                                        FontWeight::BOLD
                                    } else {
                                        FontWeight::NORMAL
                                    })
                                    .text_color(rgb(if active {
                                        ds.cyan
                                    } else if is_bar_start {
                                        ds.text
                                    } else {
                                        ds.muted
                                    }))
                                    .overflow_hidden()
                                    .child(label)
                            }),
                    ),
            );
        div()
            .id("drum-steps")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .overflow_hidden()
            .text_xs()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .w_full()
                    .min_h_0()
                    .min_w_0()
                    .child(beat_ruler)
                    .child(
                        div()
                            .id("drum-step-lanes")
                            .flex()
                            .flex_col()
                            .flex_1()
                            .w_full()
                            .min_h_0()
                            .min_w_0()
                            .overflow_y_scroll()
                            .track_scroll(&editor.steps_scroll)
                            .children((0..editor.session.kit.pieces.len()).map(|lane| {
                                self.render_drum_step_lane(lane, playing, page_start, page_end, cx)
                            })),
                    ),
            )
    }

    fn render_drum_step_lane(
        &self,
        lane: usize,
        playing: Option<usize>,
        page_start: i64,
        page_end: i64,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let ds = &self.ds;
        let editor = &self.pattern_editor;
        let piece = &editor.session.kit.pieces[lane];
        let piece_id = piece.id;
        let cyan = ds.cyan;
        let palette = [ds.accent, ds.orange, ds.cyan, ds.warning];
        let color = palette[lane % palette.len()];
        let root = piece.base_note();
        let step_ticks = editor.ticks_per_step().max(1);
        #[cfg(feature = "p2p")]
        let length = editor.pattern().length();
        let meter = self.timeline.meter;
        let notes: Vec<_> = editor
            .pattern()
            .notes()
            .iter()
            .filter(|note| note.instrument == piece.id)
            .cloned()
            .collect();
        let showing_preview = notes.iter().any(|note| note.pitch != root)
            || notes.windows(2).any(|pair| pair[0].start == pair[1].start);
        let total_steps = editor.step_count().max(1);
        let first_step = ((page_start / step_ticks) as usize).min(total_steps);
        let end_step = (((page_end + step_ticks - 1) / step_ticks) as usize).min(total_steps);
        let visible_steps = end_step.saturating_sub(first_step).max(1);
        let page_span = (page_end - page_start).max(1);
        let cursor = (editor.cursor_lane == lane).then_some(editor.cursor_step);

        let row = div()
            .relative()
            .id(("drum-step-lane", piece_id.0 as usize))
            .flex()
            .items_center()
            .w_full()
            .min_w_0()
            .h(px(38.0))
            .flex_shrink_0()
            .border_b_1()
            .border_color(rgb(blend_color(ds.panel_dark, ds.border, 45)))
            .on_drop(
                cx.listener(move |this, files: &gpui::ExternalPaths, window, cx| {
                    cx.stop_propagation();
                    this.drop_drum_files(files.paths(), Some(piece_id), window, cx);
                }),
            )
            .drag_over::<ExplorerSampleDrag>(move |style, _, _, _| style.border_color(rgb(cyan)))
            .on_drop(
                cx.listener(move |this, sample: &ExplorerSampleDrag, window, cx| {
                    cx.stop_propagation();
                    this.drop_drum_sample(sample.path.clone(), Some(piece_id), window, cx);
                }),
            )
            .child(self.render_drum_lane_head(lane, color, cursor.is_some(), cx))
            .child(if showing_preview {
                div()
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .overflow_hidden()
                    .cursor_pointer()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.pattern_editor.show_roll(lane);
                            cx.notify();
                        }),
                    )
                    .child(drum_mini_roll(
                        ds, notes, root, page_start, page_end, meter, color,
                    ))
                    .child(
                        div()
                            .absolute()
                            .inset_0()
                            .flex()
                            .children((first_step..end_step).map(|step| {
                                let at = step as i64 * step_ticks;
                                let span = step_ticks.min(page_end - at).max(1);
                                let frac = span as f32 / page_span as f32;
                                self.with_drum_split(
                                    div().flex_grow(frac).flex_basis(px(0.0)).min_w_0().h_full(),
                                    lane,
                                    step,
                                    cx,
                                )
                            })),
                    )
            } else {
                let first_idx = notes.partition_point(|note| note.start.0 < page_start);
                let mut pending = &notes[first_idx..];
                let mut note_cursor = first_idx;
                let live_offset = editor.piece_timing_offset(piece_id, piece.timing_offset);
                let timing_mode = piece.timing_mode;
                let swing = editor.session.active_pattern().swing;
                let swing_shift = if swing > 0 {
                    (step_ticks * i64::from(swing.min(DrumPattern::MAX_SWING)) + 50) / 100
                } else {
                    0
                };
                div()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .children((first_step..end_step).map(|step| {
                        let at = step as i64 * step_ticks;
                        let next = pending.partition_point(|note| note.start.0 < at + step_ticks);
                        let (hits, rest) = pending.split_at(next);
                        pending = rest;
                        let step_note_index = note_cursor;
                        note_cursor += hits.len();
                        let timing_delta = hits.first().map_or(0, |note| {
                            let base = DrumPiece::timing_delta_for(
                                piece_id,
                                live_offset,
                                timing_mode,
                                note.start.0,
                                step_note_index,
                            );
                            let swing_delta = if step % 2 == 1 { swing_shift } else { 0 };
                            base + swing_delta
                        });
                        let lead = playing.and_then(|play| {
                            let dist = (step + total_steps - play) % total_steps;
                            (dist <= 2).then_some(dist as u8)
                        });
                        self.render_drum_pad(
                            lane,
                            step,
                            hits,
                            color,
                            cursor == Some(step),
                            lead,
                            timing_delta,
                            page_start,
                            page_end,
                            visible_steps,
                            cx,
                        )
                    }))
            });
        #[cfg(feature = "p2p")]
        let row = row.when_some(
            self.peer_drum_step(piece_id)
                .filter(|(_, target)| target.tick >= page_start && target.tick < page_end),
            |row, (alias, target)| {
                let step = target.tick / step_ticks;
                let start = step * step_ticks;
                let rel_start = (start - page_start).max(0) as f32 / page_span as f32;
                let rel_width = step_ticks.min(length.0 - start).max(1) as f32 / page_span as f32;
                let design = ds.clone();
                row.child(
                    canvas(
                        |_, _, _| (),
                        move |bounds, _, window, cx| {
                            let lane_w = (f32::from(bounds.size.width) - NAME_WIDTH).max(1.0);
                            let x = bounds.left() + px(NAME_WIDTH + lane_w * rel_start + 1.0);
                            let width = (lane_w * rel_width).max(3.0);
                            let cell = gpui::Bounds::new(
                                point(x, bounds.top() + px(4.0)),
                                size(px((width - 2.0).max(1.0)), px(31.0)),
                            );
                            paint_step_peer(bounds, cell, &alias, &design, window, cx);
                        },
                    )
                    .absolute()
                    .inset_0()
                    .size_full(),
                )
            },
        );
        row
    }

    fn with_drum_split(&self, pad: Div, lane: usize, step: usize, cx: &mut Context<Self>) -> Div {
        pad.on_mouse_down(
            MouseButton::Right,
            cx.listener(move |this, event: &gpui::MouseDownEvent, _, cx| {
                this.pattern_editor.cursor_lane = lane;
                this.pattern_editor.cursor_step = step;
                let occupied = this.pattern_editor.step_notes(lane, step).next().is_some();
                if occupied {
                    this.apply_pattern_action(PatternAction::SplitStep { lane, step });
                } else {
                    this.pattern_editor.lane_menu = Some(DrumLaneMenu {
                        lane,
                        step: None,
                        position: event.position,
                    });
                }
                cx.stop_propagation();
                cx.notify();
            }),
        )
    }
}
