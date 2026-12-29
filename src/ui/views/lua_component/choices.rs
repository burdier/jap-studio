//! Shared toggles, steppers and segmented controls for rack and patch views.
use super::*;

pub(in crate::ui::views) fn render_lua_component_choices_inline(
    ds: &DesignSystem,
    track: TrackId,
    fx_id: FxId,
    control: &AudioControl,
    value: f32,
    show_prefix: bool,
    cx: &mut Context<DawApp>,
) -> Div {
    let parameter = control.id;
    let count = control.choices.len();

    // 1. Binary choice (2 options) -> single toggle pill showing choices[1] (e.g. Sync, Freeze, Auto Rel).
    if count == 2 || control.sound_switch() {
        let on = value >= 0.5;
        let current = (value.round() as usize).min(count - 1);
        let next = ((current + 1) % count) as f32;
        let label = control.choices[if control.sound_switch() { current } else { 1 }].clone();
        let tip = format!("{}: {}", control.label, control.choices.join(" / "));
        return div().child(
            choice_button(ds, label, on, ds.accent)
                .id((
                    "lua-choice-tgl",
                    (fx_id.0 as usize) * 64 + parameter as usize,
                ))
                .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        if let Err(e) =
                            this.edit_fx(track, FxEdit::Parameter(fx_id, parameter, next))
                        {
                            this.status_message = e;
                        }
                        cx.stop_propagation();
                        cx.notify();
                    }),
                ),
        );
    }

    // 2. Large (>4) or verbose (>20 total chars) choice list -> compact neutral choice_stepper.
    let total_chars: usize = control.choices.iter().map(String::len).sum();
    // All five short compressor styles fit in the wide card.
    let styles = control.key == "mode" && count == 5 && control.choices[4] == "Glue";
    if (count > 4 && !styles) || total_chars > 20 {
        let cur = (value.round() as usize).min(count - 1);
        let prev_i = (cur + count - 1) % count;
        let next_i = (cur + 1) % count;
        let active_label = control.choices[cur].clone();
        let prefix = show_prefix.then(|| control.label.clone().into());
        let tip = format!(
            "{}: {} (L-click next / R-click prev)",
            control.label, active_label
        );

        let on_prev: StepCallback = Rc::new(cx.listener(move |this, _, _, cx| {
            if let Err(e) = this.edit_fx(track, FxEdit::Parameter(fx_id, parameter, prev_i as f32))
            {
                this.status_message = e;
            }
            cx.stop_propagation();
            cx.notify();
        }));
        let on_next: StepCallback = Rc::new(cx.listener(move |this, _, _, cx| {
            if let Err(e) = this.edit_fx(track, FxEdit::Parameter(fx_id, parameter, next_i as f32))
            {
                this.status_message = e;
            }
            cx.stop_propagation();
            cx.notify();
        }));
        return choice_stepper(
            ds,
            ChoiceStepperConfig {
                id: ElementId::from((
                    "lua-choice-step",
                    (fx_id.0 as usize) * 64 + parameter as usize,
                )),
                prefix,
                value: active_label.into(),
                tooltip: Some(tip.into()),
                active: false,
                accent: ds.accent,
                max_val_w: 84.0,
            },
            on_prev,
            on_next.clone(),
            on_next,
        );
    }

    // 3. Short segmented choice group (3–4 compact labels) -> inline choice_button strip.
    let mut row = div().flex().flex_wrap().items_center().gap(px(2.5));
    if show_prefix {
        row = row.child(
            div()
                .text_size(px(9.0))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(rgb(ds.muted))
                .child(format!("{}:", control.label)),
        );
    }
    row.children(control.choices.iter().enumerate().map(|(i, label)| {
        let active = (value - i as f32).abs() < 0.25;
        choice_button(ds, label.clone(), active, ds.accent)
            .id((
                "lua-choice-btn",
                (fx_id.0 as usize) * 256 + (parameter as usize) * 8 + i,
            ))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| {
                    if let Err(e) =
                        this.edit_fx(track, FxEdit::Parameter(fx_id, parameter, i as f32))
                    {
                        this.status_message = e;
                    }
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
    }))
}
