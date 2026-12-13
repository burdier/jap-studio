//! Chain mode, branch mixing and device controls.
use super::*;
use crate::ui::components::button::{choice_button, mix_badge};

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
        div().flex().items_center().gap(px(2.)).children(
            [
                (
                    false,
                    "→ Series",
                    "Series passes the signal through each item in order",
                ),
                (
                    true,
                    "∥ Parallel",
                    "Parallel sums the outputs of items receiving the same input",
                ),
            ]
            .map(|(parallel, label, tip)| {
                choice_button(ds, label, parallel == is_parallel, ds.focus_ink())
                    .id((prefix, container_id.0 as usize * 2 + usize::from(parallel)))
                    .tooltip(move |window, cx| Tooltip::new(tip).build(window, cx))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            if parallel != is_parallel
                                && let Err(e) = this
                                    .edit_fx(track_id, FxEdit::SetParallel(container_id, parallel))
                            {
                                this.status_message = e;
                            }
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    )
            }),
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
                    .text_size(px(ds.caption()))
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
                    .text_size(px(ds.caption()))
                    .text_color(rgb(ds.text))
                    .child(db_label),
            )
            .child(
                mix_badge(ds, true, mix.solo)
                    .id(ElementId::from(format!("{id_prefix}-solo-{}", child_id.0)))
                    .tooltip(|window, cx| Tooltip::new("Solo in parallel").build(window, cx))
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
    ds: &DesignSystem,
    id: impl Into<gpui::ElementId>,
    label: &'static str,
    tip: &'static str,
    color: u32,
) -> gpui::Stateful<Div> {
    flat_control(ds, false, color)
        .id(id)
        .h(px(18.0))
        .min_w(px(18.0))
        .px(px(4.0))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(3.0))
        .cursor_pointer()
        .text_size(px(ds.caption()))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgb(color))
        .hover(move |s| s.bg(rgba((color << 8) | 0x26)))
        .tooltip(move |window, cx| Tooltip::new(tip).build(window, cx))
        .child(label)
}
