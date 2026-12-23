//! Choppin performance wheels. A relative latch would leave a pitch offset
//! after an outside release, so the bend gesture always springs back to zero.
use crate::{
    instruments::piano_params::{
        ParamId,
        ParamId::{Modulation, PitchBend},
        spec_of,
    },
    ui::{DawApp, design::DesignSystem},
};
use gpui::{
    Bounds, Context, Corners, CursorStyle, Edges, IntoElement, MouseButton, MouseDownEvent, Pixels,
    canvas, component::tooltip::Tooltip, div, fill, point, prelude::*, px, quad, rgb, size,
};
use std::{cell::Cell, rc::Rc};

const INSET: f32 = 10.;

impl DawApp {
    pub(super) fn position_wheel(&mut self, id: ParamId, rect: Bounds<Pixels>, y: Pixels) {
        let t = ((f32::from(rect.bottom() - y) - INSET)
            / (f32::from(rect.size.height) - 2. * INSET).max(1.))
        .clamp(0., 1.);
        let value = if id == PitchBend {
            t * 2. - 1.
        } else {
            t * 127.
        };
        self.set_piano_param(id, value);
    }

    pub(in crate::ui) fn release_piano_wheel(&mut self) {
        if let Some((id, _)) = self.piano_ui.wheel_drag.take() {
            if id == PitchBend {
                self.set_piano_param(PitchBend, 0.);
            }
            self.refresh_project_dirty();
        }
    }

    pub(super) fn piano_wheels(
        &self,
        ds: &DesignSystem,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let mut row = div()
            .flex()
            .items_center()
            .flex_shrink_0()
            .gap(px(6.))
            .pr(px(12.));
        for (id, label, hint, color) in [
            (
                PitchBend,
                "Bend",
                "Drag to bend pitch. Release to center.",
                ds.orange,
            ),
            (
                Modulation,
                "Mod",
                "Vibrato · MIDI CC1. Double-click to reset.",
                ds.accent,
            ),
        ] {
            let bounds = Rc::new(Cell::new(Bounds::<Pixels>::default()));
            let painted = bounds.clone();
            let value = self.instrument.param(id);
            let fraction = spec_of(id).fraction(value);
            let text = if id == PitchBend {
                format!("{:+.1}", value * self.instrument.param(ParamId::BendRange))
            } else {
                format!("{:.0}%", value / 1.27)
            };
            let ink = ds.text;
            let rail = div()
                .id(("choppin-wheel", id as usize))
                .flex_1()
                .min_h(px(38.))
                .w(px(28.))
                .rounded_md()
                .bg(rgb(ink))
                .cursor(CursorStyle::ResizeUpDown)
                .tooltip(move |w, cx| Tooltip::new(hint).build(w, cx))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                        if !this.learn_piano_param(id) {
                            if event.click_count == 2 {
                                this.set_piano_param(id, 0.);
                                this.refresh_project_dirty();
                            } else {
                                this.piano_ui.wheel_drag = Some((id, bounds.get()));
                                this.position_wheel(id, bounds.get(), event.position.y);
                            }
                        }
                        cx.stop_propagation();
                        cx.notify();
                    }),
                )
                .child(
                    canvas(
                        move |rect, _, _| painted.set(rect),
                        move |rect, (), window, _| {
                            let h = (f32::from(rect.size.height) - 2. * INSET).max(1.);
                            let at = |x, y| point(rect.left() + px(x), rect.top() + px(y));
                            let y = INSET + h * (1. - fraction);
                            for i in 0..=8 {
                                let w = if i == 4 && id == PitchBend { 22. } else { 14. };
                                window.paint_quad(fill(
                                    Bounds::new(
                                        at(14. - w / 2., INSET + h * i as f32 / 8.),
                                        size(px(w), px(1.)),
                                    ),
                                    rgb(0x676762),
                                ));
                            }
                            window.paint_quad(quad(
                                Bounds::new(at(2., y - 7.), size(px(24.), px(14.))),
                                Corners::all(px(3.)),
                                rgb(color),
                                Edges::all(px(1.)),
                                rgb(ink),
                                gpui::BorderStyle::default(),
                            ));
                            window.paint_quad(fill(
                                Bounds::new(at(7., y - 1.), size(px(14.), px(2.))),
                                rgb(0xfffcf4),
                            ));
                        },
                    )
                    .size_full(),
                );
            row = row.child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .h_full()
                    .max_h(px(168.))
                    .w(px(36.))
                    .text_size(px(10.))
                    .line_height(px(15.))
                    .gap(px(3.))
                    .child(label)
                    .child(rail)
                    .child(div().text_color(rgb(ds.muted)).child(text)),
            );
        }
        row
    }
}
