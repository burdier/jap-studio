//! Piano order from the player's seat. Click a pedal to latch, or set
//! partial travel on the two graduated strips. Reuse the knob drag handler.
use super::*;
use crate::instruments::piano_params::{ParamId, spec_of};

impl DawApp {
    pub(super) fn choppin_pedals(
        &self,
        ds: &crate::ui::DesignSystem,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap(px(3.))
            .px(px(6.))
            .py(px(5.))
            .rounded_md()
            .bg(rgb(ds.bg))
            .children(
                [
                    (SoftPedal, "choppin.soft"),
                    (Sostenuto, "choppin.sostenuto"),
                    (Sustain, "choppin.damper"),
                ]
                .map(|(id, hint)| {
                    let spec = spec_of(id);
                    let value = self.instrument.playing_value(id);
                    let engaged = if id == Sostenuto {
                        value >= 0.5
                    } else {
                        value > 0.
                    };
                    let readout = spec.display(value);
                    let hint = self.tr(hint);
                    let (ink, paper) = if engaged {
                        (ds.panel, ds.text)
                    } else {
                        (ds.text, ds.panel)
                    };
                    div()
                        .flex()
                        .flex_col()
                        .items_center()
                        .w(px(72.))
                        .gap(px(3.))
                        .child(
                            div()
                                .id(("choppin-pedal", id as usize))
                                .cursor_pointer()
                                .flex()
                                .flex_col()
                                .items_center()
                                .justify_center()
                                .rounded_md()
                                .w_full()
                                .h(px(35.))
                                .bg(rgb(paper))
                                .text_color(rgb(ink))
                                .border_1()
                                .border_color(rgb(if engaged { paper } else { ds.border }))
                                .hover(|s| s.border_color(rgb(ds.orange)))
                                .child(spec.label)
                                .child(
                                    div()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_size(px(10.))
                                        .child(readout),
                                )
                                .tooltip(move |w, cx| {
                                    gpui::component::tooltip::Tooltip::new(hint).build(w, cx)
                                })
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _, _, cx| {
                                        if !this.learn_piano_param(id) {
                                            this.set_piano_param(
                                                id,
                                                if this.instrument.param(id) > 0. {
                                                    0.
                                                } else {
                                                    1.
                                                },
                                            );
                                            this.refresh_project_dirty();
                                        }
                                        cx.stop_propagation();
                                        cx.notify();
                                    }),
                                ),
                        )
                        .child(self.pedal_travel(id, value, ds, cx))
                }),
            )
    }

    fn pedal_travel(
        &self,
        id: ParamId,
        value: f32,
        ds: &crate::ui::DesignSystem,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        const WIDTH: f32 = 64.;
        let bounds = Rc::new(Cell::new(Bounds::<Pixels>::default()));
        let painted = bounds.clone();
        let spec = spec_of(id);
        let depth = if spec.is_toggle() {
            value.round()
        } else {
            value
        };
        div()
            .id(("choppin-travel", id as usize))
            .w(px(WIDTH))
            .h(px(12.))
            .relative()
            .cursor_pointer()
            .child(
                canvas(move |b, _, _| painted.set(b), |_, (), _, _| {})
                    .absolute()
                    .size_full(),
            )
            .child(
                div()
                    .absolute()
                    .top(px(4.))
                    .w_full()
                    .h(px(4.))
                    .rounded_full()
                    .bg(rgb(ds.border)),
            )
            .child(
                div()
                    .absolute()
                    .top(px(4.))
                    .w(px(WIDTH * depth))
                    .h(px(4.))
                    .rounded_full()
                    .bg(rgb(ds.orange)),
            )
            .child(
                div()
                    .absolute()
                    .top(px(2.))
                    .left(px((WIDTH - 4.) * depth))
                    .w(px(4.))
                    .h(px(8.))
                    .rounded_full()
                    .bg(rgb(ds.text)),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    if !this.learn_piano_param(id) {
                        let fraction = if spec.is_toggle() {
                            1. - this.instrument.param(id)
                        } else {
                            (f32::from(event.position.x - bounds.get().origin.x) / WIDTH)
                                .clamp(0., 1.)
                        };
                        this.set_piano_param(id, spec.from_fraction(fraction));
                        if !spec.is_toggle() {
                            this.piano_ui.drag = Some((id, event.position.y, fraction));
                        }
                        this.refresh_project_dirty();
                    }
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
    }
}
