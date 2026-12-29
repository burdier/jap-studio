//! Output gain, metering and CPU telemetry for the transport.
use super::*;
impl DawApp {
    pub(super) fn render_utility_capsule(
        &self,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let ds = &self.ds;
        let state = self.utility.state();
        let (fx_label, fx_color) = if !state.inserted {
            (self.tr("transport.no_fx"), ds.muted)
        } else if state.bypassed {
            ("BYPASS", ds.warning)
        } else {
            ("FX ON", ds.success)
        };
        let label_color = if self.utility_open {
            ds.cyan
        } else {
            ds.accent
        };

        let master_fx_count = self.master_chain.nodes().len();
        let master_fx_open = self.fx.master_focus && self.fx.width > 0.0;
        let master_fx_label = if master_fx_count > 0 {
            format!("M-FX ({master_fx_count})")
        } else {
            "M-FX".into()
        };
        let [momentary, _] = self.master_lufs();
        transport_group(ds)
            .px(px(5.0))
            .gap(px(4.0))
            .child(
                capsule_toggle(
                    ds,
                    master_fx_label,
                    master_fx_open || master_fx_count > 0,
                    if master_fx_open || master_fx_count > 0 {
                        ds.cyan
                    } else {
                        ds.muted
                    },
                    20.0,
                )
                .id("transport-master-fx")
                .px(px(5.0))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, window, cx| {
                        this.show_master_fx();
                        window.focus(&this.fx_panel_focus(cx), cx);
                        cx.stop_propagation();
                        cx.notify();
                    }),
                ),
            )
            .child(
                div()
                    .id("transport-utility-readout")
                    .px(px(3.0))
                    .text_size(px(ds.font_size_xs))
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(label_color))
                    .cursor_pointer()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.open_utility();
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    )
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(|this, _, _, cx| {
                            let reset = elevate::devices::utility_slot::UtilityAction::Reset;
                            this.apply_utility_action(reset);
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    )
                    .on_scroll(cx.listener(|this, event: &ScrollEvent, _, cx| {
                        let dy = f32::from(event.delta.pixel_delta(px(20.0)).y);
                        if dy != 0.0 {
                            let step = if event.modifiers.shift { 0.01 } else { 0.05 };
                            this.change_gain(dy.signum() * step);
                        }
                        cx.stop_propagation();
                        cx.notify();
                    }))
                    .child(format!("Utility {:.2}x", state.gain)),
            )
            .child(
                div()
                    .min_w(px(77.0))
                    .text_right()
                    .px(px(3.0))
                    .font_family("monospace")
                    .text_size(px(ds.font_size_xs))
                    .text_color(rgb(ds.cyan))
                    .child(format!("{momentary} LUFS M")),
            )
            .child({
                let guard = &crate::audio::safety::MONITORS;
                let active = guard.incident().is_some();
                let tip = self.tr("safety.tip");
                flat_control(ds, active, ds.danger)
                    .id("monitor-emergency-mute")
                    .px(px(5.))
                    .text_size(px(ds.font_size_xs))
                    .cursor_pointer()
                    .tooltip(move |window, cx| Tooltip::new(tip).build(window, cx))
                    .child(self.tr("safety.cut"))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |_, _, _, cx| {
                            guard.mute();
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    )
            })
            .child(self.render_master_peak_badge(cx))
            .child(self.render_cpu_telemetry(cx))
            .child(lcd_step_button(ds, "−").on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.change_gain(-0.1);
                    cx.stop_propagation();
                    cx.notify();
                }),
            ))
            .child(lcd_step_button(ds, "+").on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.change_gain(0.1);
                    cx.stop_propagation();
                    cx.notify();
                }),
            ))
            .child(
                capsule_toggle(ds, fx_label, false, fx_color, 20.0)
                    .px(px(5.0))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.toggle_bypass();
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            )
    }
}
impl DawApp {
    fn render_cpu_telemetry(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let ds = &self.ds;
        let (dsp_pct, xruns, device_xruns) = self.player.as_ref().map_or((0.0, 0, 0), |p| {
            (p.dsp_load_pct(), p.xrun_count(), p.device_xruns())
        });
        let late = xruns > 0 || device_xruns > 0;
        let cpu_color = if late || dsp_pct >= 85.0 {
            ds.danger
        } else if dsp_pct >= 60.0 {
            ds.warning
        } else if self.player.is_some() {
            ds.success
        } else {
            ds.muted
        };
        let active_track = self.active_fx_track_id();
        let pdc_samples = active_track
            .and_then(|id| self.player.as_ref().map(|p| p.track_latency_samples(id)))
            .unwrap_or(0);
        let (peak, total, frames) = self.player.as_ref().map_or((0., 0, 0), |p| {
            (p.worst_block_pct(), p.callback_count(), p.callback_frames())
        });
        let rate = self
            .player
            .as_ref()
            .map(|p| p.sample_rate())
            .or(self.settings.audio.saved.sample_rate)
            .unwrap_or(48_000)
            .max(1);
        let period_ms = f64::from(frames) * 1000. / f64::from(rate);
        let pdc_ms = pdc_samples as f64 / f64::from(rate) * 1000.0;
        let cpu_tip: SharedString = format!(
            "Audio {dsp_pct:.1}% · Peak {peak:.1}% · {frames} frames ({period_ms:.2} ms @ {rate} Hz)\nLate blocks {xruns}/{total} · Device XRuns {device_xruns} · PDC {pdc_ms:.1} ms · Click to reset counters"
        )
        .into();
        let label = if xruns > 0 {
            format!("CPU {:2.0}% · XR {xruns}", dsp_pct)
        } else if device_xruns > 0 {
            format!("CPU {:2.0}% · IO {device_xruns}", dsp_pct)
        } else if self.player.is_some() {
            format!("CPU {:2.0}%", dsp_pct)
        } else {
            "CPU —".into()
        };
        div()
            .id("transport-cpu-telemetry")
            .h(px(20.0))
            .px(px(6.0))
            .rounded(px(ds.radius_sm))
            .bg(rgb(ds.panel_dark))
            .border_1()
            .border_color(rgba((cpu_color << 8) | if late { 0xaa } else { 0x44 }))
            .flex()
            .items_center()
            .gap(px(4.0))
            .cursor_pointer()
            .tooltip(move |window, cx| Tooltip::new(cpu_tip.clone()).build(window, cx))
            .child(led_dot(cpu_color, 4.5, self.player.is_some() || late))
            .child(
                div()
                    .font_family("monospace")
                    .text_size(px(9.5))
                    .font_weight(if late {
                        FontWeight::BOLD
                    } else {
                        FontWeight::MEDIUM
                    })
                    .text_color(rgb(if late { ds.danger } else { ds.text }))
                    .child(label),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    if let Some(player) = &this.player {
                        player.reset_xruns();
                    }
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
    }

    pub(super) fn render_mix_clear_badges(
        &self,
        btn_h: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoIterator<Item = gpui::Stateful<Div>> + use<> {
        let ds = &self.ds;
        let soloed = self.soloed_count();
        let muted = self.muted_count();
        let solo_btn = (soloed > 0).then(|| {
            capsule_toggle(ds, format!("S:{soloed}"), true, ds.warning, btn_h)
                .id("transport-unsolo-all")
                .px(px(6.0))
                .tooltip(move |window, cx| {
                    Tooltip::new(format!("Unsolo all ({soloed} active)")).build(window, cx)
                })
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        this.clear_all_solo();
                        cx.stop_propagation();
                        cx.notify();
                    }),
                )
        });
        let mute_btn = (muted > 0).then(|| {
            capsule_toggle(ds, format!("M:{muted}"), true, ds.danger, btn_h)
                .id("transport-unmute-all")
                .px(px(6.0))
                .tooltip(move |window, cx| {
                    Tooltip::new(format!("Unmute all ({muted} muted)")).build(window, cx)
                })
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        this.clear_all_mute();
                        cx.stop_propagation();
                        cx.notify();
                    }),
                )
        });
        [solo_btn, mute_btn].into_iter().flatten()
    }

    fn render_master_peak_badge(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let ds = &self.ds;
        let (live, hold) = self.master_transport_peaks();
        let clipped = live >= 1.;
        let historical = hold >= 1.;
        let (label, color) = if clipped {
            (format!("CLIP {:+.1}", 20. * live.log10()), ds.danger)
        } else if live > 1e-4 {
            (format!("{:+.1} dBTP", 20. * live.log10()), ds.muted)
        } else {
            ("−∞ dBTP".into(), ds.muted)
        };
        let tip: SharedString = if hold > 1e-4 {
            format!(
                "Live true peak · Max {:+.1} dBTP · Click to clear peak history and keep LUFS",
                20. * hold.log10()
            )
            .into()
        } else {
            "Live true peak · Red dot remembers clipping".into()
        };
        div()
            .id("transport-master-clip")
            .min_w(px(82.0))
            .justify_between()
            .gap(px(4.0))
            .h(px(20.0))
            .px(px(5.0))
            .rounded(px(ds.radius_sm))
            .bg(rgb(if clipped { ds.danger } else { ds.panel_dark }))
            .border_1()
            .border_color(rgba((color << 8) | if clipped { 0xff } else { 0x44 }))
            .flex()
            .items_center()
            .cursor_pointer()
            .font_family("monospace")
            .text_size(px(9.5))
            .font_weight(if clipped {
                FontWeight::BOLD
            } else {
                FontWeight::MEDIUM
            })
            .text_color(rgb(if clipped { 0xffffff } else { ds.text }))
            .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
            .child(led_dot(
                if clipped {
                    0xffffff
                } else if historical {
                    ds.danger
                } else {
                    ds.border
                },
                5.,
                historical && !clipped,
            ))
            .child(label)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.reset_master_peak();
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
    }
}
