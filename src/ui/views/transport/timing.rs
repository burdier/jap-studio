use super::*;
impl DawApp {
    pub(super) fn render_timing_lcd(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let ds = &self.ds;
        let bpm_text = format!("{:.2}", self.timeline.tempo.bpm());
        let meter_label = self.timeline.meter.label();
        let count_in_rem = self.metronome.count_in_remaining();
        let (pos_unit, pos_label) = if count_in_rem > 0 {
            ("PRE", format!("-{count_in_rem}"))
        } else {
            ("POS", self.timeline.position_label())
        };

        let lcd_pos_color = if count_in_rem > 0 { ds.danger } else { ds.text };
        let lcd_bpm_color = ds.focus_ink();
        let lcd_meter_color = ds.text;
        let pos_readout = div()
            .id("transport-pos-lcd")
            .flex()
            .items_center()
            .gap(px(4.0))
            .px(px(3.0))
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    if let Err(err) = this.seek_audio(0.) {
                        this.status_message = err;
                    }
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .child(lcd_unit(ds, pos_unit))
            .child(lcd_value(ds, lcd_pos_color, 50.0, pos_label));

        let bpm_readout = div()
            .id("transport-bpm-lcd")
            .px(px(5.0))
            .py(px(2.0))
            .rounded(px(ds.radius_sm))
            .when(self.timeline.tempo_drag.is_some(), |display| {
                display.bg(rgb(ds.panel_hover))
            })
            .flex()
            .items_center()
            .gap(px(4.0))
            .cursor(CursorStyle::ResizeUpDown)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, window, cx| {
                    if event.click_count >= 2 {
                        this.timeline.tempo_drag = None;
                        this.open_tempo_form(window, cx);
                    } else {
                        this.begin_tempo_drag(event.position.y);
                    }
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, _, _, cx| {
                    this.reset_tempo();
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .on_scroll(cx.listener(|this, event: &ScrollEvent, _, cx| {
                let dy = f32::from(event.delta.pixel_delta(px(20.0)).y);
                if dy != 0.0 {
                    let step = if event.modifiers.shift { 0.1 } else { 1.0 };
                    this.step_tempo(f64::from(dy.signum()) * step);
                }
                cx.stop_propagation();
                cx.notify();
            }))
            .child(lcd_value(ds, lcd_bpm_color, 48.0, bpm_text))
            .child(lcd_unit(ds, "BPM"));

        let meter_readout = div()
            .id("transport-meter-lcd")
            .px(px(5.0))
            .py(px(2.0))
            .rounded(px(ds.radius_sm))
            .cursor_pointer()
            .flex()
            .items_center()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    this.open_meter_form(window, cx);
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, _, _, cx| {
                    this.cycle_meter(true);
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .on_scroll(cx.listener(|this, event: &ScrollEvent, _, cx| {
                let dy = f32::from(event.delta.pixel_delta(px(20.0)).y);
                if dy != 0.0 {
                    this.cycle_meter(dy > 0.0);
                }
                cx.stop_propagation();
                cx.notify();
            }))
            .child(lcd_value(ds, lcd_meter_color, 28.0, meter_label));

        hardware_lcd(ds)
            .h(px(ds.transport_btn_size + 6.0))
            .px(px(10.0))
            .rounded(px(ds.radius_md))
            .shadow(panel_shadow(ds))
            .flex_shrink_0()
            .flex()
            .items_center()
            .gap(px(6.0))
            .child(pos_readout)
            .child(lcd_step_button(ds, "−").on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, ev: &MouseDownEvent, _, cx| {
                    this.step_tempo(if ev.modifiers.shift { -0.1 } else { -1.0 });
                    cx.stop_propagation();
                    cx.notify();
                }),
            ))
            .child(bpm_readout)
            .child(lcd_step_button(ds, "+").on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, ev: &MouseDownEvent, _, cx| {
                    this.step_tempo(if ev.modifiers.shift { 0.1 } else { 1.0 });
                    cx.stop_propagation();
                    cx.notify();
                }),
            ))
            .child(meter_readout)
    }
}

pub(super) fn lcd_step_button(ds: &DesignSystem, symbol: &'static str) -> Div {
    let hover = ds.panel_hover;
    div()
        .w(px(18.0))
        .h(px(18.0))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(ds.radius_sm))
        .bg(rgb(ds.panel))
        .border_1()
        .border_color(rgb(ds.module_border()))
        .hover(move |el| el.bg(rgb(hover)))
        .cursor_pointer()
        .text_color(rgb(ds.text))
        .text_size(px(ds.font_size_xs))
        .child(symbol.to_owned())
}

fn lcd_unit(ds: &DesignSystem, text: &'static str) -> Div {
    div()
        .text_size(px(ds.caption()))
        .text_color(rgb(ds.muted))
        .child(text)
}

fn lcd_value(ds: &DesignSystem, color: u32, min_w: f32, text: impl Into<SharedString>) -> Div {
    div()
        .font_family("monospace")
        .min_w(px(min_w))
        .text_size(px(ds.heading()))
        .font_weight(FontWeight::BOLD)
        .text_color(rgb(color))
        .child(text.into())
}
