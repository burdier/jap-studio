//! 4×4 MPC pad grid and individual pad tiles with unmistakable active selection.
use crate::ui::{
    DawApp,
    design::blend_color,
    explorer::ExplorerSampleDrag,
    pattern_editor::{
        DrumSampleTarget, MPC_KEY_LABELS, MPC_VISUAL_ROWS, MpcState, SixteenLevelsMode,
    },
};
use elevate::{devices::filter::FilterMode, musical::pitch::note_name};
use gpui::{
    Context, Div, FontWeight, MouseButton, Stateful, component::tooltip::Tooltip, div, prelude::*,
    px, rgb, rgba,
};

impl DawApp {
    pub(super) fn render_mpc_pad_grid(&self, cx: &mut Context<Self>) -> Div {
        let mut grid = div()
            .flex_1()
            .w_full()
            .min_h_0()
            .flex()
            .flex_col()
            .gap(px(6.0));
        for row_pads in MPC_VISUAL_ROWS {
            let mut row = div().flex_1().min_h(px(66.0)).w_full().flex().gap(px(6.0));
            for pad in row_pads {
                row = row.child(self.render_mpc_pad_tile(pad, cx));
            }
            grid = grid.child(row);
        }
        grid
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

        let row_colors = [ds.accent, ds.orange, ds.cyan, ds.warning];
        let pad_color = match mpc.sixteen_levels {
            SixteenLevelsMode::Off => row_colors[(pad / 4) % row_colors.len()],
            SixteenLevelsMode::Velocity => ds.warning,
            SixteenLevelsMode::Pitch => ds.cyan,
        };

        let base_bg = if loaded {
            let idle = blend_color(ds.panel, pad_color, if is_selected { 28 } else { 9 });
            if flash > 0.01 {
                blend_color(idle, pad_color, (flash * 78.0).round() as u32)
            } else {
                idle
            }
        } else if is_selected {
            blend_color(ds.panel_dark, ds.accent, 14)
        } else {
            ds.panel_dark
        };

        let border_col = if flash > 0.05 {
            pad_color
        } else if is_selected {
            if loaded { pad_color } else { ds.accent }
        } else if loaded {
            blend_color(ds.frame_border(), pad_color, 36)
        } else {
            ds.frame_border()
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
                    format!("G{g} · {mode_tag}{rev_tag}{flt_tag}")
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
            .rounded(px(6.0))
            .bg(rgb(base_bg))
            .border_2()
            .border_color(rgb(border_col))
            .p(px(6.0))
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
            // Top active accent bar when this pad is loaded in the Visual Editor
            .when(is_selected, |el| {
                el.child(
                    div()
                        .absolute()
                        .left_0()
                        .right_0()
                        .top_0()
                        .h(px(3.0))
                        .bg(rgb(if loaded { pad_color } else { ds.accent })),
                )
            })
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
            // Top row: pad ID + key badge + active dot / remove button
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(3.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(4.0))
                            .child(
                                div()
                                    .font_family("monospace")
                                    .text_size(px(9.5))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(rgb(if loaded { pad_color } else { ds.muted }))
                                    .child(format!("{bank_lbl}{:02}", pad + 1)),
                            )
                            .child(
                                div()
                                    .px(px(3.5))
                                    .py(px(0.5))
                                    .rounded(px(3.0))
                                    .bg(rgba(if dark { 0xffffff10 } else { 0x0f172a12 }))
                                    .font_family("monospace")
                                    .text_size(px(8.5))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(ds.muted))
                                    .child(key_lbl),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(2.0))
                            .when(is_selected && loaded, |row| {
                                row.child(
                                    div()
                                        .px(px(3.5))
                                        .py(px(0.5))
                                        .rounded(px(3.0))
                                        .bg(rgb(pad_color))
                                        .font_family("monospace")
                                        .text_size(px(7.5))
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(rgb(0x0b0e14))
                                        .child("ED"),
                                )
                            })
                            .when(show_remove, |top| {
                                let danger = ds.danger;
                                top.child(
                                    div()
                                        .id(("mpc-pad-rm", pad))
                                        .w(px(15.0))
                                        .h(px(15.0))
                                        .rounded(px(3.0))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .text_size(px(10.5))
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
                    ),
            )
            // Center: sample name or 16 Levels value
            .child(
                div()
                    .w_full()
                    .truncate()
                    .text_size(px(if loaded { 11.5 } else { 10.0 }))
                    .font_weight(if loaded {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::NORMAL
                    })
                    .text_color(rgb(if loaded { ds.text } else { ds.muted }))
                    .child(title),
            )
            // Bottom: mode/choke/filter tags
            .child(
                div()
                    .w_full()
                    .truncate()
                    .font_family("monospace")
                    .text_size(px(8.5))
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
