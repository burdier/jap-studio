//! Compact drum editor using the same note layer, keyboard, and contours as clips.
use crate::ui::{
    DawApp,
    components::button::chip_option,
    piano_roll::{RollLane, RollTool, geometry::Grid},
    views::piano_roll::{
        control_lane::paint_note_contour,
        grid::paint_notes,
        grid_background::{label, paint_rows, paint_time, rectangle},
        playhead::{RollPlayheadState, paint_playhead_sweep, render_pass_pill},
    },
};
use elevate::musical::{drums::DrumPiece, pitch::note_name, time::PPQ};
use gpui::{
    Bounds, ContentMask, Context, Div, MouseButton, MouseDownEvent, Stateful, canvas, div, fill,
    point, prelude::*, px, rgb, size,
};

impl DawApp {
    pub(super) fn render_drum_roll(
        &self,
        piece: &DrumPiece,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let editor = &self.pattern_editor;
        let ds = self.ds.clone();
        let root = piece.base_note();
        let piece_id = piece.id;
        let snap = editor.roll.snap;
        let meter = self.timeline.meter;
        let viewport = editor.roll.viewport;
        let grid_handle = editor.roll.grid.clone();
        let selected = editor.roll.selected;
        let hovered = editor.roll.hovered;
        let edge = editor.roll.resize_hover;
        let live = self.roll_live_keys(true);
        let scale = self.piano_roll.pitch_scale();
        let highlight = self.piano_roll.highlight_scale;
        let scale_keyboard = self.piano_roll.show_scale_keyboard;
        let lane = editor.roll.lane;
        let contour = editor.roll.contour;
        let lanes = !editor.roll.hide_lane;
        let tool = editor.roll.tool;
        let notes: Vec<_> = editor
            .pattern()
            .notes()
            .iter()
            .filter(|note| note.instrument == piece.id)
            .map(|note| {
                editor
                    .roll
                    .preview
                    .as_ref()
                    .filter(|edit| edit.id == note.id)
                    .unwrap_or(note)
            })
            .cloned()
            .collect();
        let total_beats = editor.pattern().length().0 as f64 / PPQ as f64;
        #[cfg(feature = "p2p")]
        let peer = self.peer_drum_step(piece.id).map(|(alias, step)| {
            let length = (editor.pattern().length().0 - step.tick).min(editor.ticks_per_step());
            (alias, step, elevate::musical::time::Tick(length))
        });
        let playhead = self.drum_pattern_playhead();
        let playhead_state = playhead.map(|beat| RollPlayheadState::for_notes(&notes, beat));
        let pass_badge = playhead_state.as_ref().map(|state| {
            render_pass_pill(
                &ds,
                if state.has_active() {
                    ds.cyan
                } else {
                    ds.success
                },
                state.has_active(),
                state.summary_text(),
            )
        });
        let title = format!("{} · root {}", piece.name, note_name(root));
        div()
            .id("drum-roll-light")
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .overflow_hidden()
            .child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .w_full()
                    .flex_wrap()
                    .gap(px(4.))
                    .p_1()
                    .items_center()
                    .bg(rgb(ds.panel))
                    .child(
                        chip_option(&ds, self.tr("piano_roll.back_steps"), false, ds.cyan)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _, _, cx| {
                                    this.pattern_editor.roll.piece = None;
                                    cx.notify();
                                }),
                            ),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .max_w(px(160.))
                            .truncate()
                            .text_xs()
                            .child(title),
                    )
                    .children(
                        [
                            ("piano_roll.tool_select", RollTool::Select),
                            ("piano_roll.tool_draw", RollTool::Draw),
                            ("piano_roll.tool_length", RollTool::Length),
                            ("piano_roll.tool_erase", RollTool::Erase),
                        ]
                        .map(|(name, value)| {
                            chip_option(&ds, self.tr(name), tool == value, ds.accent)
                                .flex_shrink_0()
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _, _, cx| {
                                        this.pattern_editor.roll.tool = value;
                                        cx.stop_propagation();
                                        cx.notify();
                                    }),
                                )
                        }),
                    )
                    .child(self.follow_keys_button(cx))
                    .child(
                        chip_option(&ds, self.tr("piano_roll.fit"), false, ds.cyan)
                            .flex_shrink_0()
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, _, cx| {
                                    let editor = &mut this.pattern_editor;
                                    if let Some(piece) =
                                        editor.session.kit.pieces.iter().find(|p| p.id == piece_id)
                                    {
                                        editor
                                            .roll
                                            .fit(piece, &editor.session.active_pattern().notes);
                                    }
                                    cx.notify();
                                }),
                            ),
                    )
                    .child(
                        chip_option(
                            &ds,
                            if lanes { lane.short_label() } else { "Lane +" },
                            lanes,
                            ds.cyan,
                        )
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                let roll = &mut this.pattern_editor.roll;
                                if roll.hide_lane {
                                    roll.hide_lane = false;
                                } else {
                                    roll.lane = match roll.lane {
                                        RollLane::Velocity => RollLane::Pan,
                                        RollLane::Pan => RollLane::Probability,
                                        _ => RollLane::Velocity,
                                    };
                                }
                                cx.notify();
                            }),
                        ),
                    )
                    .when(lanes, |bar| {
                        bar.child(
                            chip_option(&ds, contour.label(), false, ds.cyan).on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _, _, cx| {
                                    let roll = &mut this.pattern_editor.roll;
                                    roll.contour = roll.contour.next();
                                    cx.notify();
                                }),
                            ),
                        )
                    })
                    .child(
                        chip_option(&ds, if lanes { "▾" } else { "▴" }, false, ds.cyan)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _, _, cx| {
                                    let roll = &mut this.pattern_editor.roll;
                                    roll.hide_lane = !roll.hide_lane;
                                    cx.notify();
                                }),
                            ),
                    )
                    .children(pass_badge)
                    .children(
                        [("−", snap.coarser()), ("+", snap.finer())]
                            .into_iter()
                            .map(|(label, resolution)| {
                                chip_option(&ds, label, false, ds.cyan).on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _, _, cx| {
                                        this.pattern_editor.roll.snap = resolution;
                                        cx.notify();
                                    }),
                                )
                            }),
                    )
                    .child(
                        div()
                            .font_family("monospace")
                            .text_xs()
                            .child(format!("1/{}", snap.denominator(),)),
                    ),
            )
            .child(
                div()
                    .id("drum-roll-notes")
                    .flex_1()
                    .min_h_0()
                    .min_w_0()
                    .overflow_hidden()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                            let grid = this.pattern_editor.roll.grid.get();
                            let key_position = point(grid.notes.left(), event.position.y);
                            let length = this.pattern_editor.pattern().length();
                            if event.position.x < grid.notes.left()
                                && let Some((_, pitch)) = grid.pick(key_position, length)
                            {
                                this.pattern_editor.roll.keyboard_key = Some(pitch);
                                if !this.trigger_drum_audition(piece_id, pitch, 100) {
                                    this.status_message =
                                        "Could not open audio output for this piece".into();
                                }
                            } else {
                                this.begin_drum_roll_input(event.position, event.click_count);
                            }
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    )
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(|this, event: &MouseDownEvent, _, cx| {
                            this.erase_drum_note(event.position);
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    )
                    .on_mouse_move(
                        cx.listener(move |this, event: &gpui::MouseMoveEvent, _, cx| {
                            if event.dragging() {
                                let roll = &this.pattern_editor.roll;
                                if let Some(key) = roll.keyboard_key {
                                    let grid = roll.grid.get();
                                    if event.position.x < grid.notes.left()
                                        && let Some((_, pitch)) = grid.pick(
                                            point(grid.notes.left(), event.position.y),
                                            this.pattern_editor.pattern().length(),
                                        )
                                        && key != pitch
                                    {
                                        this.pattern_editor.roll.keyboard_key = Some(pitch);
                                        this.trigger_drum_audition(piece_id, pitch, 100);
                                        cx.notify();
                                    }
                                } else if this.move_drum_roll_input(event.position) {
                                    cx.notify();
                                }
                            } else if this.hover_drum_note(event.position) {
                                cx.notify();
                            }
                        }),
                    )
                    .on_pinch(cx.listener(move |this, event: &gpui::PinchEvent, _, cx| {
                        if let Some(factor) = crate::ui::navigation::pinch_factor(event) {
                            let roll = &mut this.pattern_editor.roll;
                            roll.viewport.zoom_at(
                                roll.grid.get(),
                                event.position,
                                total_beats,
                                factor,
                            );
                            cx.stop_propagation();
                            cx.notify();
                        }
                    }))
                    .on_mouse_up(
                        MouseButton::Left,
                        cx.listener(|this, event: &gpui::MouseUpEvent, _, cx| {
                            if this.finish_drum_roll_input(event.position) {
                                cx.stop_propagation();
                                cx.notify();
                            }
                        }),
                    )
                    .on_mouse_up_out(
                        MouseButton::Left,
                        cx.listener(|this, event: &gpui::MouseUpEvent, _, cx| {
                            if this.finish_drum_roll_input(event.position) {
                                cx.notify();
                            }
                        }),
                    )
                    .on_scroll(cx.listener(move |this, event: &gpui::ScrollEvent, _, cx| {
                        let roll = &mut this.pattern_editor.roll;
                        roll.viewport.scroll(roll.grid.get(), total_beats, event);
                        cx.stop_propagation();
                        cx.notify();
                    }))
                    .child(
                        canvas(
                            move |bounds, _, _| {
                                let grid = Grid::new(bounds, total_beats, lanes, viewport);
                                grid_handle.set(grid);
                                grid
                            },
                            move |bounds, grid, window, cx| {
                                window.paint_quad(fill(bounds, rgb(ds.panel_dark)));
                                let rows = Bounds::new(
                                    point(bounds.left(), grid.notes.top()),
                                    size(bounds.size.width, grid.notes.size.height),
                                );
                                window.with_content_mask(
                                    Some(ContentMask { bounds: rows }),
                                    |window| {
                                        paint_rows(
                                            &grid,
                                            &ds,
                                            highlight,
                                            scale_keyboard,
                                            scale,
                                            &live,
                                            playhead_state.as_ref().map(|s| &s.active_pitches),
                                            window,
                                            cx,
                                        );
                                        rectangle(
                                            window,
                                            grid.notes.left(),
                                            grid.y(root),
                                            f32::from(grid.notes.size.width),
                                            grid.row_height,
                                            (ds.accent << 8) | 0x29,
                                        );
                                    },
                                );
                                let time = Bounds::new(
                                    point(grid.notes.left(), bounds.top()),
                                    size(grid.notes.size.width, bounds.size.height),
                                );
                                window.with_content_mask(
                                    Some(ContentMask { bounds: time }),
                                    |window| {
                                        paint_time(
                                            &grid,
                                            &ds,
                                            total_beats,
                                            meter,
                                            snap,
                                            window,
                                            cx,
                                        );
                                        paint_notes(
                                            &grid,
                                            &ds,
                                            &notes,
                                            None,
                                            selected,
                                            &Default::default(),
                                            playhead_state.as_ref().map(|s| &s.active_notes),
                                            hovered,
                                            edge,
                                            None,
                                            lanes,
                                            lane,
                                            contour,
                                            true,
                                            scale,
                                            false,
                                            None,
                                            window,
                                            cx,
                                        );
                                        if lanes {
                                            paint_note_contour(
                                                &grid,
                                                &ds,
                                                notes.iter(),
                                                lane,
                                                contour,
                                                None,
                                                window,
                                            );
                                        }
                                    },
                                );
                                #[cfg(feature = "p2p")]
                                if let Some((alias, step, duration)) = &peer {
                                    let cell = grid.note_bounds(
                                        elevate::musical::time::Tick(step.tick),
                                        *duration,
                                        step.pitch,
                                    );
                                    super::pad::paint_step_peer(
                                        grid.notes, cell, alias, &ds, window, cx,
                                    );
                                }
                                if let Some(state) = playhead_state.as_ref() {
                                    paint_playhead_sweep(
                                        &grid,
                                        &ds,
                                        state.beat,
                                        state.has_active(),
                                        window,
                                        cx,
                                    );
                                }
                                if grid.velocity.size.height > px(18.0) {
                                    label(
                                        window,
                                        cx,
                                        lane.short_label(),
                                        point(
                                            bounds.left() + px(8.0),
                                            grid.velocity.top() + px(3.0),
                                        ),
                                        ds.muted,
                                        ds.font_size_xs,
                                    );
                                }
                            },
                        )
                        .size_full(),
                    ),
            )
    }
}
