//! Musical choices for the existing Quantize action, including fine strength control.
use super::{Button, ButtonVariants, Context, DawApp, Div, ParameterField, Sizable, div, px, rgb};
use gpui::prelude::*;

impl DawApp {
    fn quantize_choice(
        &self,
        key: &'static str,
        value: u16,
        label: String,
        active: bool,
        cx: &mut Context<Self>,
    ) -> Button {
        let button = Button::new((key, usize::from(value))).small().label(label);
        (if active {
            button.primary()
        } else {
            button.outline()
        })
        .on_click(cx.listener(move |this, _, window, cx| {
            let Some(form) = this.action_form.as_mut() else {
                return;
            };
            let Some(scope) = form.quantize.as_mut() else {
                return;
            };
            if key == "scope" {
                scope.whole = value == 1;
            } else if let ParameterField::Input(input) = &form.fields[form.field_index(key)] {
                input.update(cx, |input, cx| {
                    input.replace_all(value.to_string(), window, cx);
                });
            }
            form.error = None;
            cx.notify();
        }))
    }

    pub(super) fn render_quantize_fields(&self, cx: &mut Context<Self>) -> Div {
        let form = self.action_form.as_ref().expect("open form");
        let scope = form.quantize.as_ref().expect("quantize form");
        let grid = form.text("grid", cx).parse::<u16>().ok();
        let strength = form.text("strength", cx).parse::<u16>().ok();
        let caption = |key| {
            div()
                .text_xs()
                .text_color(rgb(self.ds.muted))
                .child(self.tr(key))
        };
        let row = || div().flex().items_center().flex_wrap().gap(px(5.));
        let count = |key, n: usize| self.tr_fmt(key, &[("count", &n.to_string())]);
        let scope_row = row()
            .when(!scope.selected.is_empty(), |r| {
                r.child(self.quantize_choice(
                    "scope",
                    0,
                    count("quantize.selection", scope.selected.len()),
                    !scope.whole,
                    cx,
                ))
            })
            .child(self.quantize_choice(
                "scope",
                1,
                count("quantize.all", scope.total),
                scope.whole,
                cx,
            ));
        let straight = row().children(
            [1, 2, 4, 8, 16, 32, 64, 128]
                .map(|d| self.quantize_choice("grid", d, format!("1/{d}"), grid == Some(d), cx)),
        );
        let triplets = row().children([2, 4, 8, 16, 32, 64].map(|d| {
            let division = d * 3 / 2;
            self.quantize_choice(
                "grid",
                division,
                format!("1/{d}T"),
                grid == Some(division),
                cx,
            )
        }));
        let strength_row = row()
            .children([25, 50, 75, 100].map(|v| {
                self.quantize_choice("strength", v, format!("{v}%"), strength == Some(v), cx)
            }))
            .child(
                div()
                    .w(px(106.))
                    .child(self.render_parameter_control(form.field_index("strength"), cx)),
            );
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(scope_row)
            .child(caption("quantize.straight"))
            .child(straight)
            .child(caption("quantize.triplets"))
            .child(triplets)
            .child(caption("quantize.strength"))
            .child(strength_row)
            .child(caption("quantize.help"))
    }
}
