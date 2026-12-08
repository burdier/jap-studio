//! 4×4 MPC pad surface: 16 pads with banks A–D, Full Level, 16 Levels, Note Repeat, Overdub, and Chop.
use crate::ui::{
    DawApp, DesignSystem,
    components::button::{flat_control, led_dot, panel_shadow},
    design::blend_color,
    explorer::ExplorerSampleDrag,
    pattern_editor::{
        DrumSampleTarget, MPC_BANK_COUNT, MPC_KEY_LABELS, MPC_PAD_COUNT, MPC_VISUAL_ROWS, MpcState,
        NoteRepeatRate, PatternAction, SixteenLevelsMode,
    },
};
use elevate::{
    devices::{
        filter::FilterMode,
        sampler::{
            CUTOFF, DrumPadMode, END, PITCH_ENV, PadFxPreset, RESONANCE, START, SamplerParams, TUNE,
        },
    },
    musical::{drums::DrumPiece, pitch::note_name},
};
use gpui::{
    Context, CursorStyle, Div, FontWeight, MouseButton, Stateful, component::tooltip::Tooltip, div,
    prelude::*, px, rgb, rgba,
};

fn mpc_capsule(ds: &DesignSystem) -> Div {
    div()
        .h(px(30.0))
        .px(px(5.0))
        .flex_shrink_0()
        .flex()
        .items_center()
        .gap(px(4.0))
        .rounded(px(9.0))
        .bg(rgb(ds.panel))
        .border_1()
        .border_color(rgba(if ds.is_dark() { 0xffffff0e } else { 0x0f172a14 }))
        .shadow(panel_shadow(ds))
}

impl DawApp {
    pub(super) fn render_mpc_pads(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let ds = &self.ds;
        let editor = &self.pattern_editor;
        let mpc = &editor.mpc;
        let pieces = &editor.session.kit.pieces;
        let dark = ds.is_dark();

        // 1. Banks A / B / C / D
        let tip_full_level = self.tr("mpc.full_level_tooltip");
        let tip_16_off = self.tr("mpc.16lvl_off_tooltip");
        let tip_16_vel = self.tr("mpc.16lvl_vel_tooltip");
        let tip_16_pitch = self.tr("mpc.16lvl_pitch_tooltip");
        let tip_overdub = self.tr("mpc.overdub_tooltip");
        let tip_chop = self.tr("mpc.chop_tooltip");
        let mut bank_cap = mpc_capsule(ds).child(
            div()
                .px(px(4.0))
                .text_size(px(9.5))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(ds.muted))
                .child(self.tr("mpc.bank")),
        );
        for bank in 0..MPC_BANK_COUNT {
            let active = mpc.bank == bank;
            let start = bank * MPC_PAD_COUNT;
            let has_pieces = start < pieces.len();
            let label = MpcState::bank_label(bank);
            let bank_tip = self.tr_fmt(
                "mpc.bank_tooltip",
                &[
                    ("bank", label),
                    ("start", &(start + 1).to_string()),
                    ("end", &(start + 16).to_string()),
                ],
            );
            bank_cap = bank_cap.child(
                flat_control(ds, active, ds.accent)
                    .id(("mpc-bank", bank))
                    .w(px(26.0))
                    .h(px(22.0))
                    .gap(px(3.0))
                    .rounded(px(ds.radius_sm))
                    .font_family("monospace")
                    .text_size(px(11.0))
                    .font_weight(if active {
                        FontWeight::BOLD
                    } else {
                        FontWeight::MEDIUM
                    })
                    .text_color(rgb(if active {
                        ds.text
                    } else if has_pieces {
                        ds.accent
                    } else {
                        ds.muted
                    }))
                    .tooltip(move |window, cx| Tooltip::new(bank_tip.clone()).build(window, cx))
                    .when(has_pieces && !active, |el| {
                        el.child(led_dot(ds.accent, 3.5, false))
                    })
                    .child(label)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.pattern_editor.mpc.bank = bank;
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            );
        }

        // 2. Full Level + 16 Levels
        let mut levels_cap = mpc_capsule(ds)
            .child(
                flat_control(ds, mpc.full_level, ds.warning)
                    .id("mpc-full-level")
                    .h(px(22.0))
                    .px(px(8.0))
                    .gap(px(5.0))
                    .rounded(px(ds.radius_sm))
                    .text_size(px(10.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(if mpc.full_level { ds.text } else { ds.muted }))
                    .tooltip(move |window, cx| Tooltip::new(tip_full_level).build(window, cx))
                    .when(mpc.full_level, |el| {
                        el.child(led_dot(ds.warning, 4.5, true))
                    })
                    .child(self.tr("mpc.full_level"))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.pattern_editor.mpc.full_level =
                                !this.pattern_editor.mpc.full_level;
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            )
            .child(div().w(px(1.0)).h(px(14.0)).mx(px(2.0)).bg(rgba(if dark {
                0xffffff14
            } else {
                0x0f172a18
            })))
            .child(
                div()
                    .px(px(3.0))
                    .text_size(px(9.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(ds.muted))
                    .child(self.tr("mpc.sixteen_levels")),
            );
        for mode in [
            SixteenLevelsMode::Off,
            SixteenLevelsMode::Velocity,
            SixteenLevelsMode::Pitch,
        ] {
            let active = mpc.sixteen_levels == mode;
            let color = if mode == SixteenLevelsMode::Off {
                ds.muted
            } else {
                ds.cyan
            };
            let mode_tip = match mode {
                SixteenLevelsMode::Off => tip_16_off,
                SixteenLevelsMode::Velocity => tip_16_vel,
                SixteenLevelsMode::Pitch => tip_16_pitch,
            };
            levels_cap = levels_cap.child(
                flat_control(ds, active && mode != SixteenLevelsMode::Off, color)
                    .id(("mpc-16lvl", mode as usize))
                    .h(px(22.0))
                    .px(px(7.0))
                    .gap(px(4.0))
                    .rounded(px(ds.radius_sm))
                    .text_size(px(10.0))
                    .font_weight(if active {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::MEDIUM
                    })
                    .text_color(rgb(if active { ds.text } else { ds.muted }))
                    .tooltip(move |window, cx| Tooltip::new(mode_tip).build(window, cx))
                    .when(active && mode != SixteenLevelsMode::Off, |el| {
                        el.child(led_dot(ds.cyan, 4.5, true))
                    })
                    .child(mode.label())
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.pattern_editor.mpc.sixteen_levels = mode;
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            );
        }

        // 3. Note Repeat (synced to the RT audio clock)
        let mut repeat_cap = mpc_capsule(ds).child(
            div()
                .px(px(3.0))
                .text_size(px(9.5))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(if mpc.note_repeat != NoteRepeatRate::Off {
                    ds.orange
                } else {
                    ds.muted
                }))
                .child(self.tr("mpc.repeat")),
        );
        for rate in NoteRepeatRate::ALL {
            let active = mpc.note_repeat == rate;
            let lit = active && rate != NoteRepeatRate::Off;
            let rate_tip = self.tr_fmt("mpc.repeat_tooltip", &[("rate", rate.label())]);
            repeat_cap = repeat_cap.child(
                flat_control(ds, lit, ds.orange)
                    .id(("mpc-repeat", rate as usize))
                    .h(px(22.0))
                    .px(px(6.0))
                    .gap(px(3.0))
                    .rounded(px(ds.radius_sm))
                    .font_family("monospace")
                    .text_size(px(10.0))
                    .font_weight(if active {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::MEDIUM
                    })
                    .text_color(rgb(if active { ds.text } else { ds.muted }))
                    .tooltip(move |window, cx| Tooltip::new(rate_tip.clone()).build(window, cx))
                    .when(lit, |el| el.child(led_dot(ds.orange, 4.0, true)))
                    .child(rate.label())
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.pattern_editor.mpc.note_repeat = rate;
                            if rate == NoteRepeatRate::Off {
                                this.drum_note_repeat.stop();
                            } else {
                                this.sync_mpc_note_repeat_bpm();
                            }
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            );
        }

        // 4. Overdub + Chop Mode Drawer toggle
        let overdub = mpc.overdub;
        let chop_open = mpc.chop_drawer;
        let chop_cap = mpc_capsule(ds)
            .child(
                flat_control(ds, overdub, ds.danger)
                    .id("mpc-overdub")
                    .h(px(22.0))
                    .px(px(8.0))
                    .gap(px(5.0))
                    .rounded(px(ds.radius_sm))
                    .text_size(px(10.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(if overdub { ds.danger } else { ds.muted }))
                    .tooltip(move |window, cx| Tooltip::new(tip_overdub).build(window, cx))
                    .child(led_dot(
                        if overdub { ds.danger } else { ds.muted },
                        5.0,
                        overdub,
                    ))
                    .child(self.tr("mpc.overdub"))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.pattern_editor.mpc.overdub = !this.pattern_editor.mpc.overdub;
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            )
            .child(div().w(px(1.0)).h(px(14.0)).mx(px(2.0)).bg(rgba(if dark {
                0xffffff14
            } else {
                0x0f172a18
            })))
            .child(
                flat_control(ds, chop_open, ds.cyan)
                    .id("mpc-chop-open")
                    .h(px(22.0))
                    .px(px(8.0))
                    .gap(px(4.0))
                    .rounded(px(ds.radius_sm))
                    .text_size(px(10.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(if chop_open { ds.text } else { ds.cyan }))
                    .tooltip(move |window, cx| Tooltip::new(tip_chop).build(window, cx))
                    .when(chop_open, |el| el.child(led_dot(ds.cyan, 4.5, true)))
                    .child(self.tr("mpc.chop"))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.pattern_editor.mpc.chop_drawer =
                                !this.pattern_editor.mpc.chop_drawer;
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    )
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(|this, _, _, cx| {
                            this.chop_sample_dialog(false, cx);
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            );

        let control_bar = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(6.0))
            .px(px(12.0))
            .py(px(8.0))
            .flex_shrink_0()
            .bg(rgb(ds.panel_dark))
            .border_b_1()
            .border_color(rgba(if dark { 0xffffff0d } else { 0x0f172a12 }))
            .child(bank_cap)
            .child(levels_cap)
            .child(repeat_cap)
            .child(chop_cap);

        // Centered 4×4 grid of 16 MPC Pads
        let mut grid = div()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .w_full()
            .max_w(px(760.0))
            .mx_auto()
            .p(px(12.0))
            .flex()
            .flex_col()
            .gap(px(8.0));

        for visual_row in MPC_VISUAL_ROWS {
            let mut row_el = div().flex_1().min_h(px(60.0)).flex().gap(px(8.0));
            for pad in visual_row {
                row_el = row_el.child(self.render_mpc_pad_tile(pad, cx));
            }
            grid = grid.child(row_el);
        }

        // Footer with quick keyboard guide and selected piece
        let selected_lane = mpc.lane_for_pad(mpc.selected_pad);
        let selected_piece = pieces.get(selected_lane);
        let no_choke = self.tr("mpc.no_choke");
        let selected_label = selected_piece.map_or_else(
            || self.tr("mpc.no_pad_loaded").into(),
            |p| {
                let choke = p
                    .choke_group
                    .map_or_else(|| no_choke.into(), |g| format!("Choke G{g}"));
                format!(
                    "Pad {}{:02}: {} · {} · {} · {choke}",
                    MpcState::bank_label(mpc.bank),
                    mpc.selected_pad + 1,
                    p.name,
                    note_name(p.base_note()),
                    p.sampler.pad_mode().label()
                )
            },
        );
        let footer = div()
            .flex_shrink_0()
            .px(px(14.0))
            .py(px(6.0))
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap(px(8.0))
            .bg(rgb(ds.panel))
            .border_t_1()
            .border_color(rgba(if dark { 0xffffff0d } else { 0x0f172a12 }))
            .font_family("monospace")
            .text_size(px(10.0))
            .child(div().text_color(rgb(ds.text)).child(selected_label))
            .child(
                div()
                    .text_color(rgb(ds.muted))
                    .child(self.tr("mpc.footer_keys")),
            );

        div()
            .id("drum-mpc-pads")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .overflow_hidden()
            .bg(rgb(ds.bg))
            .child(control_bar)
            .when(mpc.chop_drawer, |root| {
                root.child(self.render_mpc_chop_drawer(cx))
            })
            .when_some(selected_piece, |root, piece| {
                root.child(self.render_mpc_sculpt_bar(piece, pieces.len() > 1, cx))
            })
            .child(
                div()
                    .id("drum-mpc-pads-scroll")
                    .flex_1()
                    .min_h_0()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .overflow_y_scroll()
                    .child(grid),
            )
            .child(footer)
    }

    fn render_mpc_chop_drawer(&self, cx: &mut Context<Self>) -> Div {
        let ds = &self.ds;
        let mpc = &self.pattern_editor.mpc;
        let dark = ds.is_dark();
        let selected_lane = mpc.lane_for_pad(mpc.selected_pad);
        let has_selected_sample = self
            .pattern_editor
            .session
            .kit
            .pieces
            .get(selected_lane)
            .is_some_and(|p| !p.layers.is_empty());
        let has_kit = !self.pattern_editor.session.kit.pieces.is_empty();
        let tip_chop_file = self.tr("mpc.chop_file_tooltip");
        let tip_rechop = self.tr("mpc.chop_rechop_tooltip");
        let tip_seq = self.tr("mpc.chop_sequence_tooltip");
        let tip_stutter = self.tr("mpc.chop_stutter_tooltip");

        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(6.0))
            .px(px(12.0))
            .py(px(6.0))
            .flex_shrink_0()
            .bg(rgb(ds.panel))
            .border_b_1()
            .border_color(rgba(if dark { 0xffffff0d } else { 0x0f172a12 }))
            .child(
                div()
                    .text_size(px(9.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(ds.cyan))
                    .child(self.tr("mpc.chop_slices_label")),
            )
            .children([4usize, 8, 16].into_iter().map(|n| {
                let active = mpc.chop_slices == n;
                flat_control(ds, active, ds.orange)
                    .id(("mpc-chop-slices", n))
                    .h(px(21.0))
                    .px(px(7.0))
                    .rounded(px(ds.radius_sm))
                    .font_family("monospace")
                    .text_size(px(10.0))
                    .text_color(rgb(if active { ds.text } else { ds.muted }))
                    .child(format!("{n}"))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.pattern_editor.mpc.chop_slices = n;
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    )
            }))
            .child(
                flat_control(ds, mpc.chop_transients, ds.cyan)
                    .id("mpc-chop-transients")
                    .h(px(21.0))
                    .px(px(7.0))
                    .rounded(px(ds.radius_sm))
                    .text_size(px(10.0))
                    .text_color(rgb(if mpc.chop_transients {
                        ds.text
                    } else {
                        ds.muted
                    }))
                    .child(self.tr("mpc.chop_transients"))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.pattern_editor.mpc.chop_transients = true;
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            )
            .child(
                flat_control(ds, !mpc.chop_transients, ds.cyan)
                    .id("mpc-chop-equal")
                    .h(px(21.0))
                    .px(px(7.0))
                    .rounded(px(ds.radius_sm))
                    .text_size(px(10.0))
                    .text_color(rgb(if !mpc.chop_transients {
                        ds.text
                    } else {
                        ds.muted
                    }))
                    .child(self.tr("mpc.chop_grid"))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.pattern_editor.mpc.chop_transients = false;
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            )
            .child(div().w(px(1.0)).h(px(13.0)).bg(rgb(ds.border)))
            .children(DrumPadMode::ALL.into_iter().map(|mode| {
                let active = mpc.chop_mode == mode;
                flat_control(ds, active, ds.accent)
                    .id(("mpc-chop-mode", mode as usize))
                    .h(px(21.0))
                    .px(px(7.0))
                    .rounded(px(ds.radius_sm))
                    .text_size(px(10.0))
                    .text_color(rgb(if active { ds.text } else { ds.muted }))
                    .child(mode.label())
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.pattern_editor.mpc.chop_mode = mode;
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    )
            }))
            .child(
                flat_control(ds, mpc.chop_reverse, ds.warning)
                    .id("mpc-chop-rev")
                    .h(px(21.0))
                    .px(px(7.0))
                    .rounded(px(ds.radius_sm))
                    .text_size(px(10.0))
                    .text_color(rgb(if mpc.chop_reverse { ds.text } else { ds.muted }))
                    .child("Rev")
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.pattern_editor.mpc.chop_reverse =
                                !this.pattern_editor.mpc.chop_reverse;
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            )
            .child(
                flat_control(ds, mpc.chop_choke, ds.warning)
                    .id("mpc-chop-choke")
                    .h(px(21.0))
                    .px(px(7.0))
                    .rounded(px(ds.radius_sm))
                    .text_size(px(10.0))
                    .text_color(rgb(if mpc.chop_choke { ds.text } else { ds.muted }))
                    .child("Choke")
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.pattern_editor.mpc.chop_choke =
                                !this.pattern_editor.mpc.chop_choke;
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            )
            .child(div().w(px(1.0)).h(px(13.0)).bg(rgb(ds.border)))
            .child(
                flat_control(ds, true, ds.cyan)
                    .id("mpc-chop-file-btn")
                    .h(px(21.0))
                    .px(px(8.0))
                    .rounded(px(ds.radius_sm))
                    .text_size(px(10.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(ds.text))
                    .tooltip(move |window, cx| Tooltip::new(tip_chop_file).build(window, cx))
                    .child(self.tr("mpc.chop_open_file"))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.chop_sample_dialog(false, cx);
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    )
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(|this, _, _, cx| {
                            this.chop_sample_dialog(true, cx);
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            )
            .when(has_selected_sample, |bar| {
                bar.child(
                    flat_control(ds, false, ds.orange)
                        .id("mpc-rechop-current")
                        .h(px(21.0))
                        .px(px(8.0))
                        .rounded(px(ds.radius_sm))
                        .text_size(px(10.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(ds.orange))
                        .tooltip(move |window, cx| Tooltip::new(tip_rechop).build(window, cx))
                        .child(self.tr("mpc.chop_rechop"))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                this.rechop_selected_mpc_sample(true, cx);
                                cx.stop_propagation();
                                cx.notify();
                            }),
                        ),
                )
            })
            .when(has_kit, |bar| {
                bar.child(
                    flat_control(ds, false, ds.accent)
                        .id("mpc-seq-slices")
                        .h(px(21.0))
                        .px(px(8.0))
                        .rounded(px(ds.radius_sm))
                        .text_size(px(10.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(ds.text))
                        .tooltip(move |window, cx| Tooltip::new(tip_seq).build(window, cx))
                        .child(self.tr("mpc.chop_sequence"))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                this.generate_chop_sequence(false, false);
                                cx.stop_propagation();
                                cx.notify();
                            }),
                        )
                        .on_mouse_down(
                            MouseButton::Right,
                            cx.listener(|this, _, _, cx| {
                                this.generate_chop_sequence(true, false);
                                cx.stop_propagation();
                                cx.notify();
                            }),
                        ),
                )
                .child(
                    flat_control(ds, false, ds.accent)
                        .id("mpc-seq-stutter")
                        .h(px(21.0))
                        .px(px(8.0))
                        .rounded(px(ds.radius_sm))
                        .text_size(px(10.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(ds.muted))
                        .tooltip(move |window, cx| Tooltip::new(tip_stutter).build(window, cx))
                        .child(self.tr("mpc.chop_stutter"))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                this.generate_chop_sequence(false, true);
                                cx.stop_propagation();
                                cx.notify();
                            }),
                        ),
                )
            })
    }

    fn render_mpc_sculpt_bar(
        &self,
        piece: &DrumPiece,
        multiple_pieces: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let ds = &self.ds;
        let dark = ds.is_dark();
        let id = piece.id;
        let mode = piece.sampler.pad_mode();
        let filter_on = piece.sampler.filter;
        let filter_lbl = if !filter_on {
            "Flt: Off"
        } else {
            match piece.sampler.filter_mode {
                FilterMode::LowPass => "Flt: LP",
                FilterMode::HighPass => "Flt: HP",
                FilterMode::BandPass => "Flt: BP",
            }
        };
        let tip_apply_all = self.tr("mpc.sculpt_apply_all_tooltip");
        let cut = piece.sampler.get(CUTOFF);
        let cut_lbl = if cut >= 1000.0 {
            format!("{:.1}k", cut / 1000.0)
        } else {
            format!("{cut:.0}Hz")
        };

        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(5.0))
            .px(px(12.0))
            .py(px(5.0))
            .flex_shrink_0()
            .bg(rgb(blend_color(ds.panel_dark, ds.panel, 55)))
            .border_b_1()
            .border_color(rgba(if dark { 0xffffff0d } else { 0x0f172a12 }))
            .child(
                div()
                    .max_w(px(120.0))
                    .truncate()
                    .text_size(px(10.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(ds.text))
                    .child(piece.name.clone()),
            )
            .children(DrumPadMode::ALL.into_iter().map(|m| {
                let active = mode == m;
                flat_control(ds, active, ds.cyan)
                    .id(("mpc-pad-mode", m as usize))
                    .h(px(21.0))
                    .px(px(7.0))
                    .gap(px(4.0))
                    .rounded(px(ds.radius_sm))
                    .text_size(px(10.0))
                    .font_weight(if active {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::MEDIUM
                    })
                    .text_color(rgb(if active { ds.text } else { ds.muted }))
                    .when(active, |el| el.child(led_dot(ds.cyan, 4.0, true)))
                    .child(m.label())
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.apply_pattern_action(PatternAction::SetPadMode {
                                piece: id,
                                mode: m,
                            });
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    )
            }))
            .child(
                flat_control(ds, piece.sampler.reverse, ds.warning)
                    .id("mpc-pad-rev")
                    .h(px(21.0))
                    .px(px(7.0))
                    .rounded(px(ds.radius_sm))
                    .text_size(px(10.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(if piece.sampler.reverse {
                        ds.text
                    } else {
                        ds.muted
                    }))
                    .child("Rev")
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.apply_pattern_action(PatternAction::ToggleReverse(id));
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            )
            .child(
                flat_control(ds, piece.sampler.choke, ds.orange)
                    .id("mpc-pad-choke")
                    .h(px(21.0))
                    .px(px(6.0))
                    .rounded(px(ds.radius_sm))
                    .text_size(px(10.0))
                    .text_color(rgb(if piece.sampler.choke {
                        ds.text
                    } else {
                        ds.muted
                    }))
                    .child("Cut")
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.apply_pattern_action(PatternAction::RetriggerChoke(id));
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            )
            .child(
                flat_control(ds, filter_on, ds.accent)
                    .id("mpc-pad-filter")
                    .h(px(21.0))
                    .px(px(7.0))
                    .rounded(px(ds.radius_sm))
                    .text_size(px(10.0))
                    .text_color(rgb(if filter_on { ds.text } else { ds.muted }))
                    .child(filter_lbl)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.apply_pattern_action(PatternAction::CycleFilterMode(id));
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            )
            .child(self.render_mpc_sculpt_param_pill(
                piece,
                "Tune",
                TUNE,
                format!("{:+.1}st", piece.sampler.get(TUNE)),
                0.0,
                0.25,
                false,
                cx,
            ))
            .child(self.render_mpc_sculpt_param_pill(
                piece,
                "Start",
                START,
                format!("{:.1}%", piece.sampler.get(START)),
                0.0,
                0.2,
                false,
                cx,
            ))
            .child(self.render_mpc_sculpt_param_pill(
                piece,
                "End",
                END,
                format!("{:.1}%", piece.sampler.get(END)),
                100.0,
                0.2,
                false,
                cx,
            ))
            .child(self.render_mpc_sculpt_param_pill(
                piece,
                "Drop",
                PITCH_ENV,
                format!("{:+.0}st", piece.sampler.get(PITCH_ENV)),
                0.0,
                1.0,
                false,
                cx,
            ))
            .child(
                self.render_mpc_sculpt_param_pill(
                    piece, "Hz", CUTOFF, cut_lbl, 20000.0, 0.0, true, cx,
                ),
            )
            .child(self.render_mpc_sculpt_param_pill(
                piece,
                "Res",
                RESONANCE,
                format!("{:.1}", piece.sampler.get(RESONANCE)),
                0.0,
                0.5,
                false,
                cx,
            ))
            .child(div().w(px(1.0)).h(px(13.0)).bg(rgb(ds.border)))
            .children(PadFxPreset::ALL.into_iter().map(|preset| {
                flat_control(ds, false, ds.cyan)
                    .id(("mpc-fx-preset", preset as usize))
                    .h(px(21.0))
                    .px(px(6.0))
                    .rounded(px(ds.radius_sm))
                    .text_size(px(9.5))
                    .text_color(rgb(ds.muted))
                    .child(preset.label())
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.apply_pattern_action(PatternAction::ApplyPadFx {
                                piece: id,
                                preset,
                            });
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    )
            }))
            .when(multiple_pieces, |bar| {
                bar.child(
                    flat_control(ds, false, ds.orange)
                        .id("mpc-apply-all-chops")
                        .h(px(21.0))
                        .px(px(7.0))
                        .rounded(px(ds.radius_sm))
                        .text_size(px(9.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(ds.orange))
                        .tooltip(move |window, cx| Tooltip::new(tip_apply_all).build(window, cx))
                        .child(self.tr("mpc.sculpt_apply_all"))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                this.apply_pattern_action(PatternAction::ApplyChopSettingsToKit(
                                    id,
                                ));
                                cx.stop_propagation();
                                cx.notify();
                            }),
                        ),
                )
            })
    }

    #[allow(clippy::too_many_arguments)]
    fn render_mpc_sculpt_param_pill(
        &self,
        piece: &DrumPiece,
        tag: &'static str,
        param: usize,
        display: String,
        default_val: f32,
        fine_step: f32,
        is_log: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let ds = &self.ds;
        let dark = ds.is_dark();
        let id = piece.id;
        let val = piece.sampler.get(param);
        let frac = piece.sampler.fraction(param);
        let coarse_step = match param {
            TUNE => 1.0,
            PITCH_ENV => 2.0,
            _ => 1.5,
        };
        div()
            .id(("mpc-sculpt-param", param))
            .h(px(21.0))
            .px(px(6.0))
            .rounded(px(ds.radius_sm))
            .bg(rgb(ds.panel_dark))
            .border_1()
            .border_color(rgba(if dark { 0xffffff14 } else { 0x0f172a18 }))
            .flex()
            .items_center()
            .gap(px(4.0))
            .cursor(CursorStyle::ResizeUpDown)
            .font_family("monospace")
            .text_size(px(9.5))
            .tooltip(|window, cx| {
                Tooltip::new("Scroll to adjust · Shift: fine · Double-click: reset")
                    .build(window, cx)
            })
            .child(div().text_color(rgb(ds.muted)).child(tag))
            .child(div().text_color(rgb(ds.cyan)).child(display))
            .on_scroll(cx.listener(move |this, event: &gpui::ScrollEvent, _, cx| {
                let delta = f32::from(event.delta.pixel_delta(px(16.0)).y);
                if delta != 0.0 {
                    let dir = delta.signum();
                    let adjusted = if is_log {
                        let scale = if event.modifiers.shift { 0.008 } else { 0.03 };
                        SamplerParams::value_at(param, frac + dir * scale)
                    } else {
                        let step = if event.modifiers.shift {
                            fine_step
                        } else {
                            coarse_step
                        };
                        val + dir * step
                    };
                    this.apply_pattern_action(PatternAction::SampleParam {
                        piece: id,
                        param,
                        value: adjusted,
                    });
                    cx.stop_propagation();
                    cx.notify();
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &gpui::MouseDownEvent, _, cx| {
                    if event.click_count == 2 {
                        this.apply_pattern_action(PatternAction::SampleParam {
                            piece: id,
                            param,
                            value: default_val,
                        });
                        cx.stop_propagation();
                        cx.notify();
                    }
                }),
            )
    }

    fn render_mpc_pad_tile(&self, pad: usize, cx: &mut Context<Self>) -> Stateful<Div> {
        let ds = &self.ds;
        let dark = ds.is_dark();
        let editor = &self.pattern_editor;
        let mpc = &editor.mpc;
        let bank_lbl = MpcState::bank_label(mpc.bank);
        let key_lbl = MPC_KEY_LABELS[pad];
        let midi_lbl = note_name(36 + pad as u8);
        let lane = mpc.lane_for_pad(pad);
        let direct_piece = editor.session.kit.pieces.get(lane);
        let resolved = editor.resolve_mpc_pad(pad, 112);
        let active_piece = resolved.and_then(|(l, _, _, _)| editor.session.kit.pieces.get(l));
        let loaded = active_piece.is_some();
        let is_selected = mpc.selected_pad == pad && mpc.sixteen_levels == SixteenLevelsMode::Off;
        let is_held = mpc.held.is_some_and(|h| h.pad == pad);
        let flash = mpc
            .pad_flash_alpha(pad)
            .max(if is_held { 0.85 } else { 0.0 });
        let peak = direct_piece.map_or(0.0, |p| self.mpc_piece_peak(p.id));

        // MPC-style per-row colors (bottom: warm accent/orange, middle: cyan/accent, top: green/warning)
        let row_colors = [ds.accent, ds.orange, ds.cyan, ds.warning];
        let pad_color = match mpc.sixteen_levels {
            SixteenLevelsMode::Off => row_colors[(pad / 4) % row_colors.len()],
            SixteenLevelsMode::Velocity => ds.warning,
            SixteenLevelsMode::Pitch => ds.cyan,
        };

        let base_bg = if loaded {
            let idle = blend_color(ds.panel, pad_color, if is_selected { 22 } else { 10 });
            if flash > 0.01 {
                blend_color(idle, pad_color, (flash * 75.0).round() as u32)
            } else {
                idle
            }
        } else {
            ds.panel_dark
        };

        let border_col = if flash > 0.05 {
            pad_color
        } else if is_selected && loaded {
            blend_color(pad_color, ds.text, 24)
        } else if loaded {
            blend_color(ds.border, pad_color, 45)
        } else {
            ds.border
        };

        let empty_pad_lbl = self.tr("mpc.empty_pad");
        let no_base_lbl = self.tr("mpc.no_base_pad");
        let remove_pad_tip = self.tr("mpc.remove_pad_tooltip");
        let title = match mpc.sixteen_levels {
            SixteenLevelsMode::Off => direct_piece
                .map(|p| p.name.clone())
                .unwrap_or_else(|| empty_pad_lbl.into()),
            SixteenLevelsMode::Velocity => {
                let vel = (16 + (pad as u32 * 111) / 15).clamp(1, 127);
                active_piece.map_or_else(|| no_base_lbl.into(), |_| format!("Vel {vel}"))
            }
            SixteenLevelsMode::Pitch => {
                let semi = pad as i16 - 7;
                active_piece.map_or_else(|| no_base_lbl.into(), |_| format!("{semi:+} st"))
            }
        };

        let subtitle = match mpc.sixteen_levels {
            SixteenLevelsMode::Off => direct_piece.map(|p| {
                let mode_tag = p.sampler.pad_mode().short_label();
                let rev_tag = if p.sampler.reverse { " · REV" } else { "" };
                let flt_tag = if p.sampler.filter {
                    match p.sampler.filter_mode {
                        FilterMode::LowPass => " · LP",
                        FilterMode::HighPass => " · HP",
                        FilterMode::BandPass => " · BP",
                    }
                } else {
                    ""
                };
                if let Some(g) = p.choke_group {
                    format!("G{g} · {midi_lbl} · {mode_tag}{rev_tag}{flt_tag}")
                } else {
                    format!("{midi_lbl} · {mode_tag}{rev_tag}{flt_tag}")
                }
            }),
            SixteenLevelsMode::Velocity | SixteenLevelsMode::Pitch => {
                active_piece.map(|p| p.name.clone())
            }
        };

        let cyan = ds.cyan;
        let show_remove = mpc.sixteen_levels == SixteenLevelsMode::Off && direct_piece.is_some();

        div()
            .id(("mpc-pad", pad))
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .rounded(px(10.0))
            .bg(rgb(base_bg))
            .border_2()
            .border_color(rgb(border_col))
            .shadow(panel_shadow(ds))
            .p(px(8.0))
            .flex()
            .flex_col()
            .justify_between()
            .cursor_pointer()
            .overflow_hidden()
            .drag_over::<ExplorerSampleDrag>(move |style, _, _, _| {
                style.border_2().border_color(rgb(cyan))
            })
            .on_drop(
                cx.listener(move |this, sample: &ExplorerSampleDrag, window, cx| {
                    cx.stop_propagation();
                    this.drop_sample_on_mpc_pad(pad, sample.path.clone(), window, cx);
                }),
            )
            .on_drop(
                cx.listener(move |this, files: &gpui::ExternalPaths, window, cx| {
                    cx.stop_propagation();
                    if let Some(path) = files.paths().first() {
                        this.drop_sample_on_mpc_pad(pad, path.clone(), window, cx);
                    }
                }),
            )
            // Bottom pad level/peak bar
            .when(loaded && (peak > 0.01 || flash > 0.05), |el| {
                let level = peak.max(flash * 0.9).clamp(0.0, 1.0);
                el.child(
                    div()
                        .absolute()
                        .left_0()
                        .right_0()
                        .bottom_0()
                        .h(px(3.5))
                        .bg(rgba(
                            (pad_color << 8) | ((level * 235.0).round() as u32).min(0xff),
                        )),
                )
            })
            // Top pad row: number + key + remove button
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(4.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(5.0))
                            .child(
                                div()
                                    .font_family("monospace")
                                    .text_size(px(10.0))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(rgb(if loaded { pad_color } else { ds.muted }))
                                    .child(format!("{bank_lbl}{:02}", pad + 1)),
                            )
                            .child(
                                div()
                                    .px(px(4.0))
                                    .py(px(1.0))
                                    .rounded(px(3.0))
                                    .bg(rgba(if dark { 0xffffff10 } else { 0x0f172a12 }))
                                    .font_family("monospace")
                                    .text_size(px(9.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(ds.muted))
                                    .child(key_lbl),
                            ),
                    )
                    .when(show_remove, |top| {
                        let danger = ds.danger;
                        top.child(
                            div()
                                .id(("mpc-pad-rm", pad))
                                .w(px(16.0))
                                .h(px(16.0))
                                .rounded(px(3.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_size(px(11.0))
                                .text_color(rgb(ds.muted))
                                .hover(move |s| {
                                    s.bg(rgba((danger << 8) | 0x26)).text_color(rgb(danger))
                                })
                                .tooltip(move |window, cx| {
                                    Tooltip::new(remove_pad_tip).build(window, cx)
                                })
                                .child("×")
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _, _, cx| {
                                        this.clear_mpc_pad(pad);
                                        cx.stop_propagation();
                                        cx.notify();
                                    }),
                                ),
                        )
                    }),
            )
            // Center: sample name or 16 Levels value
            .child(
                div()
                    .w_full()
                    .truncate()
                    .text_size(px(if loaded { 12.5 } else { 10.5 }))
                    .font_weight(if loaded {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::NORMAL
                    })
                    .text_color(rgb(if loaded { ds.text } else { ds.muted }))
                    .child(title),
            )
            // Pad footer: choke group / MIDI note, or base piece name in 16 Levels
            .child(
                div()
                    .w_full()
                    .truncate()
                    .font_family("monospace")
                    .text_size(px(9.5))
                    .text_color(rgb(ds.muted))
                    .child(subtitle.unwrap_or_else(|| midi_lbl.clone())),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| {
                    let has_piece = this.pattern_editor.resolve_mpc_pad(pad, 112).is_some();
                    if has_piece {
                        this.mpc_pad_press(pad, 114, None);
                    } else if this.pattern_editor.mpc.sixteen_levels == SixteenLevelsMode::Off {
                        this.pattern_editor.mpc.selected_pad = pad;
                        this.choose_drum_sample(DrumSampleTarget::NewPiece, cx);
                    }
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.mpc_pad_release();
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, _, _, cx| {
                    let lane = this.pattern_editor.mpc.lane_for_pad(pad);
                    if lane < this.pattern_editor.session.kit.pieces.len() {
                        this.pattern_editor.mpc.selected_pad = pad;
                        this.pattern_editor.cursor_lane = lane;
                        this.pattern_editor.inspector_open = true;
                    }
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
    }
}
