//! Controles declarados por el componente seleccionado (Hay Filter / EQ y scripts Lua).
mod response;
use crate::ui::{
    DawApp, DesignSystem,
    components::{
        button::flat_control,
        curve_overlay::{
            CurveAnchor, CurveGesture, CurveModel, CurvePath, GestureHandler, interactive_curve_box,
        },
        slider::{FractionSet, Reset, param_slider},
    },
    fx::FxTarget,
};
use elevate::musical::{
    fx::{FxEdit, FxId, FxKind, SidechainSource},
    track::{MASTER_TRACK_ID, TrackDevice, TrackId},
};
use gpui::{Context, Div, MouseButton, div, prelude::*, px, relative, rgb};
use std::rc::Rc;

const COMP_ID: &str = "hay.fx.compressor";
const LIMITER_ID: &str = "hay.fx.limiter";
const ECHO_ID: &str = "hay.fx.echo";
const REVERB_ID: &str = "hay.fx.reverb";
const TRANSIENT_ID: &str = "hay.fx.transient";
const SATURATOR_ID: &str = "hay.fx.saturator";
const OTT_ID: &str = "hay.fx.ott";
const UTILITY_PRO_ID: &str = "hay.fx.utility_pro";
const SHAPER_ID: &str = "hay.fx.shaper";
const DISPERSER_ID: &str = "hay.fx.disperser";
const MODULATION_ID: &str = "hay.fx.modulation";
const MULTIBAND_FILTER_ID: &str = "hay.fx.multiband_filter";
const EROSION_ID: &str = "hay.fx.erosion";

impl DawApp {
    pub(in crate::ui) fn selected_lua_component(&self) -> Option<FxTarget> {
        let target = self.fx.current?;
        let selected_track = self.active_fx_track_id()?;
        (target.track == selected_track
            && self.lua_components.instances.contains_key(&target.node?)
            && self.fx_node(target).is_some())
        .then_some(target)
    }

    pub(in crate::ui) fn selected_vst3_fx(&self) -> Option<FxTarget> {
        let target = self.fx.current?;
        let selected_track = self.active_fx_track_id()?;
        if target.track != selected_track {
            return None;
        }
        let node = self.fx_node(target)?;
        matches!(
            node.kind,
            FxKind::Effect {
                plugin_id: TrackDevice::Vst3 { .. },
                ..
            }
        )
        .then_some(target)
    }

    pub(super) fn render_vst3_fx_controls(&self, target: FxTarget, cx: &mut Context<Self>) -> Div {
        let id = target.node.unwrap();
        let node = self.fx_node(target).unwrap();
        let ds = &self.ds;
        div()
            .p_3()
            .flex()
            .flex_col()
            .gap_2()
            .bg(rgb(ds.panel_dark))
            .border_t_1()
            .border_color(rgb(ds.frame_border()))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(rgb(ds.text))
                            .child(node.name.clone()),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                flat_control(ds, false, ds.cyan)
                                    .id(("vst3-gui-open", id.0 as usize))
                                    .px(px(7.))
                                    .py(px(2.))
                                    .text_xs()
                                    .text_color(rgb(ds.cyan))
                                    .child("Abrir GUI")
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, _, _, cx| {
                                            if let Err(e) =
                                                this.execute_fx_at(target, "fx.parameters")
                                            {
                                                this.status_message = e;
                                            }
                                            cx.stop_propagation();
                                            cx.notify();
                                        }),
                                    ),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(ds.muted))
                                    .child("VST3 · Bus Aux #2"),
                            ),
                    ),
            )
            .child(self.render_sidechain_bar(
                target.track,
                id,
                node.sidechain,
                "SIDECHAIN · AUDIO FROM (VST3)",
                cx,
            ))
    }

    pub(super) fn render_sidechain_bar(
        &self,
        track: TrackId,
        fx_id: FxId,
        current: Option<SidechainSource>,
        title: &'static str,
        cx: &mut Context<Self>,
    ) -> Div {
        let ds = &self.ds;
        let active_amber = 0xf59e0b_u32;
        let pill = |label: String, source: Option<SidechainSource>, cx: &mut Context<Self>| {
            let selected = current == source;
            let accent = if source.is_some() {
                active_amber
            } else {
                ds.accent
            };
            flat_control(ds, selected, accent)
                .px(px(7.))
                .py(px(3.))
                .text_xs()
                .text_color(rgb(if selected { accent } else { ds.text }))
                .child(label)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        if let Err(e) = this.edit_fx(track, FxEdit::Sidechain(fx_id, source)) {
                            this.status_message = e;
                        }
                        cx.stop_propagation();
                        cx.notify();
                    }),
                )
        };

        let mut pills = vec![
            pill("Off".into(), None, cx),
            pill("Drums".into(), Some(SidechainSource::Drums), cx),
        ];
        for candidate in &self.tracks {
            if candidate.id == track || track == MASTER_TRACK_ID {
                continue;
            }
            pills.push(pill(
                candidate.name.to_string(),
                Some(SidechainSource::Track(candidate.id)),
                cx,
            ));
        }

        div()
            .flex()
            .flex_col()
            .gap_1()
            .p_2()
            .rounded(px(ds.radius_sm))
            .bg(rgb(ds.panel))
            .border_1()
            .border_color(rgb(if current.is_some() {
                active_amber
            } else {
                ds.frame_border()
            }))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_xs()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(rgb(if current.is_some() {
                                active_amber
                            } else {
                                ds.muted
                            }))
                            .child(title),
                    )
                    .when(current.is_some(), |row| {
                        row.child(
                            div()
                                .text_xs()
                                .text_color(rgb(active_amber))
                                .child("ACTIVO"),
                        )
                    }),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_1()
                    .children(pills),
            )
    }

    pub(super) fn render_lua_component_controls(
        &self,
        target: FxTarget,
        cx: &mut Context<Self>,
    ) -> Div {
        let id = target.node.unwrap();
        let effect = &self.lua_components.instances[&id];
        let node = self.fx_node(target).unwrap();
        let FxKind::Effect { parameters, .. } = &node.kind else {
            unreachable!()
        };
        let location = if target.track == elevate::musical::track::MASTER_TRACK_ID {
            Some("Bus Master".to_string())
        } else {
            self.tracks.get(self.cursor_row).map(|track| {
                let bands = track.chain.bands();
                let band = bands.iter().position(|band| {
                    track
                        .chain
                        .find(band.chain)
                        .is_some_and(|branch| branch.find(id).is_some())
                });
                match band {
                    Some(i) => format!(
                        "Pista {} · {}",
                        track.name,
                        super::tejer::band_name(i, bands.len())
                    ),
                    None => format!("Pista {}", track.name),
                }
            })
        };

        let ds = &self.ds;
        let track = target.track;
        let desc = effect.descriptor();
        let is_comp = desc.id == COMP_ID;
        let is_limiter = desc.id == LIMITER_ID;
        let is_echo = desc.id == ECHO_ID;
        let is_reverb = desc.id == REVERB_ID;
        let is_transient = desc.id == TRANSIENT_ID;
        let is_saturator = desc.id == SATURATOR_ID;
        let is_ott = desc.id == OTT_ID;
        let is_utility_pro = desc.id == UTILITY_PRO_ID;
        let is_shaper = desc.id == SHAPER_ID;
        let is_disperser = desc.id == DISPERSER_ID;
        let is_modulation = desc.id == MODULATION_ID;
        let is_multiband_filter = desc.id == MULTIBAND_FILTER_ID;
        let is_erosion = desc.id == EROSION_ID;
        let tempo_sync =
            (is_echo || is_reverb) && parameters.get(&9).copied().unwrap_or(0.0) >= 0.5;
        let mod_sync = is_modulation && parameters.get(&1).copied().unwrap_or(0.0) >= 0.5;
        let mut choice_rows = Vec::new();
        let mut slider_items = Vec::new();

        for control in &desc.controls {
            let parameter = control.id;
            // En Echo y Reverb, ocultar divisiones en modo Time y sliders ms/s en modo Sync.
            if (is_echo || is_reverb) && !tempo_sync && (parameter == 10 || parameter == 11) {
                continue;
            }
            if (is_echo || is_reverb) && tempo_sync && (parameter == 1 || parameter == 2) {
                continue;
            }
            // En Hay Mod, mostrar Rate Hz en modo Hz y divisiones en modo Sync.
            if is_modulation && !mod_sync && parameter == 3 {
                continue;
            }
            if is_modulation && mod_sync && parameter == 2 {
                continue;
            }
            let spec = control.clone();
            let default = control.default;
            let value = parameters.get(&parameter).copied().unwrap_or(default);
            if !control.choices.is_empty() {
                let show_prefix = ((is_echo || is_reverb) && (parameter == 10 || parameter == 11))
                    || is_multiband_filter;
                let prefix_color = if is_multiband_filter {
                    match parameter {
                        3 => ds.orange,
                        7 => ds.cyan,
                        11 => ds.pink,
                        _ => ds.muted,
                    }
                } else {
                    ds.muted
                };
                let mut row = div().flex().flex_wrap().items_center().gap_1();
                if show_prefix {
                    row = row.child(
                        div()
                            .w(px(36.))
                            .text_xs()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(rgb(prefix_color))
                            .child(control.label.clone()),
                    );
                }
                choice_rows.push(row.children(control.choices.iter().enumerate().map(
                    |(i, label)| {
                        let active = value == i as f32;
                        let accent = if is_multiband_filter {
                            match parameter {
                                2 => match i {
                                    1 => ds.orange,
                                    2 => ds.cyan,
                                    3 => ds.pink,
                                    _ => ds.success,
                                },
                                3 => ds.orange,
                                7 => ds.cyan,
                                11 => ds.pink,
                                _ => ds.accent,
                            }
                        } else if (is_echo || is_reverb) && (parameter == 9 && i == 1) {
                            ds.cyan
                        } else if (is_echo || is_reverb) && parameter == 10 {
                            ds.cyan
                        } else if (is_echo || is_reverb) && parameter == 11 {
                            0xf59e0b
                        } else if i >= 4 {
                            ds.cyan
                        } else {
                            ds.accent
                        };
                        flat_control(ds, active, accent)
                            .px(px(7.))
                            .py(px(3.))
                            .text_xs()
                            .text_color(rgb(if active { accent } else { ds.text }))
                            .child(label.clone())
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, _, cx| {
                                    if let Err(e) = this
                                        .edit_fx(track, FxEdit::Parameter(id, parameter, i as f32))
                                    {
                                        this.status_message = e;
                                    }
                                    cx.stop_propagation();
                                    cx.notify();
                                }),
                            )
                    },
                )));
            } else {
                let set: FractionSet = Rc::new(cx.listener(move |this, fraction: &f32, _, cx| {
                    if this.lfo_map_armed() {
                        this.complete_lfo_map(
                            track,
                            elevate::musical::track_automation::AutomationParam::FxParam {
                                fx: id,
                                param: parameter,
                            },
                        );
                        cx.notify();
                        return;
                    }
                    if this.midi_mapper.learn_mode() {
                        this.arm_midi_learn(elevate::musical::midi_map::MidiBindTarget::FxParam {
                            track,
                            fx: id,
                            param: parameter,
                        });
                        cx.notify();
                        return;
                    }
                    if let Err(error) = this.edit_fx(
                        track,
                        FxEdit::Parameter(id, parameter, spec.from_fraction(*fraction)),
                    ) {
                        this.status_message = error;
                    }
                    cx.notify();
                }));
                let reset: Reset = Rc::new(cx.listener(move |this, _, _, cx| {
                    if let Err(error) =
                        this.edit_fx(track, FxEdit::Parameter(id, parameter, default))
                    {
                        this.status_message = error;
                    }
                    cx.notify();
                }));
                let readout = if control.unit == "Hz" {
                    if value >= 1000.0 {
                        format!("{:.2} kHz", value / 1000.0)
                    } else {
                        format!("{value:.0} Hz")
                    }
                } else if control.unit == "dB" {
                    format!("{value:+.1} dB")
                } else if control.unit == "ms" {
                    if value < 1.0 {
                        format!("{value:.2} ms")
                    } else if value < 10.0 {
                        format!("{value:.1} ms")
                    } else {
                        format!("{value:.0} ms")
                    }
                } else if control.unit == ":1" {
                    format!("{value:.1}:1")
                } else if control.unit == "%" {
                    format!("{value:.0}%")
                } else if control.unit == "s" {
                    format!("{value:.2} s")
                } else {
                    format!("{value:.2} {}", control.unit)
                };
                slider_items.push(param_slider(
                    ds,
                    control.label.clone().into(),
                    readout,
                    control.fraction(value),
                    set,
                    reset,
                ));
            }
        }

        let mut panel = div()
            .p_3()
            .flex()
            .flex_col()
            .gap_2()
            .bg(rgb(ds.panel_dark))
            .border_t_1()
            .border_color(rgb(ds.frame_border()))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(rgb(ds.text))
                            .child(desc.name.clone()),
                    )
                    .when_some(location, |header, location| {
                        header.child(div().text_xs().text_color(rgb(ds.muted)).child(location))
                    }),
            )
            .children(choice_rows);

        let bpm = self.timeline.tempo.bpm();
        if is_comp || is_limiter {
            panel = panel.child(render_gr_meter(ds, effect.gain_reduction_db()));
        }
        if is_transient {
            let attack = parameters.get(&0).copied().unwrap_or(0.0);
            let sustain = parameters.get(&1).copied().unwrap_or(0.0);
            let speed = parameters.get(&2).copied().unwrap_or(50.0);
            panel = panel
                .child(render_bipolar_db_meter(
                    ds,
                    "Transient Gain",
                    effect.gain_reduction_db(),
                ))
                .child(render_transient_curve(
                    ds, track, id, attack, sustain, speed, cx,
                ));
            if track != MASTER_TRACK_ID {
                panel = panel.child(self.render_sidechain_bar(
                    track,
                    id,
                    node.sidechain,
                    "DETECTOR SIDECHAIN",
                    cx,
                ));
            }
        }
        if is_saturator {
            let drive = parameters.get(&0).copied().unwrap_or(6.0);
            let bias = parameters.get(&1).copied().unwrap_or(0.0);
            let tone = parameters.get(&2).copied().unwrap_or(0.0);
            let mode = parameters.get(&5).copied().unwrap_or(0.0).round() as u8;
            let os = parameters.get(&6).copied().unwrap_or(1.0) >= 0.5;
            panel = panel
                .child(render_drive_meter(ds, effect.gain_reduction_db()))
                .child(render_saturator_curve(
                    ds, track, id, drive, bias, tone, mode, os, cx,
                ));
        }
        if is_ott {
            let depth = parameters.get(&0).copied().unwrap_or(50.0);
            let time = parameters.get(&1).copied().unwrap_or(100.0);
            let low = parameters.get(&4).copied().unwrap_or(0.0);
            let mid = parameters.get(&5).copied().unwrap_or(0.0);
            let high = parameters.get(&6).copied().unwrap_or(0.0);
            let upward = parameters.get(&7).copied().unwrap_or(100.0);
            let downward = parameters.get(&8).copied().unwrap_or(100.0);
            panel = panel
                .child(render_bipolar_db_meter(
                    ds,
                    "OTT Dynamics",
                    effect.gain_reduction_db(),
                ))
                .child(render_ott_curve(
                    ds, track, id, depth, time, low, mid, high, upward, downward, cx,
                ));
        }
        if is_utility_pro {
            let gain = parameters.get(&0).copied().unwrap_or(0.0);
            let width = parameters.get(&1).copied().unwrap_or(100.0);
            let bass_mono = parameters.get(&2).copied().unwrap_or(0.0) >= 0.5;
            let bass_freq = parameters.get(&3).copied().unwrap_or(120.0);
            panel = panel.child(render_utility_pro_curve(
                ds, track, id, gain, width, bass_mono, bass_freq, cx,
            ));
        }
        if is_shaper {
            let shape = parameters.get(&0).copied().unwrap_or(0.0).round() as u8;
            let rate = parameters.get(&1).copied().unwrap_or(2.0).round() as u8;
            let depth = parameters.get(&2).copied().unwrap_or(80.0);
            let curve = parameters.get(&3).copied().unwrap_or(0.0);
            let phase = parameters.get(&5).copied().unwrap_or(0.0);
            let split_hz = parameters.get(&6).copied().unwrap_or(20.0);
            panel = panel
                .child(render_gr_meter(ds, effect.gain_reduction_db()))
                .child(render_shaper_curve(
                    ds, track, id, shape, rate, depth, curve, phase, split_hz, cx,
                ));
        }
        if is_disperser {
            let freq = parameters.get(&0).copied().unwrap_or(220.0);
            let amount = parameters.get(&1).copied().unwrap_or(16.0);
            let pinch = parameters.get(&2).copied().unwrap_or(50.0);
            let spread = parameters.get(&3).copied().unwrap_or(0.0);
            panel = panel.child(render_disperser_curve(
                ds, track, id, freq, amount, pinch, spread, cx,
            ));
        }
        if is_modulation {
            let mode = parameters.get(&0).copied().unwrap_or(0.0).round() as u8;
            let sync = parameters.get(&1).copied().unwrap_or(0.0) >= 0.5;
            let rate_hz = parameters.get(&2).copied().unwrap_or(0.8);
            let rate_div = parameters.get(&3).copied().unwrap_or(2.0).round() as u8;
            let depth = parameters.get(&4).copied().unwrap_or(55.0);
            let feedback = parameters.get(&5).copied().unwrap_or(25.0);
            let stereo = parameters.get(&6).copied().unwrap_or(90.0);
            panel = panel.child(render_modulation_curve(
                ds, track, id, mode, sync, rate_hz, rate_div, depth, feedback, stereo, cx,
            ));
        }
        if is_erosion {
            let mode = parameters.get(&0).copied().unwrap_or(1.0).round() as u8;
            let freq = parameters.get(&1).copied().unwrap_or(3500.0);
            let width = parameters.get(&2).copied().unwrap_or(1.5);
            let amount = parameters.get(&3).copied().unwrap_or(35.0);
            panel = panel.child(render_erosion_curve(
                ds, track, id, mode, freq, width, amount, cx,
            ));
        }
        if is_multiband_filter {
            let low_xover = parameters.get(&0).copied().unwrap_or(200.0);
            let high_xover = parameters.get(&1).copied().unwrap_or(2400.0);
            let solo = parameters.get(&2).copied().unwrap_or(0.0).round() as usize;
            let modes = [
                parameters.get(&3).copied().unwrap_or(0.0).round() as usize,
                parameters.get(&7).copied().unwrap_or(0.0).round() as usize,
                parameters.get(&11).copied().unwrap_or(0.0).round() as usize,
            ];
            let cutoffs = [
                parameters.get(&4).copied().unwrap_or(180.0),
                parameters.get(&8).copied().unwrap_or(1200.0),
                parameters.get(&12).copied().unwrap_or(6500.0),
            ];
            let qs = [
                parameters.get(&5).copied().unwrap_or(0.71),
                parameters.get(&9).copied().unwrap_or(0.71),
                parameters.get(&13).copied().unwrap_or(0.71),
            ];
            let gains = [
                parameters.get(&6).copied().unwrap_or(0.0),
                parameters.get(&10).copied().unwrap_or(0.0),
                parameters.get(&14).copied().unwrap_or(0.0),
            ];
            let mix = parameters.get(&15).copied().unwrap_or(100.0);
            let sr = f64::from(self.settings.audio.saved.sample_rate.unwrap_or(48_000));
            panel = panel.child(render_multiband_filter_curve(
                ds, track, id, sr, low_xover, high_xover, solo, modes, cutoffs, qs, gains, mix, cx,
            ));
        }
        if is_comp {
            let threshold = parameters.get(&0).copied().unwrap_or(-18.0);
            let ratio = parameters.get(&1).copied().unwrap_or(4.0);
            let knee = parameters.get(&4).copied().unwrap_or(6.0);
            panel = panel.child(render_compressor_curve(
                ds, track, id, threshold, ratio, knee, cx,
            ));
            if track != MASTER_TRACK_ID {
                panel = panel.child(self.render_sidechain_bar(
                    track,
                    id,
                    node.sidechain,
                    "SIDECHAIN · AUDIO FROM",
                    cx,
                ));
            }
        }
        if is_echo {
            let mode = parameters.get(&0).copied().unwrap_or(0.0) as u8;
            let time_l = parameters.get(&1).copied().unwrap_or(375.0);
            let time_r = parameters.get(&2).copied().unwrap_or(375.0);
            let feedback = parameters.get(&3).copied().unwrap_or(42.0);
            let lp_hz = parameters.get(&5).copied().unwrap_or(6500.0);
            let div_l = parameters.get(&10).copied().unwrap_or(3.0).round() as u8;
            let div_r = parameters.get(&11).copied().unwrap_or(3.0).round() as u8;
            panel = panel.child(render_echo_visualizer(
                ds, track, id, mode, tempo_sync, bpm, time_l, time_r, div_l, div_r, feedback,
                lp_hz, cx,
            ));
        }
        if is_reverb {
            let freeze = parameters.get(&0).copied().unwrap_or(0.0) >= 0.5;
            let predelay = parameters.get(&1).copied().unwrap_or(18.0);
            let decay = parameters.get(&2).copied().unwrap_or(2.4);
            let size = parameters.get(&3).copied().unwrap_or(65.0);
            let mix = parameters.get(&8).copied().unwrap_or(32.0);
            let pre_div = parameters.get(&10).copied().unwrap_or(2.0).round() as u8;
            let decay_div = parameters.get(&11).copied().unwrap_or(2.0).round() as u8;
            panel = panel.child(render_reverb_visualizer(
                ds, track, id, freeze, tempo_sync, bpm, predelay, decay, pre_div, decay_div, size,
                mix, cx,
            ));
        }

        // Curva interactiva protagonista arriba (con espectro Pre/Post en vivo)
        if let Some(resp_node) = desc.response_node {
            let rate = effect.sample_rate() as f64;
            let on_edit: response::ParameterEditFn = Rc::new(cx.listener(
                move |this, &(parameter, value): &(u32, f32), _, cx| {
                    if let Err(error) = this.edit_fx(track, FxEdit::Parameter(id, parameter, value))
                    {
                        this.status_message = error;
                    }
                    cx.notify();
                },
            ));
            panel = panel
                .child(response::plot(
                    ds,
                    desc,
                    parameters,
                    resp_node,
                    rate,
                    self.fx.analyzers.comparison(id, id, ds),
                    on_edit,
                ))
                .child(crate::ui::components::curve_overlay::spectrum_legend(
                    ds,
                    "Entrada",
                    "Salida".into(),
                    "Curva",
                ));
        }

        if !slider_items.is_empty() {
            panel = panel.child(div().flex().flex_wrap().gap_2().children(slider_items));
        }

        panel
    }
}

/// Medidor de Gain Reduction (GR) estilo Ableton: barra ámbar que desciende de derecha a izquierda.
fn render_gr_meter(ds: &DesignSystem, gr_db: f32) -> Div {
    let gr_mag = gr_db.abs().clamp(0.0, 30.0);
    let frac = (gr_mag / 24.0).clamp(0.0, 1.0);
    let amber = 0xf59e0b_u32;
    let active = gr_mag > 0.1;
    let label = if active {
        format!("-{gr_mag:.1} dB")
    } else {
        "0.0 dB".to_owned()
    };
    div()
        .flex()
        .flex_col()
        .gap_1()
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .text_xs()
                .child(div().text_color(rgb(ds.muted)).child("GR (Reducción)"))
                .child(
                    div()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(rgb(if active { amber } else { ds.muted }))
                        .child(label),
                ),
        )
        .child(
            div()
                .h(px(8.))
                .w_full()
                .rounded(px(3.))
                .bg(rgb(ds.panel))
                .border_1()
                .border_color(rgb(ds.frame_border()))
                .flex()
                .justify_end()
                .overflow_hidden()
                .child(div().h_full().w(relative(frac)).bg(rgb(amber))),
        )
}

/// Curva de transferencia interactiva (Entrada vs Salida dB) estilo Ableton Live Compressor.
fn render_compressor_curve(
    ds: &DesignSystem,
    track: TrackId,
    fx_id: FxId,
    threshold_db: f32,
    ratio: f32,
    knee_db: f32,
    cx: &mut Context<DawApp>,
) -> impl IntoElement {
    let db_to_norm = |db: f32| ((db + 60.0) / 60.0).clamp(0.0, 1.0);
    let transfer_out = |in_db: f32| -> f32 {
        let half_knee = 0.5 * knee_db;
        let over = in_db - threshold_db;
        let excess = if knee_db <= 0.01 {
            over.max(0.0)
        } else if over <= -half_knee {
            0.0
        } else if over >= half_knee {
            over
        } else {
            let x = over + half_knee;
            (x * x) / (2.0 * knee_db)
        };
        let gr = excess * (1.0 - 1.0 / ratio.max(1.0));
        (in_db - gr).clamp(-60.0, 0.0)
    };

    let curve_pts: Vec<(f32, f32)> = (0..=60)
        .map(|i| {
            let in_db = -60.0 + i as f32;
            (db_to_norm(in_db), db_to_norm(transfer_out(in_db)))
        })
        .collect();
    let thresh_norm = db_to_norm(threshold_db);

    let model = CurveModel {
        grid_x: vec![0.25, 0.5, 0.75],
        grid_y: vec![0.25, 0.5, 0.75],
        curves: vec![
            CurvePath {
                points: vec![(0.0, 0.0), (1.0, 1.0)],
                color: ds.muted,
                stroke_px: 1.0,
                fill_alpha: 0,
            },
            CurvePath {
                points: curve_pts,
                color: 0xf59e0b,
                stroke_px: 2.0,
                fill_alpha: 24,
            },
        ],
        anchors: vec![CurveAnchor {
            x: thresh_norm,
            y: thresh_norm,
            stem: false,
            crosshair: true,
            color: ds.cyan,
        }],
        header: "TRANSFERENCIA".into(),
        readout: format!("{threshold_db:.1} dB · {ratio:.1}:1 · Knee {knee_db:.1} dB").into(),
        x_labels: vec![
            "-60".into(),
            "-45".into(),
            "-30".into(),
            "-15".into(),
            "0 dB".into(),
        ],
        height_px: 120.0,
        ..Default::default()
    };

    let on_gesture: GestureHandler =
        Rc::new(cx.listener(move |this, gesture: &CurveGesture, _, cx| {
            match *gesture {
                CurveGesture::Move { x, y } => {
                    let next_thresh = (-60.0 + x.clamp(0.0, 1.0) * 60.0).clamp(-60.0, 0.0);
                    // Arrastrar verticalmente hacia abajo respecto a la diagonal sube el ratio.
                    let pull = (x - y).clamp(0.0, 1.0);
                    let next_ratio = (1.0 + pull * 19.0).clamp(1.0, 20.0);
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 0, next_thresh));
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 1, next_ratio));
                }
                CurveGesture::Wheel { delta, fine } => {
                    let step = if fine { 0.5 } else { 1.5 };
                    let next_knee = (knee_db + delta.signum() * step).clamp(0.0, 18.0);
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 4, next_knee));
                }
                CurveGesture::Reset => {
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 0, -18.0));
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 1, 4.0));
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 4, 6.0));
                }
                CurveGesture::Commit => {}
            }
            cx.notify();
        }));

    interactive_curve_box(
        gpui::ElementId::Name(format!("comp-curve-{}", fx_id.0).into()),
        ds,
        model,
        on_gesture,
    )
}

/// Visualizador interactivo de ecos L/R y decaimiento por Feedback estilo Ableton Echo.
#[allow(clippy::too_many_arguments)]
fn render_echo_visualizer(
    ds: &DesignSystem,
    track: TrackId,
    fx_id: FxId,
    mode: u8,
    sync: bool,
    bpm: f64,
    time_l_ms: f32,
    time_r_ms: f32,
    div_l: u8,
    div_r: u8,
    feedback_pct: f32,
    lp_hz: f32,
    cx: &mut Context<DawApp>,
) -> impl IntoElement {
    let eff_l = if sync {
        elevate::primitives::echo::division_ms(div_l, bpm)
    } else {
        time_l_ms
    };
    let eff_r = if sync {
        elevate::primitives::echo::division_ms(div_r, bpm)
    } else {
        time_r_ms
    };
    let fb = (feedback_pct / 100.0).clamp(0.0, 0.95);
    let span_ms = (eff_l.max(eff_r) * 5.0).clamp(600.0, 4000.0);
    let mut left_curve = vec![(0.0, 0.0), (0.0, 0.92), (0.008, 0.0)];
    let mut right_curve = vec![(0.0, 0.0)];

    for tap in 1..=8 {
        let amp = (0.92 * fb.powi(tap - 1)).clamp(0.02, 0.92);
        let tl = (eff_l * tap as f32) / span_ms;
        let tr = if mode == 1 {
            (eff_r * (tap as f32 - 0.5)) / span_ms
        } else {
            (eff_r * tap as f32) / span_ms
        };
        if tl <= 0.99 {
            left_curve.push(((tl - 0.006).max(0.0), 0.0));
            left_curve.push((tl, amp));
            left_curve.push(((tl + 0.008).min(1.0), 0.0));
        }
        if tr > 0.0 && tr <= 0.99 {
            let amp_r = if mode == 1 { amp * 0.92 } else { amp * 0.85 };
            right_curve.push(((tr - 0.006).max(0.0), 0.0));
            right_curve.push((tr, amp_r));
            right_curve.push(((tr + 0.008).min(1.0), 0.0));
        }
    }
    left_curve.push((1.0, 0.0));
    right_curve.push((1.0, 0.0));

    let norm_x = if sync {
        (f32::from(div_l) / 8.0).clamp(0.0, 1.0)
    } else {
        ((eff_l / 1.0).ln() / 2000.0_f32.ln()).clamp(0.0, 1.0)
    };
    let norm_y = (feedback_pct / 95.0).clamp(0.0, 1.0);
    let mode_tag = match mode {
        1 => "Ping Pong",
        2 => "Mid/Side",
        _ => "Stereo",
    };
    let header = if sync {
        format!("ECHO · {mode_tag} · SYNC {bpm:.0}")
    } else {
        format!("ECHO · {mode_tag}")
    };
    let readout = if sync {
        format!(
            "L {} · R {} · FB {feedback_pct:.0}%",
            elevate::primitives::echo::division_label(div_l),
            elevate::primitives::echo::division_label(div_r),
        )
    } else {
        format!("L {eff_l:.0} ms · R {eff_r:.0} ms · FB {feedback_pct:.0}%")
    };

    let model = CurveModel {
        grid_x: vec![0.25, 0.5, 0.75],
        grid_y: vec![0.33, 0.66],
        curves: vec![
            CurvePath {
                points: right_curve,
                color: 0xf59e0b,
                stroke_px: 1.6,
                fill_alpha: 20,
            },
            CurvePath {
                points: left_curve,
                color: ds.cyan,
                stroke_px: 2.0,
                fill_alpha: 28,
            },
        ],
        anchors: vec![CurveAnchor {
            x: norm_x,
            y: norm_y,
            stem: true,
            crosshair: false,
            color: ds.accent,
        }],
        header: header.into(),
        readout: readout.into(),
        x_labels: vec![
            "0".into(),
            format!("{:.0} ms", span_ms * 0.25).into(),
            format!("{:.0} ms", span_ms * 0.5).into(),
            format!("{:.0} ms", span_ms * 0.75).into(),
            format!("{:.0} ms", span_ms).into(),
        ],
        height_px: 112.0,
        ..Default::default()
    };

    let ratio_rl = (time_r_ms / time_l_ms.max(1.0)).clamp(0.25, 4.0);
    let on_gesture: GestureHandler =
        Rc::new(cx.listener(move |this, gesture: &CurveGesture, _, cx| {
            match *gesture {
                CurveGesture::Move { x, y } => {
                    if sync {
                        let next_div = (x.clamp(0.0, 1.0) * 8.0).round().clamp(0.0, 8.0);
                        let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 10, next_div));
                        let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 11, next_div));
                    } else {
                        let next_l = 2000.0_f32.powf(x.clamp(0.0, 1.0)).clamp(1.0, 2000.0);
                        let next_r = (next_l * ratio_rl).clamp(1.0, 2000.0);
                        let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 1, next_l));
                        let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 2, next_r));
                    }
                    let next_fb = (y.clamp(0.0, 1.0) * 95.0).clamp(0.0, 95.0);
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 3, next_fb));
                }
                CurveGesture::Wheel { delta, fine } => {
                    let mult = if delta > 0.0 {
                        if fine { 1.05 } else { 1.18 }
                    } else if fine {
                        1.0 / 1.05
                    } else {
                        1.0 / 1.18
                    };
                    let next_lp = (lp_hz * mult).clamp(500.0, 20000.0);
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 5, next_lp));
                }
                CurveGesture::Reset => {
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 1, 375.0));
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 2, 375.0));
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 10, 3.0));
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 11, 3.0));
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 3, 42.0));
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 5, 6500.0));
                }
                CurveGesture::Commit => {}
            }
            cx.notify();
        }));

    interactive_curve_box(
        gpui::ElementId::Name(format!("echo-vis-{}", fx_id.0).into()),
        ds,
        model,
        on_gesture,
    )
}

/// Visualizador interactivo de envolvente Pre-Delay + Decay / Freeze estilo Ableton Reverb.
#[allow(clippy::too_many_arguments)]
fn render_reverb_visualizer(
    ds: &DesignSystem,
    track: TrackId,
    fx_id: FxId,
    freeze: bool,
    sync: bool,
    bpm: f64,
    predelay_ms: f32,
    decay_s: f32,
    pre_div: u8,
    decay_div: u8,
    size_pct: f32,
    mix_pct: f32,
    cx: &mut Context<DawApp>,
) -> impl IntoElement {
    let eff_pre = if sync {
        elevate::primitives::reverb::predelay_sync_ms(pre_div, bpm)
    } else {
        predelay_ms
    };
    let eff_decay = if sync {
        elevate::primitives::reverb::decay_sync_s(decay_div, bpm)
    } else {
        decay_s
    };
    let span_s = (eff_decay * 1.25).clamp(1.0, 22.0);
    let pre_x = ((eff_pre * 0.001) / span_s).clamp(0.0, 0.25);
    let wet_h = (0.25 + (mix_pct / 100.0) * 0.7).clamp(0.2, 0.95);

    let mut env = vec![(0.0, 0.0), (0.0, 0.95), (0.006, 0.0), (pre_x, 0.0)];
    for i in 0..=48 {
        let t_frac = i as f32 / 48.0;
        let x = pre_x + t_frac * (1.0 - pre_x);
        let t_sec = t_frac * (span_s - eff_pre * 0.001).max(0.1);
        let y = if freeze {
            wet_h * 0.86
        } else {
            let lin = 10.0_f32.powf(-3.0 * t_sec / eff_decay.max(0.2));
            (wet_h * lin.powf(0.45)).clamp(0.0, 0.95)
        };
        env.push((x, y));
    }

    let decay_norm = if sync {
        (f32::from(decay_div) / 5.0).clamp(0.0, 1.0)
    } else {
        ((eff_decay / 0.2).ln() / (20.0_f32 / 0.2).ln()).clamp(0.0, 1.0)
    };
    let mix_norm = (mix_pct / 100.0).clamp(0.0, 1.0);
    let color = if freeze { 0x38bdf8 } else { ds.cyan };
    let header = if freeze {
        "REVERB · FREEZE ∞".to_owned()
    } else if sync {
        format!("REVERB · SYNC {bpm:.0}")
    } else {
        "REVERB · ESPACIO".to_owned()
    };
    let readout = if sync {
        format!(
            "Pre {} ({eff_pre:.0}ms) · {} ({eff_decay:.1}s)",
            elevate::primitives::reverb::predelay_div_label(pre_div),
            elevate::primitives::reverb::decay_div_label(decay_div),
        )
    } else {
        format!("Pre {eff_pre:.0} ms · Decay {eff_decay:.1}s · Mix {mix_pct:.0}%")
    };

    let model = CurveModel {
        grid_x: vec![0.25, 0.5, 0.75],
        grid_y: vec![0.33, 0.66],
        curves: vec![CurvePath {
            points: env,
            color,
            stroke_px: 2.0,
            fill_alpha: if freeze { 44 } else { 30 },
        }],
        anchors: vec![CurveAnchor {
            x: decay_norm,
            y: mix_norm,
            stem: false,
            crosshair: true,
            color: if freeze { 0x38bdf8 } else { ds.accent },
        }],
        header: header.into(),
        readout: readout.into(),
        x_labels: vec![
            "0".into(),
            format!("{:.1}s", span_s * 0.25).into(),
            format!("{:.1}s", span_s * 0.5).into(),
            format!("{:.1}s", span_s * 0.75).into(),
            format!("{:.1}s", span_s).into(),
        ],
        height_px: 112.0,
        ..Default::default()
    };

    let on_gesture: GestureHandler =
        Rc::new(cx.listener(move |this, gesture: &CurveGesture, _, cx| {
            match *gesture {
                CurveGesture::Move { x, y } => {
                    if sync {
                        let next_div = (x.clamp(0.0, 1.0) * 5.0).round().clamp(0.0, 5.0);
                        let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 11, next_div));
                    } else {
                        let next_decay = (0.2 * 100.0_f32.powf(x.clamp(0.0, 1.0))).clamp(0.2, 20.0);
                        let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 2, next_decay));
                    }
                    let next_mix = (y.clamp(0.0, 1.0) * 100.0).clamp(0.0, 100.0);
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 8, next_mix));
                }
                CurveGesture::Wheel { delta, fine } => {
                    let step = if fine { 2.0 } else { 6.0 };
                    let next_size = (size_pct + delta.signum() * step).clamp(10.0, 100.0);
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 3, next_size));
                }
                CurveGesture::Reset => {
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 2, 2.4));
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 10, 2.0));
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 11, 2.0));
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 3, 65.0));
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 8, 32.0));
                }
                CurveGesture::Commit => {}
            }
            cx.notify();
        }));

    interactive_curve_box(
        gpui::ElementId::Name(format!("reverb-vis-{}", fx_id.0).into()),
        ds,
        model,
        on_gesture,
    )
}

/// Medidor bipolar de moldeado dinámico (+dB cian hacia la derecha, -dB ámbar hacia la izquierda).
fn render_bipolar_db_meter(ds: &DesignSystem, title: &'static str, delta_db: f32) -> Div {
    let clamped = if delta_db.is_finite() {
        delta_db.clamp(-18.0, 18.0)
    } else {
        0.0
    };
    let active = clamped.abs() > 0.15;
    let boost = clamped >= 0.0;
    let color = if boost { ds.cyan } else { 0xf59e0b };
    let half_frac = (clamped.abs() / 18.0).clamp(0.0, 1.0);
    let label = if active {
        format!("{clamped:+.1} dB")
    } else {
        "0.0 dB".to_owned()
    };
    div()
        .flex()
        .flex_col()
        .gap_1()
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .text_xs()
                .child(div().text_color(rgb(ds.muted)).child(title))
                .child(
                    div()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(rgb(if active { color } else { ds.muted }))
                        .child(label),
                ),
        )
        .child(
            div()
                .h(px(8.))
                .w_full()
                .rounded(px(3.))
                .bg(rgb(ds.panel))
                .border_1()
                .border_color(rgb(ds.frame_border()))
                .flex()
                .overflow_hidden()
                .child(
                    div()
                        .w(relative(0.5))
                        .h_full()
                        .border_r_1()
                        .border_color(rgb(ds.frame_border()))
                        .flex()
                        .justify_end()
                        .when(!boost && active, |b| {
                            b.child(div().h_full().w(relative(half_frac)).bg(rgb(color)))
                        }),
                )
                .child(
                    div()
                        .w(relative(0.5))
                        .h_full()
                        .flex()
                        .justify_start()
                        .when(boost && active, |b| {
                            b.child(div().h_full().w(relative(half_frac)).bg(rgb(color)))
                        }),
                ),
        )
}

/// Gráfico interactivo de envolvente transiente: arrastra izquierda (Attack) o derecha (Sustain).
fn render_transient_curve(
    ds: &DesignSystem,
    track: TrackId,
    fx_id: FxId,
    attack_pct: f32,
    sustain_pct: f32,
    speed_pct: f32,
    cx: &mut Context<DawApp>,
) -> impl IntoElement {
    let atk = (attack_pct / 100.0).clamp(-1.0, 1.0);
    let sus = (sustain_pct / 100.0).clamp(-1.0, 1.0);
    let spd = (speed_pct / 100.0).clamp(0.0, 1.0);
    // Ancho visual de la ventana de ataque según Speed.
    let atk_width = 0.08 + 0.14 * spd;

    let mut dry_pts = Vec::with_capacity(65);
    let mut wet_pts = Vec::with_capacity(65);
    for i in 0..=64 {
        let t = i as f32 / 64.0;
        let dry = if t < 0.04 {
            t / 0.04 * 0.56
        } else {
            let d = (t - 0.04) / 0.96;
            0.56 * (-d * 3.1).exp()
        };
        let atk_weight = if t < 0.02 {
            0.0
        } else {
            let u = ((t - 0.06) / atk_width).abs();
            (-u * u * 1.4).exp()
        };
        let sus_weight = ((t - (0.12 + atk_width * 0.7)) / 0.18).clamp(0.0, 1.0)
            * (1.0 - ((t - 0.85) / 0.15).clamp(0.0, 1.0) * 0.35);
        let gain = 2.0_f32.powf((atk * atk_weight + sus * sus_weight) * 0.85);
        let shaped = (dry * gain).clamp(0.02, 0.96);
        dry_pts.push((t, dry.clamp(0.02, 0.96)));
        wet_pts.push((t, shaped));
    }

    let atk_anchor_y = (0.50 + atk * 0.42).clamp(0.08, 0.94);
    let sus_anchor_y = (0.36 + sus * 0.36).clamp(0.08, 0.88);
    let readout = format!("Atk {attack_pct:+.0}% · Sus {sustain_pct:+.0}% · Speed {speed_pct:.0}%");

    let model = CurveModel {
        grid_x: vec![0.25, 0.5, 0.75],
        grid_y: vec![0.25, 0.5, 0.75],
        baseline: Some(0.5),
        curves: vec![
            CurvePath {
                points: dry_pts,
                color: ds.muted,
                stroke_px: 1.2,
                fill_alpha: 0,
            },
            CurvePath {
                points: wet_pts,
                color: ds.cyan,
                stroke_px: 2.2,
                fill_alpha: 34,
            },
        ],
        anchors: vec![
            CurveAnchor {
                x: 0.12 + 0.08 * spd,
                y: atk_anchor_y,
                stem: true,
                crosshair: false,
                color: ds.accent,
            },
            CurveAnchor {
                x: 0.62,
                y: sus_anchor_y,
                stem: true,
                crosshair: false,
                color: ds.cyan,
            },
        ],
        header: "Izq: Attack · Der: Sustain · Rueda: Speed · Doble clic: reset".into(),
        readout: readout.into(),
        x_labels: vec![
            "0".into(),
            "Attack".into(),
            "Body".into(),
            "Sustain".into(),
            "Tail".into(),
        ],
        height_px: 118.0,
        ..Default::default()
    };

    let on_gesture: GestureHandler =
        Rc::new(cx.listener(move |this, gesture: &CurveGesture, _, cx| {
            match *gesture {
                CurveGesture::Move { x, y } => {
                    let bipolar = ((y.clamp(0.0, 1.0) - 0.5) * 200.0)
                        .round()
                        .clamp(-100.0, 100.0);
                    if x < 0.44 {
                        let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 0, bipolar));
                    } else {
                        let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 1, bipolar));
                    }
                }
                CurveGesture::Wheel { delta, fine } => {
                    let step = if fine { 2.0 } else { 6.0 };
                    let next_speed = (speed_pct + delta.signum() * step).clamp(0.0, 100.0);
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 2, next_speed));
                }
                CurveGesture::Reset => {
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 0, 0.0));
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 1, 0.0));
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 2, 50.0));
                }
                CurveGesture::Commit => {}
            }
            cx.notify();
        }));

    interactive_curve_box(
        gpui::ElementId::Name(format!("transient-vis-{}", fx_id.0).into()),
        ds,
        model,
        on_gesture,
    )
}

/// Medidor de actividad armónica / saturación en dB para Hay Saturator.
fn render_drive_meter(ds: &DesignSystem, sat_db: f32) -> Div {
    let mag = sat_db.abs().clamp(0.0, 24.0);
    let frac = (mag / 18.0).clamp(0.0, 1.0);
    let hot = 0xf97316_u32;
    let active = mag > 0.1;
    let label = if active {
        format!("{mag:.1} dB Sat")
    } else {
        "Clean".to_owned()
    };
    div()
        .flex()
        .flex_col()
        .gap_1()
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .text_xs()
                .child(div().text_color(rgb(ds.muted)).child("Saturación"))
                .child(
                    div()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(rgb(if active { hot } else { ds.muted }))
                        .child(label),
                ),
        )
        .child(
            div()
                .h(px(8.))
                .w_full()
                .rounded(px(3.))
                .bg(rgb(ds.panel))
                .border_1()
                .border_color(rgb(ds.frame_border()))
                .overflow_hidden()
                .child(div().h_full().w(relative(frac)).bg(rgb(hot))),
        )
}

/// Curva de transferencia en vivo para Hay Saturator (Soft Sine, Tape, Hard Clip, Wavefold, Bitcrush).
#[allow(clippy::too_many_arguments)]
fn render_saturator_curve(
    ds: &DesignSystem,
    track: TrackId,
    fx_id: FxId,
    drive_db: f32,
    bias_pct: f32,
    tone_pct: f32,
    mode: u8,
    oversample: bool,
    cx: &mut Context<DawApp>,
) -> impl IntoElement {
    let mode_name = match mode {
        1 => "Warm Tape",
        2 => "Hard Clip",
        3 => "Wavefold",
        4 => "Bitcrush",
        _ => "Soft Sine",
    };
    let color = match mode {
        1 => 0xf59e0b,
        2 => ds.danger,
        3 => 0xa78bfa,
        4 => ds.cyan,
        _ => 0xf97316,
    };
    let curve_pts: Vec<(f32, f32)> = (0..=80)
        .map(|i| {
            let nx = i as f32 / 80.0;
            let x = nx * 2.0 - 1.0;
            let y = elevate::primitives::saturator::transfer_curve(x, drive_db, bias_pct, mode);
            (nx, (y * 0.5 + 0.5).clamp(0.02, 0.98))
        })
        .collect();
    let drive_norm = (drive_db / 36.0).clamp(0.0, 1.0);
    let tone_norm = ((tone_pct + 100.0) / 200.0).clamp(0.0, 1.0);
    let os_tag = if oversample && mode != 4 {
        "2x OS"
    } else {
        "1x"
    };
    let readout = format!("{mode_name} · +{drive_db:.1} dB · Tone {tone_pct:+.0}% · {os_tag}");

    let model = CurveModel {
        grid_x: vec![0.25, 0.5, 0.75],
        grid_y: vec![0.25, 0.5, 0.75],
        baseline: Some(0.5),
        curves: vec![
            CurvePath {
                points: vec![(0.0, 0.0), (1.0, 1.0)],
                color: ds.muted,
                stroke_px: 1.0,
                fill_alpha: 0,
            },
            CurvePath {
                points: curve_pts,
                color,
                stroke_px: 2.2,
                fill_alpha: 26,
            },
        ],
        anchors: vec![CurveAnchor {
            x: drive_norm,
            y: tone_norm,
            stem: false,
            crosshair: true,
            color,
        }],
        header: "Arrastra X: Drive · Y: Tone · Rueda: Bias · Doble clic: reset".into(),
        readout: readout.into(),
        x_labels: vec![
            "-1".into(),
            "-0.5".into(),
            "0".into(),
            "+0.5".into(),
            "+1".into(),
        ],
        height_px: 120.0,
        ..Default::default()
    };

    let on_gesture: GestureHandler =
        Rc::new(cx.listener(move |this, gesture: &CurveGesture, _, cx| {
            match *gesture {
                CurveGesture::Move { x, y } => {
                    let next_drive = (x.clamp(0.0, 1.0) * 36.0 * 2.0).round() * 0.5;
                    let next_tone = ((y.clamp(0.0, 1.0) - 0.5) * 200.0)
                        .round()
                        .clamp(-100.0, 100.0);
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 0, next_drive));
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 2, next_tone));
                }
                CurveGesture::Wheel { delta, fine } => {
                    let step = if fine { 2.0 } else { 8.0 };
                    let next_bias = (bias_pct + delta.signum() * step).clamp(-100.0, 100.0);
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 1, next_bias));
                }
                CurveGesture::Reset => {
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 0, 6.0));
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 1, 0.0));
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 2, 0.0));
                }
                CurveGesture::Commit => {}
            }
            cx.notify();
        }));

    interactive_curve_box(
        gpui::ElementId::Name(format!("saturator-vis-{}", fx_id.0).into()),
        ds,
        model,
        on_gesture,
    )
}

/// Visualizador interactivo de 3 bandas LR4 para Hay OTT (Low <120Hz · Mid · High >2.5kHz).
#[allow(clippy::too_many_arguments)]
fn render_ott_curve(
    ds: &DesignSystem,
    track: TrackId,
    fx_id: FxId,
    depth_pct: f32,
    time_pct: f32,
    low_db: f32,
    mid_db: f32,
    high_db: f32,
    upward_pct: f32,
    downward_pct: f32,
    cx: &mut Context<DawApp>,
) -> impl IntoElement {
    let hz_to_x = |hz: f32| ((hz / 20.0).ln() / (20_000.0_f32 / 20.0).ln()).clamp(0.0, 1.0);
    let db_to_y = |db: f32| ((db + 12.0) / 24.0).clamp(0.04, 0.96);
    let x_lo = hz_to_x(120.0);
    let x_hi = hz_to_x(2_500.0);
    let depth = (depth_pct / 100.0).clamp(0.0, 1.0);
    let squeeze = depth * ((upward_pct + downward_pct) * 0.005).clamp(0.0, 1.0);

    // Curva suave de balance de las 3 bandas + banda de compresión upward/downward.
    let mut main_pts = Vec::with_capacity(65);
    let mut up_pts = Vec::with_capacity(65);
    for i in 0..=64 {
        let nx = i as f32 / 64.0;
        let w_lo = 1.0 / (1.0 + ((nx - x_lo) / 0.045).exp());
        let w_hi = 1.0 / (1.0 + ((x_hi - nx) / 0.045).exp());
        let w_mid = (1.0 - w_lo - w_hi).clamp(0.0, 1.0);
        let gain_db = (low_db * w_lo + mid_db * w_mid + high_db * w_hi) * depth;
        // Mostrar la presencia característica de OTT en agudos y cuerpo según Upward/Downward.
        let ott_lift = (w_hi * 2.8 + w_mid * 1.4 + w_lo * 1.2) * squeeze;
        main_pts.push((nx, db_to_y(gain_db)));
        up_pts.push((nx, db_to_y(gain_db + ott_lift)));
    }

    let readout = format!(
        "Depth {depth_pct:.0}% · Time {time_pct:.0}% · L {low_db:+.1} / M {mid_db:+.1} / H {high_db:+.1} dB"
    );

    let model = CurveModel {
        grid_x: vec![x_lo, x_hi],
        grid_y: vec![0.25, 0.5, 0.75],
        baseline: Some(0.5),
        curves: vec![
            CurvePath {
                points: up_pts,
                color: ds.cyan,
                stroke_px: 1.5,
                fill_alpha: 20,
            },
            CurvePath {
                points: main_pts,
                color: 0xa78bfa,
                stroke_px: 2.3,
                fill_alpha: 30,
            },
        ],
        anchors: vec![
            CurveAnchor {
                x: x_lo * 0.5,
                y: db_to_y(low_db),
                stem: true,
                crosshair: false,
                color: ds.warning,
            },
            CurveAnchor {
                x: 0.5 * (x_lo + x_hi),
                y: db_to_y(mid_db),
                stem: true,
                crosshair: false,
                color: 0xa78bfa,
            },
            CurveAnchor {
                x: 0.5 * (x_hi + 1.0),
                y: db_to_y(high_db),
                stem: true,
                crosshair: false,
                color: ds.cyan,
            },
        ],
        header: "Arrastra L / M / H dB · Rueda: Depth · Doble clic: reset".into(),
        readout: readout.into(),
        x_labels: vec![
            "20".into(),
            "120 Hz".into(),
            "Mid".into(),
            "2.5 kHz".into(),
            "20k".into(),
        ],
        height_px: 122.0,
        ..Default::default()
    };

    let on_gesture: GestureHandler =
        Rc::new(cx.listener(move |this, gesture: &CurveGesture, _, cx| {
            match *gesture {
                CurveGesture::Move { x, y } => {
                    let db = (((y.clamp(0.0, 1.0) - 0.5) * 24.0) * 2.0).round() * 0.5;
                    let db = db.clamp(-12.0, 12.0);
                    let param = if x < x_lo {
                        4
                    } else if x < x_hi {
                        5
                    } else {
                        6
                    };
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, param, db));
                }
                CurveGesture::Wheel { delta, fine } => {
                    let step = if fine { 2.0 } else { 6.0 };
                    let next_depth = (depth_pct + delta.signum() * step).clamp(0.0, 100.0);
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 0, next_depth));
                }
                CurveGesture::Reset => {
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 0, 50.0));
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 4, 0.0));
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 5, 0.0));
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 6, 0.0));
                }
                CurveGesture::Commit => {}
            }
            cx.notify();
        }));

    interactive_curve_box(
        gpui::ElementId::Name(format!("ott-vis-{}", fx_id.0).into()),
        ds,
        model,
        on_gesture,
    )
}

/// Perfil visual de anchura estéreo vs frecuencia para Hay Utility Pro (Width + Bass Mono LR4).
#[allow(clippy::too_many_arguments)]
fn render_utility_pro_curve(
    ds: &DesignSystem,
    track: TrackId,
    fx_id: FxId,
    gain_db: f32,
    width_pct: f32,
    bass_mono: bool,
    bass_freq_hz: f32,
    cx: &mut Context<DawApp>,
) -> impl IntoElement {
    let hz_to_x = |hz: f32| ((hz / 20.0).ln() / (20_000.0_f32 / 20.0).ln()).clamp(0.0, 1.0);
    let width_norm = (width_pct / 200.0).clamp(0.0, 1.0);
    let cut_x = hz_to_x(bass_freq_hz);

    let pts: Vec<(f32, f32)> = (0..=64)
        .map(|i| {
            let nx = i as f32 / 64.0;
            let hz = 20.0 * (1000.0_f32).powf(nx);
            let side_mag = if bass_mono {
                // Magnitud de un filtro pasa-altos Linkwitz-Riley 4º orden: r^2 / (1 + r^2)
                let r2 = (hz / bass_freq_hz.max(20.0)).powi(2);
                let bw2 = r2 / (1.0 + r2);
                bw2 * bw2
            } else {
                1.0
            };
            let y = (width_norm * side_mag).clamp(0.02, 0.98);
            (nx, y)
        })
        .collect();

    let bm_tag = if bass_mono {
        format!("Bass Mono < {bass_freq_hz:.0} Hz")
    } else {
        "Full Stereo".into()
    };
    let gain_tag = if gain_db <= -59.9 {
        "−∞ dB".into()
    } else {
        format!("{gain_db:+.1} dB")
    };
    let readout = format!("Width {width_pct:.0}% · {bm_tag} · {gain_tag}");
    let color = if bass_mono { ds.cyan } else { ds.accent };

    let model = CurveModel {
        grid_x: vec![cut_x, hz_to_x(1_000.0), hz_to_x(10_000.0)],
        grid_y: vec![0.25, 0.5, 0.75],
        baseline: Some(0.5),
        curves: vec![CurvePath {
            points: pts,
            color,
            stroke_px: 2.2,
            fill_alpha: 32,
        }],
        anchors: vec![CurveAnchor {
            x: cut_x,
            y: width_norm.clamp(0.05, 0.95),
            stem: true,
            crosshair: true,
            color,
        }],
        header: "Arrastra X: Bass Freq · Y: Width · Rueda: Gain · Doble clic: reset".into(),
        readout: readout.into(),
        x_labels: vec![
            "20".into(),
            "120 Hz".into(),
            "1k".into(),
            "5k".into(),
            "20k".into(),
        ],
        height_px: 112.0,
        ..Default::default()
    };

    let on_gesture: GestureHandler =
        Rc::new(cx.listener(move |this, gesture: &CurveGesture, _, cx| {
            match *gesture {
                CurveGesture::Move { x, y } => {
                    let next_width = (y.clamp(0.0, 1.0) * 200.0).round().clamp(0.0, 200.0);
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 1, next_width));
                    // X ajusta Bass Freq dentro del rango 50..300 Hz.
                    let hz = (20.0 * 1000.0_f32.powf(x.clamp(0.0, 1.0)))
                        .round()
                        .clamp(50.0, 300.0);
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 3, hz));
                }
                CurveGesture::Wheel { delta, fine } => {
                    let step = if fine { 0.5 } else { 1.5 };
                    let next_gain = (gain_db + delta.signum() * step).clamp(-60.0, 24.0);
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 0, next_gain));
                }
                CurveGesture::Reset => {
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 0, 0.0));
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 1, 100.0));
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 3, 120.0));
                }
                CurveGesture::Commit => {}
            }
            cx.notify();
        }));

    interactive_curve_box(
        gpui::ElementId::Name(format!("utility-pro-vis-{}", fx_id.0).into()),
        ds,
        model,
        on_gesture,
    )
}

/// Curva interactiva de envolvente rítmica para Hay Shaper (Depth, Curva, Fase y Split solo graves).
#[allow(clippy::too_many_arguments)]
fn render_shaper_curve(
    ds: &DesignSystem,
    track: TrackId,
    fx_id: FxId,
    shape: u8,
    rate: u8,
    depth_pct: f32,
    curve_pct: f32,
    phase_pct: f32,
    split_hz: f32,
    cx: &mut Context<DawApp>,
) -> impl IntoElement {
    use elevate::primitives::shaper::{evaluate_shape, rate_label};

    let depth = (depth_pct / 100.0).clamp(0.0, 1.0);
    let phase_off = phase_pct / 100.0;
    let pts: Vec<(f32, f32)> = (0..=80)
        .map(|i| {
            let nx = i as f32 / 80.0;
            let env = evaluate_shape(nx + phase_off, shape, curve_pct);
            let gain = (1.0 - depth * (1.0 - env)).clamp(0.0, 1.0);
            (nx, 0.06 + gain * 0.88)
        })
        .collect();

    let anchor_x = ((curve_pct + 100.0) / 200.0).clamp(0.06, 0.94);
    let anchor_y = (0.06 + (1.0 - depth) * 0.88).clamp(0.06, 0.94);
    let color = if split_hz > 22.0 { ds.cyan } else { ds.warning };
    let band_tag = if split_hz > 22.0 {
        format!("Sub < {split_hz:.0} Hz")
    } else {
        "Full Band".into()
    };
    let readout = format!(
        "{} · Depth {depth_pct:.0}% · Curva {curve_pct:+.0}% · {band_tag}",
        rate_label(rate)
    );

    let model = CurveModel {
        grid_x: vec![0.25, 0.5, 0.75],
        grid_y: vec![0.25, 0.5, 0.75],
        baseline: Some(0.94),
        curves: vec![CurvePath {
            points: pts,
            color,
            stroke_px: 2.3,
            fill_alpha: 38,
        }],
        anchors: vec![CurveAnchor {
            x: anchor_x,
            y: anchor_y,
            stem: true,
            crosshair: true,
            color,
        }],
        header: "Arrastra X: Curva · Y: Depth · Rueda: Fase · Doble clic: reset".into(),
        readout: readout.into(),
        x_labels: vec![
            "0%".into(),
            "25%".into(),
            "50%".into(),
            "75%".into(),
            "100%".into(),
        ],
        height_px: 112.0,
        ..Default::default()
    };

    let on_gesture: GestureHandler =
        Rc::new(cx.listener(move |this, gesture: &CurveGesture, _, cx| {
            match *gesture {
                CurveGesture::Move { x, y } => {
                    let next_curve = ((x.clamp(0.0, 1.0) * 200.0) - 100.0)
                        .round()
                        .clamp(-100.0, 100.0);
                    let next_depth = ((1.0 - y.clamp(0.0, 1.0)) * 100.0)
                        .round()
                        .clamp(0.0, 100.0);
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 2, next_depth));
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 3, next_curve));
                }
                CurveGesture::Wheel { delta, fine } => {
                    let step = if fine { 1.0 } else { 4.0 };
                    let next_phase = (phase_pct + delta.signum() * step)
                        .round()
                        .clamp(-50.0, 50.0);
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 5, next_phase));
                }
                CurveGesture::Reset => {
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 2, 80.0));
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 3, 0.0));
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 5, 0.0));
                }
                CurveGesture::Commit => {}
            }
            cx.notify();
        }));

    interactive_curve_box(
        gpui::ElementId::Name(format!("shaper-vis-{}", fx_id.0).into()),
        ds,
        model,
        on_gesture,
    )
}

/// Curva de retardo de grupo all-pass interactiva para Hay Disperser.
#[allow(clippy::too_many_arguments)]
fn render_disperser_curve(
    ds: &DesignSystem,
    track: TrackId,
    fx_id: FxId,
    freq_hz: f32,
    amount: f32,
    pinch_pct: f32,
    spread_pct: f32,
    cx: &mut Context<DawApp>,
) -> impl IntoElement {
    use elevate::primitives::disperser::group_delay_profile;

    let hz_to_x = |hz: f32| ((hz / 20.0).ln() / (20_000.0_f32 / 20.0).ln()).clamp(0.0, 1.0);
    let anchor_x = hz_to_x(freq_hz);
    let anchor_y = (0.08 + (pinch_pct / 100.0).clamp(0.0, 1.0) * 0.84).clamp(0.08, 0.92);
    let spread = (spread_pct / 100.0).clamp(0.0, 1.0);

    let pts_l: Vec<(f32, f32)> = (0..=72)
        .map(|i| {
            let nx = i as f32 / 72.0;
            let hz = 20.0 * 1000.0_f32.powf(nx);
            let fc = (freq_hz * (1.0 - spread * 0.14)).max(20.0);
            let y = 0.06 + group_delay_profile(hz, fc, amount, pinch_pct) * 0.88;
            (nx, y)
        })
        .collect();
    let mut curves = vec![CurvePath {
        points: pts_l,
        color: ds.cyan,
        stroke_px: 2.2,
        fill_alpha: 34,
    }];
    if spread > 0.02 {
        let pts_r: Vec<(f32, f32)> = (0..=72)
            .map(|i| {
                let nx = i as f32 / 72.0;
                let hz = 20.0 * 1000.0_f32.powf(nx);
                let fc = (freq_hz * (1.0 + spread * 0.14)).min(18_000.0);
                let y = 0.06 + group_delay_profile(hz, fc, amount, pinch_pct) * 0.88;
                (nx, y)
            })
            .collect();
        curves.push(CurvePath {
            points: pts_r,
            color: ds.accent,
            stroke_px: 1.6,
            fill_alpha: 0,
        });
    }

    let readout = format!(
        "{freq_hz:.0} Hz · {:.0} etapas · Pinch {pinch_pct:.0}%",
        amount.round()
    );
    let model = CurveModel {
        grid_x: vec![hz_to_x(100.0), hz_to_x(1_000.0), hz_to_x(10_000.0)],
        grid_y: vec![0.25, 0.5, 0.75],
        curves,
        anchors: vec![CurveAnchor {
            x: anchor_x,
            y: anchor_y,
            stem: true,
            crosshair: true,
            color: ds.cyan,
        }],
        header: "Arrastra X: Frecuencia · Y: Pinch · Rueda: Etapas · Doble clic: reset".into(),
        readout: readout.into(),
        x_labels: vec![
            "20".into(),
            "100".into(),
            "1k".into(),
            "5k".into(),
            "20k".into(),
        ],
        height_px: 112.0,
        ..Default::default()
    };

    let on_gesture: GestureHandler =
        Rc::new(cx.listener(move |this, gesture: &CurveGesture, _, cx| {
            match *gesture {
                CurveGesture::Move { x, y } => {
                    let hz = (20.0 * 1000.0_f32.powf(x.clamp(0.0, 1.0)))
                        .round()
                        .clamp(20.0, 12_000.0);
                    let next_pinch = (y.clamp(0.0, 1.0) * 100.0).round().clamp(0.0, 100.0);
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 0, hz));
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 2, next_pinch));
                }
                CurveGesture::Wheel { delta, fine } => {
                    let step = if fine { 1.0 } else { 2.0 };
                    let next_amt = (amount + delta.signum() * step).round().clamp(1.0, 32.0);
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 1, next_amt));
                }
                CurveGesture::Reset => {
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 0, 220.0));
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 1, 16.0));
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 2, 50.0));
                }
                CurveGesture::Commit => {}
            }
            cx.notify();
        }));

    interactive_curve_box(
        gpui::ElementId::Name(format!("disperser-vis-{}", fx_id.0).into()),
        ds,
        model,
        on_gesture,
    )
}

/// Visualizador estéreo L/R de barrido para Hay Mod (Chorus / Flanger / Phaser).
#[allow(clippy::too_many_arguments)]
fn render_modulation_curve(
    ds: &DesignSystem,
    track: TrackId,
    fx_id: FxId,
    mode: u8,
    sync: bool,
    rate_hz: f32,
    rate_div: u8,
    depth_pct: f32,
    feedback_pct: f32,
    stereo_deg: f32,
    cx: &mut Context<DawApp>,
) -> impl IntoElement {
    use elevate::primitives::modulation::{MODE_FLANGER, MODE_PHASER, division_label};

    let depth = (depth_pct / 100.0).clamp(0.0, 1.0);
    let cycles = if sync {
        (1.0 + f32::from(rate_div) * 0.45).clamp(1.0, 4.5)
    } else {
        (0.8 + rate_hz.ln().max(0.0) * 1.1).clamp(0.8, 4.5)
    };
    let phase_r = stereo_deg.to_radians();
    let pts_l: Vec<(f32, f32)> = (0..=80)
        .map(|i| {
            let nx = i as f32 / 80.0;
            let s = (nx * cycles * std::f32::consts::TAU).sin();
            (nx, (0.5 + s * 0.40 * depth).clamp(0.06, 0.94))
        })
        .collect();
    let pts_r: Vec<(f32, f32)> = (0..=80)
        .map(|i| {
            let nx = i as f32 / 80.0;
            let s = (nx * cycles * std::f32::consts::TAU + phase_r).sin();
            (nx, (0.5 + s * 0.40 * depth).clamp(0.06, 0.94))
        })
        .collect();

    let (mode_name, primary) = match mode {
        MODE_FLANGER => ("Flanger", ds.warning),
        MODE_PHASER => ("Phaser", ds.accent),
        _ => ("Chorus", ds.cyan),
    };
    let rate_tag = if sync {
        format!("Sync {}", division_label(rate_div))
    } else {
        format!("{rate_hz:.2} Hz")
    };
    let readout =
        format!("{mode_name} · {rate_tag} · Depth {depth_pct:.0}% · FB {feedback_pct:+.0}%");
    let rate_x = if sync {
        (f32::from(rate_div) / 7.0).clamp(0.05, 0.95)
    } else {
        ((rate_hz / 0.05).ln() / (12.0_f32 / 0.05).ln()).clamp(0.05, 0.95)
    };

    let model = CurveModel {
        grid_x: vec![0.25, 0.5, 0.75],
        grid_y: vec![0.25, 0.5, 0.75],
        baseline: Some(0.5),
        curves: vec![
            CurvePath {
                points: pts_l,
                color: primary,
                stroke_px: 2.2,
                fill_alpha: 28,
            },
            CurvePath {
                points: pts_r,
                color: ds.success,
                stroke_px: 1.5,
                fill_alpha: 0,
            },
        ],
        anchors: vec![CurveAnchor {
            x: rate_x,
            y: (0.08 + depth * 0.84).clamp(0.08, 0.92),
            stem: true,
            crosshair: true,
            color: primary,
        }],
        header: "Arrastra X: Rate · Y: Depth · Rueda: Feedback · Doble clic: reset".into(),
        readout: readout.into(),
        x_labels: vec![
            "L / R".into(),
            "Fase".into(),
            format!("{stereo_deg:.0}°").into(),
        ],
        height_px: 112.0,
        ..Default::default()
    };

    let on_gesture: GestureHandler =
        Rc::new(cx.listener(move |this, gesture: &CurveGesture, _, cx| {
            match *gesture {
                CurveGesture::Move { x, y } => {
                    let next_depth = (y.clamp(0.0, 1.0) * 100.0).round().clamp(0.0, 100.0);
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 4, next_depth));
                    if sync {
                        let div = (x.clamp(0.0, 1.0) * 7.0).round().clamp(0.0, 7.0);
                        let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 3, div));
                    } else {
                        let hz =
                            (0.05 * (12.0_f32 / 0.05).powf(x.clamp(0.0, 1.0))).clamp(0.05, 12.0);
                        let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 2, hz));
                    }
                }
                CurveGesture::Wheel { delta, fine } => {
                    let step = if fine { 2.0 } else { 6.0 };
                    let next_fb = (feedback_pct + delta.signum() * step)
                        .round()
                        .clamp(-90.0, 90.0);
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 5, next_fb));
                }
                CurveGesture::Reset => {
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 2, 0.8));
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 4, 55.0));
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 5, 25.0));
                }
                CurveGesture::Commit => {}
            }
            cx.notify();
        }));

    interactive_curve_box(
        gpui::ElementId::Name(format!("modulation-vis-{}", fx_id.0).into()),
        ds,
        model,
        on_gesture,
    )
}

/// Curva espectral de banda de modulación interactiva para Hay Erosion.
#[allow(clippy::too_many_arguments)]
fn render_erosion_curve(
    ds: &DesignSystem,
    track: TrackId,
    fx_id: FxId,
    mode: u8,
    freq_hz: f32,
    width_q: f32,
    amount_pct: f32,
    cx: &mut Context<DawApp>,
) -> impl IntoElement {
    use elevate::primitives::erosion::{MODE_SINE, MODE_WIDE_NOISE};

    let hz_to_x = |hz: f32| ((hz / 200.0).ln() / (18_000.0_f32 / 200.0).ln()).clamp(0.0, 1.0);
    let anchor_x = hz_to_x(freq_hz);
    let amt = (amount_pct / 100.0).clamp(0.0, 1.0);
    let q_eff = if mode == MODE_SINE {
        14.0
    } else {
        width_q.clamp(0.2, 8.0)
    };

    let pts: Vec<(f32, f32)> = (0..=72)
        .map(|i| {
            let nx = i as f32 / 72.0;
            let hz = 200.0 * (18_000.0_f32 / 200.0).powf(nx);
            let ratio = hz / freq_hz.max(200.0);
            let diff = ratio - 1.0 / ratio;
            let mag = 1.0 / (1.0 + (q_eff * diff).powi(2)).sqrt();
            (nx, (0.06 + mag * amt * 0.88).clamp(0.06, 0.94))
        })
        .collect();

    let (mode_name, color) = match mode {
        MODE_SINE => ("Sine FM", ds.accent),
        MODE_WIDE_NOISE => ("Wide Noise", ds.cyan),
        _ => ("Noise", ds.warning),
    };
    let readout = format!("{mode_name} · {freq_hz:.0} Hz · Q {width_q:.1} · Amt {amount_pct:.0}%");

    let model = CurveModel {
        grid_x: vec![hz_to_x(500.0), hz_to_x(2_000.0), hz_to_x(8_000.0)],
        grid_y: vec![0.25, 0.5, 0.75],
        curves: vec![CurvePath {
            points: pts,
            color,
            stroke_px: 2.2,
            fill_alpha: 36,
        }],
        anchors: vec![CurveAnchor {
            x: anchor_x,
            y: (0.06 + amt * 0.88).clamp(0.06, 0.94),
            stem: true,
            crosshair: true,
            color,
        }],
        header: "Arrastra X: Frecuencia · Y: Amount · Rueda: Ancho Q · Doble clic: reset".into(),
        readout: readout.into(),
        x_labels: vec![
            "200".into(),
            "1k".into(),
            "4k".into(),
            "10k".into(),
            "18k".into(),
        ],
        height_px: 112.0,
        ..Default::default()
    };

    let on_gesture: GestureHandler =
        Rc::new(cx.listener(move |this, gesture: &CurveGesture, _, cx| {
            match *gesture {
                CurveGesture::Move { x, y } => {
                    let hz = (200.0 * (18_000.0_f32 / 200.0).powf(x.clamp(0.0, 1.0)))
                        .round()
                        .clamp(200.0, 18_000.0);
                    let next_amt = (y.clamp(0.0, 1.0) * 100.0).round().clamp(0.0, 100.0);
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 1, hz));
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 3, next_amt));
                }
                CurveGesture::Wheel { delta, fine } => {
                    let step = if fine { 0.1 } else { 0.35 };
                    let next_q = (width_q + delta.signum() * step).clamp(0.2, 8.0);
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 2, next_q));
                }
                CurveGesture::Reset => {
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 1, 3500.0));
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 2, 1.5));
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 3, 35.0));
                }
                CurveGesture::Commit => {}
            }
            cx.notify();
        }));

    interactive_curve_box(
        gpui::ElementId::Name(format!("erosion-vis-{}", fx_id.0).into()),
        ds,
        model,
        on_gesture,
    )
}

/// Curva analítica exacta de 3 bandas LR4 + SVF para Hay Multiband Filter.
#[allow(clippy::too_many_arguments)]
fn render_multiband_filter_curve(
    ds: &DesignSystem,
    track: TrackId,
    fx_id: FxId,
    sample_rate: f64,
    low_xover: f32,
    high_xover: f32,
    solo: usize,
    modes: [usize; 3],
    cutoffs: [f32; 3],
    qs: [f32; 3],
    gains: [f32; 3],
    mix: f32,
    cx: &mut Context<DawApp>,
) -> impl IntoElement {
    use elevate::primitives::multiband_filter::{MultibandFilter, SOLO_ALL};

    let hz_to_x =
        |hz: f32| ((hz.clamp(20.0, 20_000.0) / 20.0).ln() / 1000.0_f32.ln()).clamp(0.0, 1.0);
    let db_to_y = |db: f32| ((db.clamp(-36.0, 18.0) + 36.0) / 54.0).clamp(0.02, 0.98);
    let map_pts = |pts: Vec<(f32, f32)>| -> Vec<(f32, f32)> {
        pts.into_iter().map(|(x, db)| (x, db_to_y(db))).collect()
    };

    let resp = MultibandFilter::response_curves(
        sample_rate,
        low_xover,
        high_xover,
        solo,
        modes,
        cutoffs,
        qs,
        gains,
        mix,
    );

    let band_colors = [ds.orange, ds.cyan, ds.pink];
    let anchors: Vec<CurveAnchor> = (0..3)
        .map(|b| CurveAnchor {
            x: hz_to_x(cutoffs[b]),
            y: db_to_y(gains[b]),
            stem: solo == SOLO_ALL || solo == b + 1,
            crosshair: solo == b + 1,
            color: band_colors[b],
        })
        .collect();

    let fmt_hz = |hz: f32| {
        if hz >= 1000.0 {
            format!("{:.1}k", hz / 1000.0)
        } else {
            format!("{hz:.0}")
        }
    };
    let solo_tag = match solo {
        1 => "SOLO LOW",
        2 => "SOLO MID",
        3 => "SOLO HIGH",
        _ => "3 Bandas LR4",
    };
    let readout = format!(
        "{solo_tag} · Xover {} / {} Hz · Mix {mix:.0}%",
        fmt_hz(low_xover),
        fmt_hz(high_xover)
    );

    let model = CurveModel {
        grid_x: vec![hz_to_x(low_xover), hz_to_x(high_xover)],
        grid_y: vec![db_to_y(-24.0), db_to_y(-12.0), db_to_y(0.0), db_to_y(12.0)],
        baseline: Some(db_to_y(0.0)),
        curves: vec![
            CurvePath {
                points: map_pts(resp.low),
                color: ds.orange,
                stroke_px: 1.5,
                fill_alpha: if solo == 1 { 36 } else { 14 },
            },
            CurvePath {
                points: map_pts(resp.mid),
                color: ds.cyan,
                stroke_px: 1.5,
                fill_alpha: if solo == 2 { 36 } else { 14 },
            },
            CurvePath {
                points: map_pts(resp.high),
                color: ds.pink,
                stroke_px: 1.5,
                fill_alpha: if solo == 3 { 36 } else { 14 },
            },
            CurvePath {
                points: map_pts(resp.total),
                color: ds.text,
                stroke_px: 2.3,
                fill_alpha: 18,
            },
        ],
        anchors,
        header: "Arrastra nodo: Cutoff (X) + Gain (Y) · Rueda: Res Q · Doble clic: reset".into(),
        readout: readout.into(),
        x_labels: vec![
            "20".into(),
            "100".into(),
            "500".into(),
            "2k".into(),
            "10k".into(),
            "20k".into(),
        ],
        height_px: 128.0,
        ..Default::default()
    };

    let anchor_xs = [
        hz_to_x(cutoffs[0]),
        hz_to_x(cutoffs[1]),
        hz_to_x(cutoffs[2]),
    ];
    let on_gesture: GestureHandler =
        Rc::new(cx.listener(move |this, gesture: &CurveGesture, _, cx| {
            let pick_band = |x: f32| -> usize {
                if (1..=3).contains(&solo) {
                    return solo - 1;
                }
                let mut best = 0usize;
                let mut best_d = (x - anchor_xs[0]).abs();
                for (b, &ax) in anchor_xs.iter().enumerate().skip(1) {
                    let d = (x - ax).abs();
                    if d < best_d {
                        best_d = d;
                        best = b;
                    }
                }
                best
            };
            match *gesture {
                CurveGesture::Move { x, y } => {
                    let b = pick_band(x);
                    let cutoff_id = (4 + b * 4) as u32;
                    let gain_id = (6 + b * 4) as u32;
                    let hz = (20.0 * 1000.0_f32.powf(x.clamp(0.0, 1.0)))
                        .round()
                        .clamp(20.0, 20_000.0);
                    let db = ((y.clamp(0.0, 1.0) * 54.0) - 36.0).clamp(-36.0, 12.0);
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, cutoff_id, hz));
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, gain_id, db));
                }
                CurveGesture::Wheel { delta, fine } => {
                    let b = if (1..=3).contains(&solo) { solo - 1 } else { 1 };
                    let q_id = (5 + b * 4) as u32;
                    let step = if fine { 0.08 } else { 0.35 };
                    let next_q = (qs[b] + delta.signum() * step).clamp(0.5, 12.0);
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, q_id, next_q));
                }
                CurveGesture::Reset => {
                    for &(p, v) in &[
                        (0u32, 200.0f32),
                        (1, 2400.0),
                        (2, 0.0),
                        (3, 0.0),
                        (4, 180.0),
                        (5, 0.71),
                        (6, 0.0),
                        (7, 0.0),
                        (8, 1200.0),
                        (9, 0.71),
                        (10, 0.0),
                        (11, 0.0),
                        (12, 6500.0),
                        (13, 0.71),
                        (14, 0.0),
                        (15, 100.0),
                    ] {
                        let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, p, v));
                    }
                }
                CurveGesture::Commit => {}
            }
            cx.notify();
        }));

    interactive_curve_box(
        gpui::ElementId::Name(format!("multiband-filter-vis-{}", fx_id.0).into()),
        ds,
        model,
        on_gesture,
    )
}
