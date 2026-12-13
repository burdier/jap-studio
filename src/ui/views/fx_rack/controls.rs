//! Chain mode, branch mixing and device controls.
use super::*;

impl DawApp {
    pub(super) fn render_container_mode_switch(
        &self,
        track_id: TrackId,
        container_id: FxId,
        is_parallel: bool,
        prefix: &'static str,
        cx: &mut Context<Self>,
    ) -> Div {
        let ds = &self.ds;
        div()
            .flex()
            .items_center()
            .gap(px(2.0))
            .p(px(1.5))
            .rounded(px(4.0))
            .bg(rgb(ds.bg))
            .border_1()
            .border_color(rgb(ds.frame_border()))
            .child(
                div()
                    .id((prefix, container_id.0 as usize * 2))
                    .px(px(5.0))
                    .py(px(1.0))
                    .rounded(px(3.0))
                    .cursor_pointer()
                    .bg(rgba(if !is_parallel {
                        (ds.accent << 8) | 0x34
                    } else {
                        0x00000000
                    }))
                    .text_size(px(9.0))
                    .font_weight(if !is_parallel {
                        FontWeight::BOLD
                    } else {
                        FontWeight::MEDIUM
                    })
                    .text_color(rgb(if !is_parallel { ds.accent } else { ds.muted }))
                    .tooltip(|window, cx| {
                        Tooltip::new("Series: signal passes through items one after another")
                            .build(window, cx)
                    })
                    .child("→ Series")
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            if is_parallel
                                && let Err(e) =
                                    this.edit_fx(track_id, FxEdit::SetParallel(container_id, false))
                            {
                                this.status_message = e;
                            }
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            )
            .child(
                div()
                    .id((prefix, container_id.0 as usize * 2 + 1))
                    .px(px(5.0))
                    .py(px(1.0))
                    .rounded(px(3.0))
                    .cursor_pointer()
                    .bg(rgba(if is_parallel {
                        (ds.cyan << 8) | 0x34
                    } else {
                        0x00000000
                    }))
                    .text_size(px(9.0))
                    .font_weight(if is_parallel {
                        FontWeight::BOLD
                    } else {
                        FontWeight::MEDIUM
                    })
                    .text_color(rgb(if is_parallel { ds.cyan } else { ds.muted }))
                    .tooltip(|window, cx| {
                        Tooltip::new(
                            "Parallel: each item receives the same input and their outputs are summed",
                        )
                        .build(window, cx)
                    })
                    .child("∥ Parallel")
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            if !is_parallel
                                && let Err(e) =
                                    this.edit_fx(track_id, FxEdit::SetParallel(container_id, true))
                            {
                                this.status_message = e;
                            }
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            )
    }

    pub(super) fn render_parallel_mix_controls(
        &self,
        track_id: TrackId,
        parent_id: FxId,
        node: &FxNode,
        id_prefix: &'static str,
        cx: &mut Context<Self>,
    ) -> Div {
        let ds = &self.ds;
        let style = TreeStyle::from(ds);
        let child_id = node.id;
        let mix = node.branch_mix;
        let peak = 10f32.powf(f32::from(BranchMix::MAX) / 200.);
        let fraction = (mix.gain(false) / peak).sqrt();
        let db_label = if mix.db10 == BranchMix::MIN {
            "−∞ dB".to_string()
        } else {
            format!("{:+.1} dB", f32::from(mix.db10) / 10.0)
        };
        let on_set = Rc::new(cx.listener(move |this, &f: &f32, _, cx| {
            let db10 = if f <= 0. {
                BranchMix::MIN
            } else {
                ((200. * (peak * f * f).log10()).round() as i16)
                    .clamp(BranchMix::MIN + 1, BranchMix::MAX)
            };
            let changed = this
                .fx_chain(track_id)
                .and_then(|c| c.find(child_id))
                .is_some_and(|n| n.branch_mix.db10 != db10);
            if changed {
                if let Err(e) =
                    this.edit_fx(track_id, FxEdit::BranchLevel(parent_id, child_id, db10))
                {
                    this.status_message = e;
                }
                cx.notify();
            }
        }));
        let on_reset = Rc::new(cx.listener(move |this, _: &(), _, cx| {
            let _ = this.edit_fx(track_id, FxEdit::BranchLevel(parent_id, child_id, 0));
            cx.notify();
        }));
        div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .px(px(8.0))
            .py(px(4.0))
            .bg(rgb(ds.panel))
            .border_b_1()
            .border_color(rgb(ds.frame_border()))
            .child(
                div()
                    .text_size(px(9.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(ds.cyan))
                    .child("Vol"),
            )
            .child(div().flex_1().min_w_0().child(slider_bar(
                style,
                ds.cyan,
                ElementId::from((id_prefix, child_id.0 as usize)),
                fraction,
                on_set,
                on_reset,
            )))
            .child(
                div()
                    .w(px(50.0))
                    .font_family("monospace")
                    .text_size(px(9.5))
                    .text_color(rgb(ds.text))
                    .child(db_label),
            )
            .child(
                div()
                    .id(ElementId::from(format!("{id_prefix}-solo-{}", child_id.0)))
                    .h(px(18.0))
                    .px(px(6.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(3.0))
                    .cursor_pointer()
                    .bg(rgb(if mix.solo { ds.warning } else { ds.panel_dark }))
                    .border_1()
                    .border_color(rgb(if mix.solo {
                        ds.warning
                    } else {
                        ds.frame_border()
                    }))
                    .text_size(px(9.5))
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(if mix.solo { ds.bg } else { ds.muted }))
                    .tooltip(|window, cx| Tooltip::new("Solo in parallel").build(window, cx))
                    .child("S")
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            if let Err(e) =
                                this.edit_fx(track_id, FxEdit::BranchSolo(parent_id, child_id))
                            {
                                this.status_message = e;
                            }
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            )
    }
}
pub(super) fn card_icon_btn(
    _ds: &DesignSystem,
    id: impl Into<gpui::ElementId>,
    label: &'static str,
    tip: &'static str,
    color: u32,
) -> gpui::Stateful<Div> {
    div()
        .id(id)
        .h(px(18.0))
        .min_w(px(18.0))
        .px(px(4.0))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(3.0))
        .cursor_pointer()
        .text_size(px(9.5))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgb(color))
        .hover(move |s| s.bg(rgba((color << 8) | 0x26)))
        .tooltip(move |window, cx| Tooltip::new(tip).build(window, cx))
        .child(label)
}
