//! Musical choices edit the same four controls as the detail view.
use super::*;
use crate::ui::{components::button::choice_control, piano_roll::accent::Feel};
use gpui::FontWeight;

fn presentation(feel: Feel) -> (&'static str, &'static str, [u8; 5]) {
    match feel {
        Feel::Balanced => ("flow.balanced", "flow.balanced_hint", [6, 9, 7, 9, 6]),
        Feel::Gentle => ("flow.gentle", "flow.gentle_hint", [3, 5, 6, 5, 3]),
        Feel::Lyrical => ("flow.lyrical", "flow.lyrical_hint", [4, 8, 13, 9, 5]),
        Feel::Pulse => ("flow.pulse", "flow.pulse_hint", [13, 4, 7, 4, 13]),
        Feel::Voices => ("flow.voices", "flow.voices_hint", [5, 12, 4, 10, 3]),
        Feel::Chords => (
            "flow.chord_color",
            "flow.chord_color_hint",
            [3, 6, 8, 10, 13],
        ),
    }
}

impl DawApp {
    pub(super) fn flow_feel(&self, clip: &MidiClip, cx: &mut Context<Self>) -> Div {
        let ds = &self.ds;
        let active = Feel::current(clip);
        let advanced = self.piano_roll.flow_advanced;
        let custom = active.is_none()
            && !clip.motion.original
            && Field::ALL
                .into_iter()
                .any(|f| clip.amount(f).percent() != 0);
        let hint = match active {
            Some(feel) => self.tr(presentation(feel).1),
            None if custom => self.tr("flow.edited"),
            None => self.tr("flow.choose"),
        };
        let mut group = div()
            .flex()
            .flex_col()
            .gap(px(5.))
            .w_full()
            .min_w_0()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(ds.caption()))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(ds.text))
                            .child(self.tr("flow.feel"))
                            .when(custom, |v| {
                                v.child(format!(" · {}", self.tr("flow.custom")))
                            }),
                    )
                    .child(
                        self.roll_button(
                            format!(
                                "{} {}",
                                if advanced { "−" } else { "+" },
                                self.tr("flow.advanced")
                            ),
                            advanced,
                            RollAction::Flujo(Edit::Advanced),
                            cx,
                        )
                        .id("flow-advanced")
                        .h(px(21.)),
                    ),
            );
        for pair in Feel::ALL.chunks(2) {
            let mut row = div().flex().items_center().gap(px(5.)).w_full();
            for &feel in pair {
                let (name, hint, heights) = presentation(feel);
                let selected = active == Some(feel);
                let color = if selected { ds.accent } else { ds.muted };
                let tip = self.tr(hint);
                let glyph = div()
                    .flex()
                    .items_center()
                    .gap(px(1.5))
                    .flex_shrink_0()
                    .children(heights.map(|h| {
                        div()
                            .w(px(2.))
                            .h(px(h as f32))
                            .rounded(px(1.))
                            .bg(rgb(color))
                    }));
                row = row.child(
                    choice_control(ds, selected, ds.accent)
                        .id(("flow-feel", feel as usize))
                        .flex_1()
                        .min_w_0()
                        .justify_start()
                        .gap(px(6.))
                        .h(px(26.))
                        .child(glyph)
                        .child(div().truncate().min_w_0().child(self.tr(name)))
                        .tooltip(move |w, cx| Tooltip::new(tip).build(w, cx))
                        .when(!clip.props.locked, |v| {
                            v.on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, window, cx| {
                                    this.apply_roll_action(
                                        RollAction::Flujo(Edit::Feel(feel)),
                                        window,
                                        cx,
                                    );
                                    cx.stop_propagation();
                                    cx.notify();
                                }),
                            )
                        })
                        .when(clip.props.locked, |v| v.opacity(0.55).cursor_default()),
                );
            }
            group = group.child(row);
        }
        group
            .child(
                div()
                    .text_size(px(ds.caption()))
                    .text_color(rgb(ds.muted))
                    .child(hint),
            )
            .when(advanced, |v| {
                v.children(
                    Field::ALL
                        .into_iter()
                        .map(|field| self.flow_slider(clip, Control::Part(field), cx)),
                )
            })
    }
}
