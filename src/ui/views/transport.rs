//! Main transport bar (transport controls, time/tempo/meter LCD display, icons, and Utility output).
use super::super::{
    DawApp, DesignSystem,
    components::button::{
        flat_control, hardware_lcd, led_dot, machined_bevel, machined_fill, panel_shadow,
    },
    icons::ToolbarScope,
};
use gpui::{
    Context, CursorStyle, Div, FontWeight, IntoElement, MouseButton, MouseDownEvent, ScrollEvent,
    SharedString, component::tooltip::Tooltip, div, prelude::*, px, rgb, rgba,
};

impl DawApp {
    pub(in crate::ui) fn render_transport(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let ds = &self.ds;
        let tap_active = self.tap_tempo_active();
        let tap_tip = self.tr("transport.tap_tooltip");
        let tap_pad = flat_control(ds, tap_active, ds.accent)
            .id("transport-tap-tempo")
            .w(px(54.0))
            .h(px(ds.transport_btn_size + 6.0))
            .gap(px(5.0))
            .rounded(px(ds.radius_md))
            .text_size(px(ds.font_size_xs - 0.5))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(rgb(if tap_active { ds.text } else { ds.muted }))
            .tooltip(move |window, cx| Tooltip::new(tap_tip).build(window, cx))
            .when(tap_active, |el| el.child(led_dot(ds.accent, 5.0, true)))
            .child("TAP")
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.tap_tempo();
                    cx.spawn(async move |this, cx| {
                        cx.background_executor()
                            .timer(std::time::Duration::from_millis(2250))
                            .await;
                        let _ = this.update(cx, |_, cx| cx.notify());
                    })
                    .detach();
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, _, _, cx| {
                    this.reset_tap_tempo();
                    cx.stop_propagation();
                    cx.notify();
                }),
            );
        // No enclosing box: controls emerge directly from the continuous base chassis.
        // `flex_wrap` without `flex_shrink_0` on the inner block avoids clipping on narrow screens.
        div()
            .id("transport-main-bar")
            .w_full()
            .min_w_0()
            .min_h(px(ds.transport_height))
            .mb(px(4.0))
            .flex_shrink_0()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_x(px(8.0))
            .gap_y(px(4.0))
            .px(px(6.0))
            .child(
                div()
                    .min_w_0()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_x(px(8.0))
                    .gap_y(px(4.0))
                    .child(self.render_transport_cluster(cx))
                    .child(self.render_timing_lcd(cx))
                    .child(tap_pad),
            )
            .child(self.render_toolbar_bound_buttons(ToolbarScope::Transport, false, cx))
            .child(self.render_workspace_slots_capsule(cx))
            .child(self.render_utility_capsule(cx))
    }

    fn render_workspace_slots_capsule(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let ds = &self.ds;
        let active_slot = self.workspace_presets.active;
        let save_target = active_slot.unwrap_or(0);
        let save_label = super::super::workspace_presets::SLOT_LABELS[save_target];
        let save_tip = format!(
            "Save current view to slot {save_label} (or right-click / Shift+click on A, B, or C)"
        );

        let mut group = transport_group(ds).px(px(4.0)).gap(px(3.0));
        for (idx, label) in super::super::workspace_presets::SLOT_LABELS
            .into_iter()
            .enumerate()
        {
            let active = active_slot == Some(idx);
            let custom = self.workspace_presets.slots[idx].custom;
            let tip = if custom {
                format!(
                    "View {label} (saved) · Click: activate · Right-click / Shift+click: overwrite"
                )
            } else {
                format!(
                    "View {label} · Click: activate · Right-click / Shift+click: save current layout here"
                )
            };
            group = group.child(
                flat_control(ds, active, ds.accent)
                    .id(("transport-view-slot", idx))
                    .h(px(20.0))
                    .min_w(px(22.0))
                    .px(px(5.0))
                    .gap(px(3.0))
                    .rounded(px(ds.radius_sm))
                    .text_size(px(10.0))
                    .font_weight(if active {
                        FontWeight::BOLD
                    } else {
                        FontWeight::SEMIBOLD
                    })
                    .text_color(rgb(if active {
                        ds.text
                    } else if custom {
                        ds.cyan
                    } else {
                        ds.muted
                    }))
                    .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
                    .when(custom, |el| {
                        el.child(led_dot(
                            if active { ds.accent } else { ds.cyan },
                            4.0,
                            active,
                        ))
                    })
                    .child(label)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                            if ev.modifiers.shift {
                                this.save_workspace_slot(idx);
                            } else {
                                this.apply_workspace_slot(idx);
                            }
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    )
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |this, _, _, cx| {
                            this.save_workspace_slot(idx);
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            );
        }
        group.child(
            flat_control(ds, false, ds.success)
                .id("transport-view-slot-save")
                .h(px(20.0))
                .px(px(5.0))
                .rounded(px(ds.radius_sm))
                .text_size(px(9.5))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(ds.muted))
                .tooltip(move |window, cx| Tooltip::new(save_tip.clone()).build(window, cx))
                .child("Save")
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        this.save_workspace_slot(save_target);
                        cx.stop_propagation();
                        cx.notify();
                    }),
                ),
        )
    }

    fn render_transport_cluster(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let ds = &self.ds;
        let playing = self.player.is_some()
            || self.instrument.clip_playing()
            || self.sampler.clip_playing()
            || self.vst_any_clip_playing();
        let rec = self.midi_capture.is_recording();
        let audio_rec = self.audio_recorder.as_ref();
        let audio_rec_on = audio_rec.is_some();
        let audio_rec_peak = audio_rec.map_or(0.0, |r| r.recorder.peak());
        let audio_rec_label = if let Some(active) = audio_rec {
            if active.waiting_count_in {
                "PRE".to_string()
            } else {
                format!("{:.1}s", active.recorder.captured_seconds())
            }
        } else if self.audio_record_stereo {
            "Mic ST".to_string()
        } else {
            "Mic".to_string()
        };
        let audio_rec_color = if audio_rec_on {
            if audio_rec_peak > 0.92 {
                ds.warning
            } else {
                ds.danger
            }
        } else {
            ds.muted
        };
        let mon_mode = self.active_monitor_mode();
        let mon_on = mon_mode != crate::audio::input_monitor::MonitorMode::Off;
        let mon_peak = self.input_monitor_peak();
        let mon_lat = self.estimated_monitor_latency();
        let mon_ms = mon_lat.total_ms();
        let mon_label = match mon_mode {
            crate::audio::input_monitor::MonitorMode::Off => "Mon".to_string(),
            crate::audio::input_monitor::MonitorMode::In => format!("IN {mon_ms:.1}ms"),
            crate::audio::input_monitor::MonitorMode::Auto => format!("AU {mon_ms:.1}ms"),
        };
        let mon_color = if !mon_on {
            ds.muted
        } else if mon_ms >= 25.0 {
            ds.danger
        } else if mon_ms >= 12.0 {
            ds.warning
        } else {
            match mon_mode {
                crate::audio::input_monitor::MonitorMode::In => ds.success,
                crate::audio::input_monitor::MonitorMode::Auto => ds.cyan,
                crate::audio::input_monitor::MonitorMode::Off => ds.muted,
            }
        };
        let mon_width = if mon_on { 96.0 } else { 74.0 };
        let mon_tooltip: SharedString = self
            .tr_fmt(
                "transport.monitor_tooltip",
                &[
                    ("total", &format!("{mon_ms:.1}")),
                    ("rate", &mon_lat.sample_rate.to_string()),
                    ("io", &format!("{:.1}", mon_lat.io_ms())),
                    ("ring", &format!("{:.1}", mon_lat.ring_ms())),
                    ("pdc", &format!("{:.1}", mon_lat.fx_pdc_ms())),
                ],
            )
            .into();
        let btn_h = (ds.transport_btn_size - 2.0).max(22.0);
        let midi_color = if self.midi_capture.has_notes() {
            ds.cyan
        } else {
            ds.muted
        };
        let midi_label = format!("↶ MIDI ({})", self.midi_capture.note_count());
        let metro_on = self.metronome.is_enabled();
        let metro_vol = (self.metronome.gain() * 100.0).round() as u32;
        let count_in_bars = self.metronome.count_in_bars();
        let count_in_rem = self.metronome.count_in_remaining();
        let (pulse_seq, pulse_accent) = self.metronome.pulse_state();
        let metro_active_visual = metro_on || count_in_rem > 0;
        let metro_color = if count_in_rem > 0 {
            ds.danger
        } else if metro_on {
            if playing && pulse_seq > 0 && pulse_accent {
                ds.warning
            } else {
                ds.cyan
            }
        } else {
            ds.muted
        };
        let count_in_label = match count_in_bars {
            0 => self.tr("transport.pre_off"),
            1 => self.tr("transport.pre_1bar"),
            _ => self.tr("transport.pre_2bars"),
        };

        transport_group(ds)
            .child(
                transport_action_btn(ds, "|◀", false, ds.muted, btn_h).on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        if let Err(err) = this.seek_audio(0.) {
                            this.status_message = err;
                        }
                        cx.notify();
                    }),
                ),
            )
            .child({
                let play_color = if !playing && self.audio_feedback.output_error.is_some() {
                    ds.warning
                } else {
                    ds.success
                };
                let play_tip: SharedString = self
                    .audio_feedback
                    .output_error
                    .as_ref()
                    .map(|err| {
                        format!(
                            "Play (Space) · ⚠ No audio output: {err} · Configure the interface in Settings → Audio"
                        )
                    })
                    .unwrap_or_else(|| "Play (Space)".into())
                    .into();
                transport_action_btn(ds, "▶", playing, play_color, btn_h)
                    .id("transport-play")
                    .when(!playing && self.audio_feedback.output_error.is_some(), |btn| {
                        btn.text_color(rgb(ds.warning))
                    })
                    .tooltip(move |window, cx| Tooltip::new(play_tip.clone()).build(window, cx))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.play_context();
                            cx.notify();
                        }),
                    )
            })
            .child(
                transport_action_btn(ds, "■", false, ds.text, btn_h).on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        this.stop_transport();
                        cx.notify();
                    }),
                ),
            )
            .child(
                transport_action_btn(ds, "●", rec, if rec { ds.danger } else { ds.muted }, btn_h)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.toggle_midi_record();
                            cx.notify();
                        }),
                    ),
            )
            .child(
                capsule_toggle(ds, audio_rec_label, audio_rec_on, audio_rec_color, btn_h)
                    .id("transport-audio-record")
                    .w(px(74.0))
                    .font_family("monospace")
                    .relative()
                    .overflow_hidden()
                    .when(audio_rec_on, |btn| {
                        let meter_w = (audio_rec_peak.clamp(0.0, 1.0) * 74.0).round();
                        btn.child(
                            div()
                                .absolute()
                                .left_0()
                                .bottom_0()
                                .h(px(2.5))
                                .w(px(meter_w))
                                .bg(rgb(if audio_rec_peak > 0.92 {
                                    ds.warning
                                } else {
                                    ds.danger
                                })),
                        )
                    })
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.toggle_audio_record(None);
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    )
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(|this, _, _, cx| {
                            this.toggle_audio_record_stereo();
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            )
            .child(
                capsule_toggle(ds, mon_label, mon_on, mon_color, btn_h)
                    .id("transport-input-monitor")
                    .w(px(mon_width))
                    .font_family("monospace")
                    .relative()
                    .overflow_hidden()
                    .tooltip(move |window, cx| Tooltip::new(mon_tooltip.clone()).build(window, cx))
                    .when(mon_on, |btn| {
                        let meter_w = (mon_peak.clamp(0.0, 1.0) * mon_width).round();
                        btn.child(
                            div()
                                .absolute()
                                .left_0()
                                .bottom_0()
                                .h(px(2.5))
                                .w(px(meter_w))
                                .bg(rgb(if mon_peak > 0.92 {
                                    ds.danger
                                } else {
                                    mon_color
                                })),
                        )
                    })
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.toggle_input_monitor();
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    )
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(|this, _, _, cx| {
                            this.cycle_track_monitor(None);
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            )
            .child(
                capsule_toggle(ds, "↻ Loop", self.audio_loop.is_some(), ds.accent, btn_h)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.toggle_audio_loop();
                            cx.notify();
                        }),
                    ),
            )
            .child(
                capsule_toggle(ds, "Punch", self.punch_in_out, ds.danger, btn_h)
                    .id("transport-punch")
                    .tooltip(|window, cx| {
                        Tooltip::new("Punch-In / Punch-Out (gates recording to Loop Brace or Time Selection)")
                            .build(window, cx)
                    })
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.toggle_punch_in_out();
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            )
            .child(
                capsule_toggle(ds, "Ovr", self.midi_overdub, ds.accent, btn_h)
                    .id("transport-midi-overdub")
                    .tooltip(|window, cx| {
                        Tooltip::new("MIDI Overdub · merge recorded MIDI into overlapping clip")
                            .build(window, cx)
                    })
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.toggle_midi_overdub();
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            )
            .children(self.render_mix_clear_badges(btn_h, cx))
            .child(
                capsule_toggle(
                    ds,
                    format!("♩ {metro_vol}%"),
                    metro_active_visual,
                    metro_color,
                    btn_h,
                )
                .id("transport-metronome")
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        this.toggle_metronome();
                        cx.stop_propagation();
                        cx.notify();
                    }),
                )
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(|this, _, _, cx| {
                        this.set_metronome_gain(0.75);
                        cx.stop_propagation();
                        cx.notify();
                    }),
                )
                .on_scroll(cx.listener(|this, event: &ScrollEvent, _, cx| {
                    let dy = f32::from(event.delta.pixel_delta(px(20.0)).y);
                    if dy != 0.0 {
                        let step = if event.modifiers.shift { 0.02 } else { 0.08 };
                        this.step_metronome_gain(dy.signum() * step);
                    }
                    cx.stop_propagation();
                    cx.notify();
                })),
            )
            .child(
                capsule_toggle(
                    ds,
                    count_in_label,
                    count_in_bars > 0,
                    if count_in_rem > 0 {
                        ds.danger
                    } else if count_in_bars > 0 {
                        ds.warning
                    } else {
                        ds.muted
                    },
                    btn_h,
                )
                .id("transport-count-in")
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        this.cycle_count_in();
                        cx.stop_propagation();
                        cx.notify();
                    }),
                ),
            )
            .child({
                let midi_tip = self.tr("transport.midi_capture_tooltip");
                capsule_toggle(ds, midi_label, false, midi_color, btn_h)
                    .id("transport-midi-capture")
                    .tooltip(move |window, cx| Tooltip::new(midi_tip).build(window, cx))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.capture_midi_to_track();
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    )
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(|this, _, _, cx| {
                            this.clear_midi_capture_buffer();
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    )
            })
    }

    fn render_timing_lcd(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let ds = &self.ds;
        let bpm_text = format!("{:.2}", self.timeline.tempo.bpm());
        let meter_label = self.timeline.meter.label();
        let count_in_rem = self.metronome.count_in_remaining();
        let (pos_unit, pos_label) = if count_in_rem > 0 {
            ("PRE", format!("-{count_in_rem}"))
        } else {
            ("POS", self.timeline.position_label())
        };

        let lcd_pos_color = if count_in_rem > 0 { 0xff4769 } else { 0x38e8ff };
        let lcd_bpm_color = if ds.is_dark() { ds.accent } else { 0xff8a3d };
        let lcd_meter_color = 0xf4f6fb;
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
            .child(lcd_unit(pos_unit))
            .child(lcd_value(ds, lcd_pos_color, 50.0, pos_label));

        let bpm_readout = div()
            .id("transport-bpm-lcd")
            .px(px(5.0))
            .py(px(2.0))
            .rounded(px(ds.radius_sm))
            .when(self.timeline.tempo_drag.is_some(), |display| {
                display.bg(rgb(0x282d3d))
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
            .child(lcd_unit("BPM"));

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

    fn render_utility_capsule(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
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
                        window.focus(&this.fx.view.read(cx).focus.clone(), cx);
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

fn transport_group(ds: &DesignSystem) -> Div {
    div()
        .min_w_0()
        .min_h(px(ds.transport_btn_size + 6.0))
        .px(px(5.0))
        .py(px(2.0))
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(4.0))
        .rounded(px(ds.radius_md))
        .bg(machined_fill(ds, ds.panel))
        .border_1()
        .border_color(rgb(ds.module_border()))
        .shadow(machined_bevel(ds, false))
}

fn transport_action_btn(ds: &DesignSystem, icon: &'static str, on: bool, c: u32, sz: f32) -> Div {
    flat_control(ds, on, c)
        .w(px(sz + 2.0))
        .h(px(sz))
        .rounded(px(ds.radius_md))
        .text_size(px(12.0))
        .text_color(rgb(if on { c } else { ds.text }))
        .child(icon)
}

fn capsule_toggle(
    ds: &DesignSystem,
    label: impl Into<SharedString>,
    active: bool,
    color: u32,
    height: f32,
) -> Div {
    flat_control(ds, active, color)
        .h(px(height))
        .py_0()
        .px(px(9.0))
        .gap(px(5.0))
        .flex_shrink_0()
        .flex()
        .items_center()
        .rounded(px(ds.radius_md))
        .text_size(px(ds.font_size_xs - 0.5))
        .font_weight(if active {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::MEDIUM
        })
        .text_color(rgb(if active { ds.text } else { ds.muted }))
        .when(active, |el| el.child(led_dot(color, 5.0, true)))
        .child(label.into())
}

fn lcd_step_button(ds: &DesignSystem, symbol: &'static str) -> Div {
    let hover = ds.panel_hover;
    div()
        .w(px(18.0))
        .h(px(18.0))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(ds.radius_sm))
        .bg(rgb(0x1e2230))
        .border_1()
        .border_color(rgba(0xffffff12))
        .hover(move |el| el.bg(rgb(hover)))
        .cursor_pointer()
        .text_color(rgb(0xd8deeb))
        .text_size(px(ds.font_size_xs))
        .child(symbol.to_owned())
}

fn lcd_unit(text: &'static str) -> Div {
    div()
        .text_size(px(9.5))
        .text_color(rgb(0x7c859e))
        .child(text)
}

fn lcd_value(ds: &DesignSystem, color: u32, min_w: f32, text: impl Into<SharedString>) -> Div {
    div()
        .font_family("monospace")
        .min_w(px(min_w))
        .text_size(px(ds.font_size_xs + 1.0))
        .font_weight(FontWeight::BOLD)
        .text_color(rgb(color))
        .child(text.into())
}

impl DawApp {
    fn render_cpu_telemetry(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let ds = &self.ds;
        let (dsp_pct, xruns) = self
            .player
            .as_ref()
            .map_or((0.0, 0), |p| (p.dsp_load_pct(), p.xrun_count()));
        let cpu_color = if xruns > 0 || dsp_pct >= 85.0 {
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
        let rate = self
            .settings
            .audio
            .saved
            .sample_rate
            .unwrap_or(48_000)
            .max(1);
        let pdc_ms = pdc_samples as f64 / f64::from(rate) * 1000.0;
        let cpu_tip: SharedString = format!(
            "RT Audio DSP load: {dsp_pct:.1}% · XRuns: {xruns} · PDC: {pdc_ms:.1} ms ({pdc_samples} samples @ {rate} Hz) · click to reset XRun LED"
        )
        .into();
        let label = if xruns > 0 {
            format!("CPU {:2.0}% · XR {xruns}", dsp_pct)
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
            .border_color(rgba((cpu_color << 8) | if xruns > 0 { 0xaa } else { 0x44 }))
            .flex()
            .items_center()
            .gap(px(4.0))
            .cursor_pointer()
            .tooltip(move |window, cx| Tooltip::new(cpu_tip.clone()).build(window, cx))
            .child(led_dot(cpu_color, 4.5, self.player.is_some() || xruns > 0))
            .child(
                div()
                    .font_family("monospace")
                    .text_size(px(9.5))
                    .font_weight(if xruns > 0 {
                        FontWeight::BOLD
                    } else {
                        FontWeight::MEDIUM
                    })
                    .text_color(rgb(if xruns > 0 { ds.danger } else { ds.text }))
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

    fn render_mix_clear_badges(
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
        let hold = self.master_true_peak_hold();
        let clipped = hold >= 1.0;
        let (label, color) = if clipped {
            let db = 20.0 * hold.log10();
            (format!("CLIP {db:+.1}"), ds.danger)
        } else if hold > 1e-4 {
            let db = 20.0 * hold.log10();
            (format!("{db:+.1} dB"), ds.muted)
        } else {
            ("-∞ dB".into(), ds.muted)
        };
        let tip: SharedString = if clipped {
            "Master True Peak > 0 dBFS · Click to reset CLIP latch".into()
        } else {
            "Master True Peak Hold · Click to reset".into()
        };
        div()
            .id("transport-master-clip")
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
