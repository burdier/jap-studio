//! Visual Chop Slicer tab inside the right-hand MPC editor.
use crate::ui::{
    DawApp, DesignSystem,
    components::button::{choice_button, choice_control, toggle_badge},
};
use elevate::devices::sampler::DrumPadMode;
use gpui::{
    Context, Div, FontWeight, MouseButton, component::tooltip::Tooltip, div, prelude::*, px, rgb,
    rgba,
};

fn section_label(ds: &DesignSystem, text: impl Into<gpui::SharedString>) -> Div {
    div()
        .text_size(px(9.5))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgb(ds.muted))
        .child(text.into())
}

impl DawApp {
    pub(super) fn render_mpc_chop_tab(&self, has_source: bool, cx: &mut Context<Self>) -> Div {
        let ds = &self.ds;
        let mpc = &self.pattern_editor.mpc;

        // 1. Slice count (4 / 8 / 16) + Detection mode (Transients / Grid)
        let mut slice_row = div()
            .flex()
            .items_center()
            .flex_wrap()
            .gap(px(5.0))
            .child(section_label(ds, self.tr("mpc.chop_slices_label")));
        for slices in [4usize, 8, 16] {
            let active = mpc.chop_slices == slices;
            slice_row = slice_row.child(
                choice_button(ds, format!("{slices}"), active, ds.orange)
                    .id(("mpc-chop-slices", slices))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.pattern_editor.mpc.chop_slices = slices;
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            );
        }

        let transients = mpc.chop_transients;
        slice_row = slice_row
            .child(div().w(px(6.0)))
            .child(
                choice_button(ds, self.tr("mpc.chop_transients"), transients, ds.cyan)
                    .id("mpc-chop-transients")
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
                choice_button(ds, self.tr("mpc.chop_grid"), !transients, ds.cyan)
                    .id("mpc-chop-grid")
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.pattern_editor.mpc.chop_transients = false;
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            );

        // 2. Default behavior applied to newly sliced pads
        let mut defaults_row = div()
            .flex()
            .items_center()
            .flex_wrap()
            .gap(px(4.0))
            .child(section_label(ds, self.tr("mpc.chop_defaults")));
        for (idx, mode) in DrumPadMode::ALL.into_iter().enumerate() {
            let active = mpc.chop_mode == mode;
            defaults_row = defaults_row.child(
                choice_button(ds, mode.label(), active, ds.accent)
                    .id(("mpc-chop-mode", idx))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.pattern_editor.mpc.chop_mode = mode;
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            );
        }
        let chop_rev = mpc.chop_reverse;
        let chop_choke = mpc.chop_choke;
        defaults_row = defaults_row
            .child(
                toggle_badge(ds, self.tr("mpc.rev"), chop_rev, ds.orange)
                    .id("mpc-chop-rev")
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
                toggle_badge(ds, self.tr("mpc.choke"), chop_choke, ds.warning)
                    .id("mpc-chop-choke")
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.pattern_editor.mpc.chop_choke =
                                !this.pattern_editor.mpc.chop_choke;
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            );

        // 3. Slice & Sequence Actions
        let tip_open = self.tr("mpc.chop_file_tooltip");
        let tip_rechop = self.tr("mpc.chop_rechop_tooltip");
        let tip_seq = self.tr("mpc.chop_sequence_tooltip");
        let tip_rev_seq = self.tr("mpc.rev_seq_tooltip");
        let tip_stutter = self.tr("mpc.chop_stutter_tooltip");

        let open_btn = choice_control(ds, true, ds.orange)
            .id("mpc-chop-open")
            .h(px(26.0))
            .px(px(10.0))
            .text_size(px(10.5))
            .font_weight(FontWeight::SEMIBOLD)
            .child(self.tr("mpc.chop_open_file"))
            .tooltip(move |window, cx| Tooltip::new(tip_open).build(window, cx))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.chop_sample_dialog(false, cx);
                    cx.stop_propagation();
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, _, _, cx| {
                    this.chop_sample_dialog(true, cx);
                    cx.stop_propagation();
                }),
            );

        let rechop_btn = choice_control(ds, has_source, ds.cyan)
            .id("mpc-chop-rechop")
            .h(px(26.0))
            .px(px(10.0))
            .text_size(px(10.5))
            .font_weight(FontWeight::SEMIBOLD)
            .child(self.tr("mpc.chop_rechop"))
            .tooltip(move |window, cx| Tooltip::new(tip_rechop).build(window, cx))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.rechop_selected_mpc_sample(true, cx);
                    cx.stop_propagation();
                    cx.notify();
                }),
            );

        let seq_btn = choice_control(ds, false, ds.accent)
            .id("mpc-chop-seq")
            .h(px(26.0))
            .px(px(9.0))
            .text_size(px(10.0))
            .child(self.tr("mpc.chop_sequence"))
            .tooltip(move |window, cx| Tooltip::new(tip_seq).build(window, cx))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.generate_chop_sequence(false, false);
                    cx.stop_propagation();
                    cx.notify();
                }),
            );

        let rev_seq_btn = choice_control(ds, false, ds.accent)
            .id("mpc-chop-rev-seq")
            .h(px(26.0))
            .px(px(9.0))
            .text_size(px(10.0))
            .child(self.tr("mpc.rev_seq"))
            .tooltip(move |window, cx| Tooltip::new(tip_rev_seq).build(window, cx))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.generate_chop_sequence(true, false);
                    cx.stop_propagation();
                    cx.notify();
                }),
            );

        let stutter_btn = choice_control(ds, false, ds.accent)
            .id("mpc-chop-stutter")
            .h(px(26.0))
            .px(px(9.0))
            .text_size(px(10.0))
            .child(self.tr("mpc.chop_stutter"))
            .tooltip(move |window, cx| Tooltip::new(tip_stutter).build(window, cx))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.generate_chop_sequence(false, true);
                    cx.stop_propagation();
                    cx.notify();
                }),
            );

        let actions_row = div()
            .flex()
            .items_center()
            .flex_wrap()
            .gap(px(6.0))
            .child(open_btn)
            .child(rechop_btn)
            .child(div().w(px(6.0)))
            .child(seq_btn)
            .child(rev_seq_btn)
            .child(stutter_btn);

        div()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .p(px(10.0))
            .rounded(px(5.0))
            .bg(rgb(ds.panel))
            .border_1()
            .border_color(rgb(ds.frame_border()))
            .child(
                div()
                    .text_size(px(10.0))
                    .text_color(rgb(ds.muted))
                    .child(self.tr("mpc.chop_visual_hint")),
            )
            .child(slice_row)
            .child(defaults_row)
            .child(
                div()
                    .pt(px(4.0))
                    .border_t_1()
                    .border_color(rgba((ds.frame_border() << 8) | 0x80))
                    .child(actions_row),
            )
    }
}
