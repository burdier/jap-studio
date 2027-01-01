//! The component selected in Cables owns the controls shown beside the wood panel.
use super::synth_control::VoiceControl;
use crate::ui::{DawApp, components::button::choice_button};
use elevate::devices::{
    lab440::{
        self as l,
        graph::{Input, Node},
    },
    synth::param,
};
use gpui::{Context, FontWeight, IntoElement, MouseButton, div, prelude::*, px, rgb};

impl DawApp {
    pub(super) fn render_lab_inspector(
        &self,
        node: Node,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        use Node::*;
        let ds = &self.ds;
        let p = l::LabPatch::from_params(&self.synth.params);
        let (title, help, controls): (&str, &str, &[(u16, &str)]) = match node {
            Vco1 => (
                "RC oscillator 1",
                "Glide connects overlapping single notes across all oscillators. Chords start in tune.",
                &[
                    (l::FIRST_LEVEL, "Level"),
                    (l::TUNE, "Tune all"),
                    (param::GLIDE, "Glide"),
                    (l::SHAPE, "Pulse"),
                    (l::MIX, "Mix"),
                    (l::FM_DEPTH, "Pitch CV"),
                    (l::PITCH_DROP, "Drop"),
                    (l::SAW, "Saw all"),
                    if p.independent() {
                        (l::variation::PITCH_DRIFT, "Pitch drift")
                    } else {
                        (l::VINTAGE, "Vintage")
                    },
                ],
            ),
            Vco2 => (
                "RC oscillator 2",
                "Zero mutes. Negative levels invert polarity.",
                &[
                    (l::SECOND_LEVEL, "Level ±"),
                    (l::SECOND_INTERVAL, "Interval"),
                    (l::SECOND_SHAPE, "Pulse"),
                    (l::SECOND_MIX, "Mix"),
                    (l::FM_DEPTH, "Pitch CV"),
                ],
            ),
            Vco3 => (
                "RC oscillator 3",
                "Shift for fine detuning. Tune up or down two octaves.",
                &[
                    (l::THIRD_LEVEL, "Level ±"),
                    (l::THIRD_INTERVAL, "Interval"),
                    (l::THIRD_SHAPE, "Pulse"),
                    (l::THIRD_MIX, "Mix"),
                    (l::FM_DEPTH, "Pitch CV"),
                ],
            ),
            Vco4 => (
                "RC oscillator 4",
                "Shift for fine detuning. Tune up or down two octaves.",
                &[
                    (l::FOURTH_LEVEL, "Level ±"),
                    (l::FOURTH_INTERVAL, "Interval"),
                    (l::FOURTH_SHAPE, "Pulse"),
                    (l::FOURTH_MIX, "Mix"),
                    (l::FM_DEPTH, "Pitch CV"),
                ],
            ),
            Noise => (
                "Thermal noise",
                "Resistor noise with finite bandwidth. Temperature is shared with VCF A and drive.",
                &[(l::NOISE_LEVEL, "Level"), (l::TEMPERATURE, "Temp")],
            ),
            Lfo => (
                "RC modulator",
                "Shape moves from a rounded ramp to a square pulse. Rate accepts bipolar CV.",
                &[(l::LFO_RATE, "Rate"), (l::LFO_SHAPE, "Shape")],
            ),
            Env => (
                "Amplitude envelope",
                "Patch this into Gain for a shaped attack and release.",
                &[
                    (l::ATTACK, "Attack"),
                    (l::DECAY, "Decay"),
                    (l::SUSTAIN, "Sustain"),
                    (l::RELEASE, "Release"),
                ],
            ),
            ModEnv => (
                "Modulation envelope",
                "Independent charge and discharge for each note.",
                &[
                    (l::MOD_ATTACK, "Attack"),
                    (l::MOD_DECAY, "Decay"),
                    (l::MOD_SUSTAIN, "Sustain"),
                    (l::MOD_RELEASE, "Release"),
                ],
            ),
            Pulse => (
                "One-shot pulse",
                "Each note starts one pulse. Duration shares the Mod ENV attack control.",
                &[(l::MOD_ATTACK, "Duration")],
            ),
            FilterEnv => (
                "Filter envelope",
                "Sweep controls the cutoff. Snap and Res hit need a physical filter.",
                &[
                    (l::SWEEP, "Sweep"),
                    (l::FTAU, "Decay"),
                    (l::SNAP, "Snap"),
                    (l::SNAP_TAU, "Snap time"),
                    (l::RES_HIT, "Res hit"),
                    (l::RES_TIME, "Res time"),
                ],
            ),
            Pressure | Slide => (
                "MPE · Lower zone",
                "Channel 1 is global. Channels 2–16 carry note bend, pressure and CC74. Depth controls the built-in response.",
                &[
                    (l::BEND_RANGE, "Bend"),
                    (l::PRESSURE_DEPTH, "Pressure"),
                    (l::SLIDE_DEPTH, "Slide"),
                ],
            ),
            Velocity => (
                "Velocity",
                "Strike harder to increase this control signal. Touch controls volume sensitivity.",
                &[(param::TOUCH, "Touch")],
            ),
            Wheel => (
                "Mod wheel",
                "CC1 opens the filter. Patch extra destinations here.",
                &[(l::FM_DEPTH, "Pitch CV")],
            ),
            Mix => (
                "Oscillator mixer",
                "Push saturates the mixer before the filter. Negative levels invert polarity.",
                &[
                    (l::FIRST_LEVEL, "VCO 1"),
                    (l::SECOND_LEVEL, "VCO 2 ±"),
                    (l::THIRD_LEVEL, "VCO 3 ±"),
                    (l::FOURTH_LEVEL, "VCO 4 ±"),
                    (l::PUSH, "Push"),
                ],
            ),
            Filter => (
                "VCF A · Filter",
                if p.ladder || p.bandpass {
                    "Strike opens the filter with playing velocity. Patch Filter ENV into Cutoff to use Sweep."
                } else {
                    "Classic uses one input per filter. Choose In for LP24, LP12 for a gentler slope or HP12 to cut lows."
                },
                &[
                    (l::CUTOFF, "Cutoff"),
                    (l::RESONANCE, "Res"),
                    (l::DRIVE, "Drive"),
                    (l::TRACK, "Track"),
                    (l::SWEEP, "Sweep"),
                    (l::FTAU, "Decay"),
                    (l::STRIKE, "Strike"),
                    (l::FILTER_CAP, "Cap"),
                    (l::TEMPERATURE, "Temp"),
                ],
            ),
            FilterB => (
                "VCF B · Filter",
                if !p.graph.filter_connected(true) {
                    "Choose Series or Parallel, or patch audio into In, LP12 or HP12. The slope jacks work in Classic."
                } else if p.graph.amount(Node::FilterEnv, Input::CutoffB) == 0. {
                    "Patch Filter ENV into Cutoff to use Sweep. Use a separate LFO cable for movement."
                } else {
                    "Sweep and Decay shape B independently. Click a cable to change its level."
                },
                &[
                    (l::B_CUTOFF, "Cutoff"),
                    (l::B_RESONANCE, "Res"),
                    (l::B_DRIVE, "Drive"),
                    (l::B_TRACK, "Track"),
                    (l::B_SWEEP, "Sweep"),
                    (l::B_FTAU, "Decay"),
                    (l::B_FILTER_CAP, "Cap"),
                    (l::B_TEMPERATURE, "Temp"),
                ],
            ),
            Drive => (
                "Differential pair",
                "Patch audio through this stage. Drive CV changes the saturation.",
                &[(l::SATURATION, "Drive"), (l::TEMPERATURE, "Temp")],
            ),
            Ring => (
                "Ring modulator",
                "Feed audio to A and B for sum and difference tones. Select a cable to adjust its level.",
                &[(l::TEMPERATURE, "Temp")],
            ),
            Vca => (
                "Amplifier",
                "Body shapes 360 Hz and Presence 2.7 kHz. Low sends fade from full at C3 to zero at C4. Keep In connected for full range.",
                &[
                    (l::RELEASE, "Release"),
                    (l::PRESSURE_DEPTH, "Pressure"),
                    (param::GAIN, "Output"),
                ],
            ),
            Out => (
                "Output · Unison",
                "Each copy has its own RC circuit. Use Pressure or Slide to set MPE response.",
                &[
                    (l::DETUNE, "Detune"),
                    (l::SPREAD, "Width"),
                    (param::GAIN, "Level"),
                    (l::BEND_RANGE, "Bend"),
                    (l::ENSEMBLE, "Ensemble"),
                    (l::SPEED, "Speed"),
                ],
            ),
        };
        let mut pane = div()
            .flex()
            .flex_col()
            .p(px(9.))
            .gap(px(7.))
            .w_full()
            .text_size(px(11.))
            .text_color(rgb(ds.text))
            .child(
                div()
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(ds.cyan))
                    .child(title),
            );
        if matches!(node, Out | Slide | Pressure) {
            pane = pane.child(
                div()
                    .flex()
                    .gap(px(4.))
                    .items_center()
                    .child(
                        choice_button(ds, "MPE", p.mpe, ds.orange)
                            .id("lab-enable-mpe")
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, _, cx| {
                                    this.set_synth_voice_param(l::MPE, if p.mpe { 0. } else { 1. });
                                    cx.stop_propagation();
                                    cx.notify();
                                }),
                            ),
                    )
                    .children((1..=4).map(|n| {
                        choice_button(ds, format!("{n}×"), p.unison == n, ds.cyan)
                            .id(("lab-unison", n))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, _, cx| {
                                    this.set_synth_voice_param(l::UNISON, (n - 1) as f32 / 3.);
                                    cx.stop_propagation();
                                    cx.notify();
                                }),
                            )
                    })),
            );
        }
        if node == Lfo {
            pane = pane
                .child(
                    choice_button(ds, "Open LFO circuit →", true, ds.cyan)
                        .id("lab-open-lfo")
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                this.synth_ui.lab_tab = crate::ui::synth::LabTab::Lfo;
                                cx.stop_propagation();
                                cx.notify();
                            }),
                        ),
                )
                .child(self.lab_lfo_scope(&p, true));
        }
        let filter = matches!(node, Filter | FilterB);
        let (model, quality, bandpass, ladder, hq) = if node == FilterB {
            let b = p.filter_b;
            (l::B_FILTER_MODEL, l::B_HQ, b.bandpass, b.ladder, b.hq)
        } else {
            (l::FILTER_MODEL, l::HQ, p.bandpass, p.ladder, p.hq)
        };
        if filter {
            let current = if bandpass {
                1
            } else if ladder {
                2
            } else {
                0
            };
            pane = pane.child(
                div()
                    .flex()
                    .gap(px(3.))
                    .children(["Classic", "OTA", "Ladder"].into_iter().enumerate().map(
                        |(i, title)| {
                            choice_button(ds, title, current == i, ds.cyan)
                                .id(("lab-model", i))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _, _, cx| {
                                        this.set_synth_voice_param(model, i as f32 / 2.);
                                        cx.stop_propagation();
                                        cx.notify();
                                    }),
                                )
                        },
                    ))
                    .child(
                        choice_button(ds, "2×", hq, ds.orange)
                            .id("lab-filter-hq")
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, _, cx| {
                                    this.set_synth_voice_param(quality, f32::from(!hq));
                                    cx.stop_propagation();
                                    cx.notify();
                                }),
                            ),
                    ),
            );
        }
        pane.child(
            div().flex().flex_wrap().gap(px(4.)).children(
                controls
                    .iter()
                    .filter(|&&(id, _)| {
                        !filter
                            || bandpass
                            || ladder
                            || !matches!(
                                id,
                                l::FILTER_CAP | l::TEMPERATURE | l::B_FILTER_CAP | l::B_TEMPERATURE
                            )
                    })
                    .map(|&(id, name)| {
                        let reset = match id {
                            param::GAIN => 0.70,
                            param::TOUCH => 0.85,
                            param::GLIDE => 0.,
                            _ => l::default_value(id),
                        };
                        let mut c = VoiceControl::dial(
                            id,
                            name,
                            reset,
                            if matches!(
                                id,
                                l::CUTOFF | l::B_CUTOFF | l::SATURATION | l::DETUNE | l::LFO_RATE
                            ) {
                                ds.orange
                            } else {
                                ds.cyan
                            },
                        );
                        c.width = if filter { 64. } else { 92. };
                        self.render_voice_control(c, cx)
                    }),
            ),
        )
        .child(
            div()
                .text_size(px(10.))
                .line_height(px(14.))
                .text_color(rgb(ds.muted))
                .child(help),
        )
    }
}
