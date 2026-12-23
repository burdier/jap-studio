//! Floating form: GPUI Kit controls and Hay theme styling.
mod quantize;

use crate::ui::{
    DawApp,
    components::{
        modal::{ModalClose, modal_backdrop},
        parameter_field::ParameterField,
    },
    kit::{CancelActionForm, ConfirmActionForm},
};
use elevate::actions::ParameterKind;
use gpui::{
    AnyElement, Context, Div, IntoElement, Pixels, Size,
    base::FocusTrapElement,
    component::{
        Sizable,
        button::{Button, ButtonVariants},
        checkbox::Checkbox,
        input::{Escape, Input, NumberInput},
    },
    div,
    prelude::*,
    px, rgb,
};
use std::rc::Rc;

impl DawApp {
    pub(in crate::ui) fn render_action_form(
        &self,
        viewport: Size<Pixels>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let form = self.action_form.as_ref().expect("open form");
        let ds = &self.ds;
        let narrow = viewport.width < px(536.);
        let compact = viewport.height < px(385.);
        let replacement = form.rack_change.as_ref();
        let export = form.export.as_ref();
        let quantize = form.quantize.is_some();
        let running = export.is_some_and(|export| export.running);
        let completed = export.is_some_and(|export| export.completed.is_some());
        let close: ModalClose = Rc::new(cx.listener(|this, _, window, cx| {
            this.close_action_form(window, cx);
            cx.stop_propagation();
        }));
        let field_content = if let Some(change) = replacement {
            div()
                .flex()
                .flex_col()
                .gap_2()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .text_color(rgb(ds.muted))
                        .text_sm()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .child(change.track.clone()),
                        )
                        .child(format!("{} FX", change.count)),
                )
                .child(
                    div()
                        .bg(rgb(ds.panel))
                        .border_l_2()
                        .border_color(rgb(ds.accent))
                        .rounded(px(ds.radius_lg))
                        .px_3()
                        .py_2()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(
                            div()
                                .text_color(rgb(ds.text))
                                .text_base()
                                .truncate()
                                .child(change.preset.name.clone()),
                        )
                        .child(
                            div()
                                .text_color(rgb(ds.muted))
                                .text_xs()
                                .truncate()
                                .child(change.preset.category.clone()),
                        ),
                )
        } else if quantize {
            self.render_quantize_fields(cx)
        } else if export.is_some() {
            self.render_export_fields(cx)
        } else {
            div().children((0..form.fields.len()).map(|index| self.action_row(index, narrow, cx)))
        };
        let fields = div()
            .id("action-parameter-fields")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&form.scroll)
            .px_4()
            .py_2()
            .when(export.is_none() && !form.spec.description.is_empty(), |d| {
                d.child(
                    div()
                        .text_sm()
                        .text_color(rgb(ds.muted))
                        .pb_2()
                        .child(form.spec.description.clone()),
                )
            })
            .child(field_content);
        let footer = div()
            .flex_shrink_0()
            .px_4()
            .py(px(if compact { 6. } else { 10. }))
            .bg(rgb(ds.panel))
            .border_t_1()
            .border_color(rgb(ds.border))
            .flex()
            .flex_col()
            .gap_2()
            .when_some(form.error.clone(), |footer, error| {
                footer.child(
                    div()
                        .id("action-error")
                        .max_h(px(44.))
                        .overflow_y_scroll()
                        .text_sm()
                        .text_color(rgb(ds.pink))
                        .child(error),
                )
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .when(!narrow && !running && !completed, |row| {
                        row.child(
                            div()
                                .text_xs()
                                .text_color(rgb(ds.muted))
                                .child("Esc    ·    Ctrl + Enter"),
                        )
                    })
                    .child(
                        div()
                            .ml_auto()
                            .flex()
                            .gap_2()
                            .when(!completed, |buttons| {
                                buttons.child(
                                    Button::new("cancel-action-form")
                                        .small()
                                        .label(if quantize {
                                            self.tr("panel.cancel")
                                        } else if running {
                                            "Cancel export"
                                        } else {
                                            self.tr("panel.cancel")
                                        })
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            if running {
                                                this.cancel_export();
                                            } else {
                                                this.close_action_form(window, cx);
                                            }
                                        })),
                                )
                            })
                            .when(!running, |buttons| {
                                buttons.child(
                                    Button::new("submit-action-form")
                                        .primary()
                                        .small()
                                        .label(if replacement.is_some() {
                                            self.tr("explorer.load_fx")
                                        } else if form.chain_tool {
                                            self.tr("mfx.add")
                                        } else if quantize {
                                            self.tr("dsp.apply")
                                        } else if completed {
                                            "Close"
                                        } else if export.is_some() {
                                            "Export audio"
                                        } else {
                                            "OK"
                                        })
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.submit_action_form(window, cx)
                                        })),
                                )
                            }),
                    ),
            );
        let height = match export {
            Some(_) if running || completed => 260.0,
            Some(export) if export.advanced => 690.0,
            Some(_) => 495.0,
            None if replacement.is_some() => 248.,
            None if quantize => 408.0,
            None => (218.0 + form.fields.len() as f32 * if narrow { 100. } else { 72. }).min(690.0),
        };
        let card = div()
            .key_context("HayActionForm")
            .on_action(cx.listener(|this, _: &CancelActionForm, window, cx| {
                this.close_action_form(window, cx)
            }))
            .on_action(
                cx.listener(|this, _: &Escape, window, cx| this.close_action_form(window, cx)),
            )
            .on_action(cx.listener(|this, _: &ConfirmActionForm, window, cx| {
                this.submit_action_form(window, cx)
            }))
            .w(
                (viewport.width - px(24.0)).min(px(if replacement.is_some() {
                    438.
                } else {
                    592.
                })),
            )
            .h((viewport.height - px(32.0)).min(px(height)))
            .flex()
            .flex_col()
            .overflow_hidden()
            .bg(rgb(ds.panel_dark))
            .border_1()
            .border_color(rgb(ds.border))
            .rounded(px(ds.radius_lg))
            .shadow_lg()
            .child(
                div()
                    .flex_shrink_0()
                    .px_4()
                    .py(px(if compact { 6. } else { 12. }))
                    .flex()
                    .items_center()
                    .gap_2()
                    .border_b_1()
                    .border_color(rgb(ds.border))
                    .when(form.chain_tool || replacement.is_some(), |d| {
                        d.child(
                            div()
                                .flex_shrink_0()
                                .rounded(px(4.))
                                .bg(rgb(ds.selection_background()))
                                .text_color(rgb(ds.accent))
                                .px_2()
                                .py_1()
                                .text_xs()
                                .child(if form.chain_tool { "MIDI FX" } else { "FX" }),
                        )
                    })
                    .child(
                        div()
                            .min_w_0()
                            .flex_1()
                            .truncate()
                            .text_base()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(rgb(ds.text))
                            .child(form.title.clone()),
                    )
                    .when(!running, |d| {
                        d.child(
                            div()
                                .id("close-action-dialog")
                                .cursor_pointer()
                                .px_2()
                                .text_color(rgb(ds.muted))
                                .hover(|d| d.text_color(rgb(ds.text)))
                                .text_lg()
                                .child("×")
                                .on_mouse_down(
                                    gpui::MouseButton::Left,
                                    cx.listener(|this, _, w, cx| {
                                        this.close_action_form(w, cx);
                                        cx.stop_propagation();
                                    }),
                                ),
                        )
                    }),
            )
            .child(fields)
            .child(footer)
            .focus_trap("action-form-focus", &form.focus);
        modal_backdrop(0x05070bd9, close, card)
    }

    pub(super) fn render_action_field(&self, index: usize, cx: &mut Context<Self>) -> Div {
        self.action_row(index, false, cx)
    }

    fn action_row(&self, index: usize, stacked: bool, cx: &mut Context<Self>) -> Div {
        let form = self.action_form.as_ref().expect("open form");
        let parameter = &form.spec.parameters[index];
        div()
            .py_2()
            .flex()
            .flex_col()
            .gap_1()
            .child(
                div()
                    .flex()
                    .when(stacked, |r| r.flex_col().gap_1())
                    .when(!stacked, |r| r.items_center().gap_3())
                    .child(
                        div()
                            .when(!stacked, |d| d.w(px(174.)))
                            .flex_shrink_0()
                            .text_sm()
                            .text_color(rgb(self.ds.text))
                            .child(parameter.label.clone()),
                    )
                    .child(
                        div()
                            .when(!stacked, |d| d.flex_1())
                            .when(stacked, |d| d.w_full())
                            .min_w_0()
                            .child(self.render_parameter_control(index, cx)),
                    ),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(self.ds.muted))
                    .child(parameter.hint.clone()),
            )
    }

    pub(super) fn render_parameter_control(
        &self,
        index: usize,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let form = self.action_form.as_ref().expect("open form");
        let parameter = &form.spec.parameters[index];
        match &form.fields[index] {
            ParameterField::Input(state) => match &parameter.kind {
                ParameterKind::Number { unit, .. } => NumberInput::new(state)
                    .small()
                    .w_full()
                    .accessibility_label(parameter.label.clone())
                    .suffix(
                        div()
                            .text_xs()
                            .text_color(rgb(self.ds.muted))
                            .child(unit.clone()),
                    )
                    .into_any_element(),
                _ => Input::new(state)
                    .small()
                    .w_full()
                    .aria_label(parameter.label.clone())
                    .into_any_element(),
            },
            ParameterField::Bool { checked, focus } => div()
                .track_focus(focus)
                .child(
                    Checkbox::new(("action-bool", index))
                        .small()
                        .checked(*checked)
                        .label(if *checked { "Yes" } else { "No" })
                        .accessibility_label(parameter.label.clone())
                        .on_change(cx.listener(move |this, checked: &bool, _, cx| {
                            if let Some(form) = this.action_form.as_mut() {
                                if let Some(ParameterField::Bool { checked: value, .. }) =
                                    form.fields.get_mut(index)
                                {
                                    *value = *checked;
                                }
                                form.error = None;
                            }
                            cx.notify();
                        })),
                )
                .into_any_element(),
        }
    }
}
