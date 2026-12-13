//! 4×4 MPC pad surface with horizontal split: Pads 4×4 on the left,
//! interactive Visual Sample / Loop / Chop / FX Editor on the right.
mod chop;
mod editor;
mod fx_tab;
mod pad_tile;

use crate::ui::{
    DawApp, DesignSystem,
    components::button::{choice_button, choice_control, led_dot, toggle_badge},
    pattern_editor::{MPC_BANK_COUNT, MPC_PAD_COUNT, MpcState, NoteRepeatRate, SixteenLevelsMode},
};
use gpui::{
    Context, Div, FontWeight, MouseButton, Stateful, component::tooltip::Tooltip, div, prelude::*,
    px, rgb,
};

fn toolbar_group(ds: &DesignSystem) -> Div {
    div()
        .h(px(28.0))
        .px(px(6.0))
        .flex_shrink_0()
        .flex()
        .items_center()
        .gap(px(4.0))
        .rounded(px(5.0))
        .bg(rgb(ds.panel))
        .border_1()
        .border_color(rgb(ds.frame_border()))
}

impl DawApp {
    pub(super) fn render_mpc_pads(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let ds = &self.ds;
        let editor = &self.pattern_editor;
        let mpc = &editor.mpc;
        let pieces = &editor.session.kit.pieces;

        let control_bar = self.render_mpc_control_bar(cx);
        let pad_grid = self.render_mpc_pad_grid(cx);
        let visual_editor = self.render_mpc_editor(cx);

        let selected_lane = mpc.lane_for_pad(mpc.selected_pad);
        let selected_name = pieces
            .get(selected_lane)
            .map(|p| p.name.as_str())
            .unwrap_or("—");

        let footer = div()
            .w_full()
            .flex_shrink_0()
            .px(px(12.0))
            .py(px(4.0))
            .bg(rgb(ds.panel))
            .border_t_1()
            .border_color(rgb(ds.frame_border()))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(12.0))
            .text_size(px(10.0))
            .text_color(rgb(ds.muted))
            .child(div().font_family("monospace").truncate().child(format!(
                "{} {} · {} {:02} ({selected_name})",
                self.tr("mpc.bank"),
                MpcState::bank_label(mpc.bank),
                self.tr("mpc.pad"),
                mpc.selected_pad + 1,
            )))
            .child(div().truncate().child(self.tr("mpc.footer_keys")));

        div()
            .id("mpc-pads-view")
            .flex_1()
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_col()
            .bg(rgb(ds.bg))
            .child(control_bar)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .min_h_0()
                    .p(px(10.0))
                    .flex()
                    .gap(px(10.0))
                    .overflow_hidden()
                    // Left column: 4×4 Pads surface
                    .child(
                        div()
                            .w(px(392.0))
                            .min_w(px(320.0))
                            .flex_shrink_0()
                            .h_full()
                            .min_h_0()
                            .flex()
                            .flex_col()
                            .child(pad_grid),
                    )
                    // Right column: Interactive Visual Sample / Loop / Chop / FX Editor
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .min_h_0()
                            .flex()
                            .flex_col()
                            .overflow_hidden()
                            .child(visual_editor),
                    ),
            )
            .child(footer)
    }

    fn render_mpc_control_bar(&self, cx: &mut Context<Self>) -> Div {
        let ds = &self.ds;
        let mpc = &self.pattern_editor.mpc;
        let pieces = &self.pattern_editor.session.kit.pieces;

        let tip_full_level = self.tr("mpc.full_level_tooltip");
        let tip_16_off = self.tr("mpc.16lvl_off_tooltip");
        let tip_16_vel = self.tr("mpc.16lvl_vel_tooltip");
        let tip_16_pitch = self.tr("mpc.16lvl_pitch_tooltip");
        let tip_overdub = self.tr("mpc.overdub_tooltip");
        let tip_chop = self.tr("mpc.chop_tooltip");

        // 1. Banks A / B / C / D
        let mut bank_group = toolbar_group(ds).child(
            div()
                .px(px(3.0))
                .text_size(px(9.5))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(ds.muted))
                .child(self.tr("mpc.bank")),
        );
        for bank in 0..MPC_BANK_COUNT {
            let active = mpc.bank == bank;
            let has_pads = pieces.len() > bank * MPC_PAD_COUNT;
            let label = MpcState::bank_label(bank);
            bank_group = bank_group.child(
                choice_control(ds, active, ds.accent)
                    .id(("mpc-bank", bank))
                    .h(px(20.0))
                    .min_w(px(22.0))
                    .px(px(6.0))
                    .font_family("monospace")
                    .font_weight(FontWeight::BOLD)
                    .text_size(px(10.0))
                    .text_color(rgb(if active {
                        ds.text
                    } else if has_pads {
                        ds.text
                    } else {
                        ds.muted
                    }))
                    .child(label)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.pattern_editor.mpc.bank = bank;
                            let lane = this
                                .pattern_editor
                                .mpc
                                .lane_for_pad(this.pattern_editor.mpc.selected_pad);
                            if lane < this.pattern_editor.session.kit.pieces.len() {
                                this.pattern_editor.cursor_lane = lane;
                            }
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            );
        }

        // 2. Full Level
        let full_level = mpc.full_level;
        let full_level_btn = choice_control(ds, full_level, ds.warning)
            .id("mpc-full-level")
            .h(px(22.0))
            .px(px(8.0))
            .gap(px(5.0))
            .text_size(px(10.0))
            .font_weight(FontWeight::SEMIBOLD)
            .child(led_dot(
                if full_level { ds.warning } else { ds.muted },
                6.0,
                full_level,
            ))
            .child(self.tr("mpc.full_level"))
            .tooltip(move |window, cx| Tooltip::new(tip_full_level).build(window, cx))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.pattern_editor.mpc.full_level = !this.pattern_editor.mpc.full_level;
                    cx.stop_propagation();
                    cx.notify();
                }),
            );

        // 3. 16 Levels (Off / Vel / Pitch)
        let mut lvl_group = toolbar_group(ds).child(
            div()
                .px(px(3.0))
                .text_size(px(9.5))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(ds.muted))
                .child(self.tr("mpc.sixteen_levels")),
        );
        for (idx, (mode, tip)) in [
            (SixteenLevelsMode::Off, tip_16_off),
            (SixteenLevelsMode::Velocity, tip_16_vel),
            (SixteenLevelsMode::Pitch, tip_16_pitch),
        ]
        .into_iter()
        .enumerate()
        {
            let active = mpc.sixteen_levels == mode;
            let color = match mode {
                SixteenLevelsMode::Off => ds.accent,
                SixteenLevelsMode::Velocity => ds.warning,
                SixteenLevelsMode::Pitch => ds.cyan,
            };
            lvl_group = lvl_group.child(
                choice_button(ds, mode.label(), active, color)
                    .id(("mpc-16lvl", idx))
                    .tooltip(move |window, cx| Tooltip::new(tip).build(window, cx))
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

        // 4. Note Repeat (Off / 1/8 / 1/16 / 1/32 / 1/16T)
        let mut repeat_group = toolbar_group(ds).child(
            div()
                .px(px(3.0))
                .text_size(px(9.5))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(ds.muted))
                .child(self.tr("mpc.repeat")),
        );
        for (idx, rate) in NoteRepeatRate::ALL.into_iter().enumerate() {
            let active = mpc.note_repeat == rate;
            let accent = if rate == NoteRepeatRate::Off {
                ds.accent
            } else {
                ds.orange
            };
            repeat_group = repeat_group.child(
                choice_button(ds, rate.label(), active, accent)
                    .id(("mpc-repeat", idx))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.pattern_editor.mpc.note_repeat = rate;
                            this.sync_mpc_note_repeat_bpm();
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            );
        }

        // 5. Overdub & Chop Tab Quick Toggle
        let overdub = mpc.overdub;
        let overdub_btn = toggle_badge(ds, self.tr("mpc.overdub"), overdub, ds.danger)
            .id("mpc-overdub")
            .tooltip(move |window, cx| Tooltip::new(tip_overdub).build(window, cx))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.pattern_editor.mpc.overdub = !this.pattern_editor.mpc.overdub;
                    cx.stop_propagation();
                    cx.notify();
                }),
            );

        let chop_open = mpc.chop_drawer;
        let chop_btn = toggle_badge(ds, self.tr("mpc.chop"), chop_open, ds.orange)
            .id("mpc-chop-toggle")
            .tooltip(move |window, cx| Tooltip::new(tip_chop).build(window, cx))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.pattern_editor.mpc.chop_drawer = !this.pattern_editor.mpc.chop_drawer;
                    cx.stop_propagation();
                    cx.notify();
                }),
            );

        div()
            .w_full()
            .flex_shrink_0()
            .px(px(10.0))
            .py(px(6.0))
            .bg(rgb(ds.panel_dark))
            .border_b_1()
            .border_color(rgb(ds.frame_border()))
            .flex()
            .items_center()
            .flex_wrap()
            .gap(px(6.0))
            .child(bank_group)
            .child(toolbar_group(ds).child(full_level_btn))
            .child(lvl_group)
            .child(repeat_group)
            .child(toolbar_group(ds).child(overdub_btn).child(chop_btn))
    }
}
