//! Audio preferences: compact label/control rows and shared dropdowns.
use crate::ui::{
    DawApp,
    audio_preferences::{AudioChange, AudioField as Field},
    components::button::chip_option,
};
use gpui::{Context, Div, IntoElement, MouseButton, div, prelude::*, px, rgb};
impl DawApp {
    pub(super) fn render_audio_settings(
        &self,
        window: &gpui::Window,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let ds = &self.ds;
        let audio = &self.settings.audio;
        let draft = &audio.draft;
        let inventory = &audio.inventory;
        let can_switch =
            !audio.scanning && !audio.busy && inventory.alternate_outputs(draft).next().is_some();
        let live = self
            .player
            .as_ref()
            .filter(|p| !p.reconnecting() && p.callback_frames() > 0)
            .map(|p| (p.callback_frames(), p.sample_rate()));
        let observed = live.or(audio.measured_output);
        let reference = if live.is_some() { &audio.saved } else { draft };
        let missing = !audio.scanning && inventory.selected(draft, false).is_none();
        let unavailable = !audio.scanning
            && draft
                .buffer_frames
                .is_some_and(|n| !inventory.buffers(draft).contains(&n));
        div().flex_1().min_h_0().flex().flex_col()
            .child(div().id("audio-settings-scroll").flex_1().min_h_0().overflow_y_scroll().p_4().flex().flex_col().gap_3()
                .child(div().flex().items_center().justify_between().flex_wrap().gap_2()
                    .child(div().text_sm().text_color(rgb(ds.text)).child(self.tr("audio.latency")))
                    .child(div().flex().flex_wrap().gap_2()
                        .child(chip_option(ds,self.tr("audio.hardware"),false,ds.accent)
                            .on_mouse_down(MouseButton::Left,cx.listener(|this,_,_,cx|{
                                this.open_hardware_settings(cx);
                                cx.stop_propagation();
                            })))
                        .child(chip_option(ds,self.tr("audio.buffer_check"),false,ds.accent)
                            .on_mouse_down(MouseButton::Left,cx.listener(|this,_,_,cx|{
                                this.check_audio_buffer(cx);
                                cx.stop_propagation();
                            })))))
                .child(self.audio_selector(Field::Rate,window,cx))
                .child(self.audio_selector(Field::Buffer,window,cx))
                .when(missing || unavailable,|v|v.child(div().text_xs().text_color(rgb(ds.warning))
                    .child(self.tr(if missing {"audio.missing_output"}else{"audio.unsupported_buffer"}))))
                .when_some(observed.filter(|(_,hz)|*hz>0), |panel,(frames,hz)| {
                    let mismatch = reference.buffer_frames.is_some_and(|n| n!=frames);
                    let label = self.tr(if live.is_some() {"audio.playing_block"}else{"audio.test_block"});
                    let units = self.tr("audio.samples");
                    let ms = f64::from(frames)*1000./f64::from(hz);
                    panel.child(div().flex().flex_wrap().gap_2().text_xs()
                        .text_color(rgb(if mismatch {ds.warning}else{ds.success}))
                        .child(format!("{label} · {frames} {units} · {ms:.2} ms · {hz} Hz"))
                        .when(mismatch,|v| v.child(self.tr("audio.buffer_adjusted"))))
                })
                .child(div().text_xs().text_color(rgb(ds.muted)).child(self.tr("audio.buffer_hint")))
                .child(div().border_t_1().border_color(rgb(ds.border)).pt_2().text_sm().text_color(rgb(ds.muted)).child("Audio input / output"))
                .when(audio.show_inventory, |panel| panel
                .child(div().text_sm().text_color(rgb(ds.muted)).child("Available interfaces · :list device"))
                .children(inventory.devices.iter().enumerate().map(|(index, d)| {
                    div().py_1().border_b_1().border_color(rgb(ds.border)).flex().flex_col().gap_1()
                        .child(div().text_sm().text_color(rgb(ds.text)).child(format!("{} · {}", index + 1, d.name)))
                        .child(div().text_xs().text_color(rgb(ds.muted)).child(d.id.clone()))
                        .child(div().text_xs().text_color(rgb(ds.muted)).child(format!("IN: {} · OUT: {}", d.status(true), d.status(false))))
                        .children(d.output_pairs().filter(|_| !d.shared()).map(|n| div().text_xs().text_color(rgb(ds.text)).child(d.output_label(n))))
                })))
                .child(self.audio_selector(Field::Driver, window, cx))
                .when(inventory.host.eq_ignore_ascii_case("ALSA") && inventory.hosts.iter().any(|h| h.eq_ignore_ascii_case("PipeWire")), |panel| panel.child(
                    chip_option(ds, "Share audio with Linux · use PipeWire", false, ds.accent)
                        .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| { this.change_audio_setting(AudioChange::Driver(Some("PipeWire".into())), cx); cx.stop_propagation(); }))
                ))
                .when(inventory.host.eq_ignore_ascii_case("PipeWire"), |panel| panel.child(div().text_xs().text_color(rgb(ds.muted)).child("Audio shared with Linux. Select the output by name; the system output does not change.")))
                .child(self.audio_selector(Field::Output, window, cx))
                .when_some(inventory.selected(draft, false).filter(|d| d.error(false).is_some()), |panel, d| panel.child(div().text_xs().text_color(rgb(ds.warning)).child(d.status(false))))
                .child(self.audio_selector(Field::OutputPair, window, cx))
                .child(self.audio_selector(Field::Input, window, cx))
                .when_some(inventory.selected(draft, true).filter(|d| d.error(true).is_some()), |panel, d| panel.child(div().text_xs().text_color(rgb(ds.warning)).child(d.status(true))))
                .child(self.audio_selector(Field::InputChannel, window, cx))
                .when(inventory.devices.iter().any(|d| d.id == crate::audio::device::SYSTEM_AUDIO && d.channels(true) >= 2), |v|
                    v.child(div().flex().items_center().gap_2().child(
                        chip_option(ds, self.tr("audio.loopback"), draft.system_audio(), ds.accent)
                        .on_mouse_down(MouseButton::Left, cx.listener(|this,_,_,cx|{
                            let audio = &this.settings.audio;
                            if !audio.busy && !audio.scanning {
                                let next = (!audio.draft.system_audio()).then(||crate::audio::device::SYSTEM_AUDIO.to_string());
                                this.change_audio_setting(AudioChange::Input(next),cx);
                            }
                            cx.stop_propagation();
                        })))
                        .when(draft.system_audio(),|row|row.child(div().text_xs().text_color(rgb(ds.warning)).child(self.tr("audio.loopback_hint"))))))
                .child(div().mt_2().border_t_1().border_color(rgb(ds.border)).pt_3().text_sm().text_color(rgb(ds.muted)).child("Signal test"))
                .child(div().flex().gap_2()
                    .child(chip_option(ds, if audio.probe.as_ref().is_some_and(|p| !p.input) { "Stop tone" } else { "Test tone · −24 dBFS" }, false, ds.accent).on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| { this.toggle_audio_probe(false, cx); cx.stop_propagation(); })))
                    .child(chip_option(ds, if audio.probe.as_ref().is_some_and(|p| p.input) { "Stop input" } else { "Meter input" }, false, ds.accent).on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| { this.toggle_audio_probe(true, cx); cx.stop_propagation(); }))))
                .when_some(audio.probe.as_ref().filter(|p| p.input), |panel, probe| {
                    let peak = probe.level();
                    panel.child(div().h(px(8.)).w_full().bg(rgb(ds.panel)).child(div().h_full().w(gpui::relative(peak)).bg(rgb(if peak >= 0.98 { ds.danger } else { ds.success }))))
                        .child(div().text_xs().text_color(rgb(ds.text)).child(format!("Input {} · {:.1} dBFS · {} Hz · block {} frames", draft.input_channel + 1, 20. * peak.max(0.000001).log10(), probe.rate, probe.frames())))
                })
                .child(div().text_xs().text_color(rgb(ds.muted)).child("The meter does not record or monitor through speakers. It stops when leaving Audio. Tests stop playback."))
                .when(inventory.devices.is_empty() && !audio.scanning, |panel| panel.child(div().text_sm().text_color(rgb(ds.warning)).child("No interfaces available. Connect your interface and click Refresh."))))
            .child(div().p_4().border_t_1().border_color(rgb(ds.border)).flex_shrink_0().flex().flex_col().gap_2()
                .when_some(audio.message.as_ref(), |panel, (ok, text)| panel.child(div().text_sm().text_color(rgb(if *ok { ds.success } else { ds.danger })).child(text.clone())))
                .when(can_switch && audio.show_outputs, |v| v.child(self.audio_output_choices(cx)))
                .child(div().flex().flex_wrap().gap_2()
                    .child(chip_option(ds, if audio.busy { self.tr("audio.validating") } else { self.tr("audio.apply") }, audio.draft != audio.saved, ds.accent).on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| { this.apply_audio_settings(cx); cx.stop_propagation(); })))
                    .child(chip_option(ds, self.tr("audio.revert"), false, ds.muted).on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| { this.restore_audio_settings(); this.refresh_audio_devices(cx); cx.stop_propagation(); cx.notify(); })))
                    .child(chip_option(ds, self.tr(if can_switch { "audio.switch_available" } else if audio.busy || audio.scanning { "audio.scanning" } else { "audio.no_switch" }), can_switch && audio.show_outputs, ds.success)
                        .when(can_switch, |v| v.text_color(rgb(ds.success)).on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
                            let state = &mut this.settings.audio;
                            state.show_outputs = !state.show_outputs;
                            cx.stop_propagation();
                            cx.notify();
                        })))
                        .when(!can_switch, |v| v.cursor_default().opacity(0.6)))
                    .child(chip_option(ds, if audio.scanning { self.tr("audio.scanning") } else { self.tr("audio.refresh") }, false, ds.muted).on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| { this.refresh_audio_devices(cx); cx.stop_propagation(); }))))
                .child(div().text_xs().text_color(rgb(ds.muted)).child(self.tr("audio.apply_hint"))))
            .into_any_element()
    }
    fn audio_output_choices(&self, cx: &mut Context<Self>) -> Div {
        let audio = &self.settings.audio;
        let ds = &self.ds;
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(ds.muted))
                    .child(self.tr("audio.choose_output")),
            )
            .child(
                div()
                    .id("audio-alternative-outputs")
                    .max_h(px(108.))
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .children(
                        audio
                            .inventory
                            .alternate_outputs(&audio.draft)
                            .map(|output| {
                                let id = output.id.clone();
                                chip_option(ds, output.name.clone(), false, ds.accent)
                                    .justify_start()
                                    .overflow_hidden()
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, _, _, cx| {
                                            let state = &this.settings.audio;
                                            if !state.busy
                                                && !state.scanning
                                                && state
                                                    .inventory
                                                    .alternate_outputs(&state.draft)
                                                    .any(|d| d.id == id)
                                            {
                                                this.change_audio_setting(
                                                    AudioChange::Output(Some(id.clone())),
                                                    cx,
                                                );
                                                this.settings.audio.message = Some((
                                                    true,
                                                    this.tr("audio.switch_pending").to_string(),
                                                ));
                                            }
                                            cx.stop_propagation();
                                        }),
                                    )
                            }),
                    ),
            )
    }
    fn audio_selector(&self, field: Field, window: &gpui::Window, _cx: &Context<Self>) -> Div {
        let ds = &self.ds;
        let controls = &self.settings.audio.selectors[&window.window_handle().window_id()];
        let entry = controls
            .entries
            .iter()
            .find(|e| e.field == field)
            .expect("audio field");
        div()
            .flex()
            .items_center()
            .gap_3()
            .child(
                div()
                    .w(px(160.))
                    .flex_shrink_0()
                    .text_sm()
                    .text_color(rgb(ds.text))
                    .child(entry.label),
            )
            .child(div().flex_1().min_w_0().child(entry.control.render(
                entry.label,
                entry.placeholder.clone(),
                self.settings.audio.busy || self.settings.audio.scanning,
            )))
    }
}
