//! Controls declared by the selected component (Hay Filter / EQ and Lua scripts),
//! laid out via the canonical UI-Kit `device_layout` system (Ableton-compact stacked modules
//! for single-screen FX, and compact dual-zone modules for high-parameter dynamics).
pub(super) mod compressor;
mod curves_dynamics;
mod curves_space;
mod curves_texture;
mod drive;
mod grain;
pub(super) mod knobs;
mod lab;
mod multiband;
mod panel;
pub(in crate::ui::views) mod presets_bar;
mod response;
mod selection;
mod sidechain;
mod vst_card;

use self::{
    curves_dynamics::{
        render_bipolar_db_meter, render_drive_meter, render_ott_curve, render_saturator_curve,
        render_transient_curve,
    },
    curves_space::{render_echo_visualizer, render_reverb_visualizer, render_utility_pro_curve},
    curves_texture::{
        render_disperser_curve, render_erosion_curve, render_modulation_curve, render_shaper_curve,
    },
    multiband::render_multiband_filter_curve,
    sidechain::SidechainDrawerCtx,
};
use crate::ui::{
    DawApp, DesignSystem,
    components::{
        button::{badge_tag, choice_button},
        curve_overlay::{
            CurveAnchor, CurveGesture, CurveModel, CurvePath, GestureHandler, interactive_curve_box,
        },
        device_layout::{
            ChoiceStepperConfig, DEVICE_DUAL_VISUAL_W, DEVICE_KNOB_W, DEVICE_WIDE_VISUAL_W,
            StepCallback, choice_stepper, device_knob_grid, device_mode_row, device_split_body,
            device_stack_body,
        },
        frequency,
    },
    fx::FxTarget,
};
use elevate::{
    musical::{
        fx::{FxEdit, FxId, FxKind},
        track::{MASTER_TRACK_ID, TrackId},
    },
    scripting::audio_components::AudioControl,
};
use gpui::{
    AnyElement, Context, Div, ElementId, IntoElement, MouseButton, component::tooltip::Tooltip,
    div, prelude::*, px, rgb,
};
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
        let band_location = (target.track != MASTER_TRACK_ID)
            .then(|| self.tracks.get(self.cursor_row))
            .flatten()
            .and_then(|track| {
                let bands = track.chain.bands();
                let idx = bands.iter().position(|band| {
                    track
                        .chain
                        .find(band.chain)
                        .is_some_and(|branch| branch.find(id).is_some())
                })?;
                Some(format!(
                    "{} · {}",
                    track.name,
                    super::tejer::band_name(idx, bands.len())
                ))
            });

        let ds = &self.ds;
        let track = target.track;
        let desc = effect.descriptor();
        if desc.id == elevate::primitives::lab_drive::ID && drive::supports(&desc.controls) {
            return drive::panel(self, track, id, parameters, cx);
        }
        let sound = desc
            .controls
            .iter()
            .find(|c| c.sound_switch())
            .and_then(|c| parameters.get(&c.id))
            .copied()
            .unwrap_or(0.);
        let v2 = sound >= 1.;
        let v3 = sound >= 2.;
        let is_auto = desc.id == "hay.fx.lab440_auto_filter";
        let is_comp = desc.id == COMP_ID;
        let panel = is_comp.then(|| self.lua_components.panels.for_fx(id));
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
        let is_grain = matches!(
            desc.id.as_str(),
            "hay.fx.grain_cloud" | "hay.fx.grain_reverse" | "hay.fx.grain_harmony"
        );
        let is_erosion = desc.id == EROSION_ID;
        let is_two_col = is_comp || is_ott || is_multiband_filter;
        let left_visual_w = if is_ott {
            DEVICE_DUAL_VISUAL_W
        } else {
            DEVICE_WIDE_VISUAL_W
        };

        let tempo_sync =
            (is_echo || is_reverb) && parameters.get(&9).copied().unwrap_or(0.0) >= 0.5;
        let mod_sync = is_modulation && parameters.get(&1).copied().unwrap_or(0.0) >= 0.5;

        let mut choice_rows = Vec::new();
        let mut knob_items: Vec<AnyElement> = Vec::new();
        let mut sc_controls: Vec<&AudioControl> = Vec::new();

        if let Some(sound) = desc.controls.iter().find(|c| c.sound_switch()) {
            choice_rows.push(render_lua_component_choices_inline(
                ds,
                track,
                id,
                sound,
                parameters.get(&sound.id).copied().unwrap_or(0.),
                false,
                cx,
            ));
        }
        let controls = panel.map(|p| p.controls(desc));
        for control in controls
            .iter()
            .flatten()
            .copied()
            .chain(desc.controls.iter().filter(|_| controls.is_none()))
        {
            if control.sound_switch() {
                continue;
            }
            let parameter = control.id;
            if (is_comp && matches!(parameter, 8 | 9 | 14 | 15)) || (is_transient && parameter == 3)
            {
                sc_controls.push(control);
                continue;
            }
            if is_multiband_filter {
                continue;
            }
            if !v3
                && ((is_reverb && parameter == 12)
                    || (is_limiter && parameter == 4)
                    || (is_ott && parameter == 9))
            {
                continue;
            }
            if (is_echo || is_reverb) && !tempo_sync && (parameter == 10 || parameter == 11) {
                continue;
            }
            if (is_echo || is_reverb) && tempo_sync && (parameter == 1 || parameter == 2) {
                continue;
            }
            if is_grain && parameter == 1 && parameters.get(&8).copied().unwrap_or(0.) > 0. {
                continue;
            }
            if is_modulation && !mod_sync && parameter == 3 {
                continue;
            }
            if is_modulation && mod_sync && parameter == 2 {
                continue;
            }
            let value = parameters
                .get(&parameter)
                .copied()
                .unwrap_or(control.default);
            if !control.choices.is_empty() {
                let show_prefix = control.choices.len() > 4
                    || ((is_echo || is_reverb) && matches!(parameter, 10 | 11));
                choice_rows.push(render_lua_component_choices_inline(
                    ds,
                    track,
                    id,
                    control,
                    value,
                    show_prefix,
                    cx,
                ));
            } else {
                knob_items.push(
                    knobs::render_lua_control_knob(
                        self,
                        ds,
                        track,
                        id,
                        &desc.id,
                        control,
                        value,
                        DEVICE_KNOB_W,
                        cx,
                    )
                    .into_any_element(),
                );
            }
        }

        let mut visual_block = div()
            .when(is_two_col, |d| d.w(px(left_visual_w)).flex_shrink_0())
            .when(!is_two_col, |d| d.w_full())
            .flex()
            .flex_col()
            .justify_start()
            .gap(px(3.0));
        let mut has_visual = false;

        if let Some(display) = lab::monitor(
            ds,
            &desc.id,
            effect.monitor_value(),
            parameters.get(&0).copied().unwrap_or(320.),
        ) {
            visual_block = visual_block.child(display);
            has_visual = true;
        }
        let bpm = self.timeline.tempo.bpm();
        if panel.is_some_and(|p| p.pressure.enabled) {
            knob_items.insert(0, self.pressure_knob(target, parameters, cx));
        }
        if panel.is_some_and(|p| p.meter) || is_limiter {
            visual_block =
                visual_block.child(compressor::render_gr_meter(ds, effect.gain_reduction_db()));
            has_visual = true;
        }
        if panel.is_some_and(|p| p.curve) {
            has_visual = true;
            visual_block = visual_block.child(compressor::render_compressor_section(
                ds, track, id, parameters, cx,
            ));
        }
        if is_transient {
            let attack = parameters.get(&0).copied().unwrap_or(0.0);
            let sustain = parameters.get(&1).copied().unwrap_or(0.0);
            let speed = parameters.get(&2).copied().unwrap_or(50.0);
            visual_block = visual_block
                .child(render_bipolar_db_meter(
                    ds,
                    "Trans",
                    effect.gain_reduction_db(),
                ))
                .child(render_transient_curve(
                    ds, track, id, attack, sustain, speed, cx,
                ));
            has_visual = true;
        }
        if is_saturator {
            let drive = parameters.get(&0).copied().unwrap_or(6.0);
            let bias = parameters.get(&1).copied().unwrap_or(0.0);
            let tone = parameters.get(&2).copied().unwrap_or(0.0);
            let mode = parameters.get(&5).copied().unwrap_or(0.0).round() as u8;
            let os = parameters.get(&6).copied().unwrap_or(1.0) >= 0.5;
            visual_block = visual_block
                .child(render_drive_meter(ds, effect.gain_reduction_db()))
                .child(render_saturator_curve(
                    ds, track, id, drive, bias, tone, mode, os, v2, cx,
                ));
            has_visual = true;
        }
        if is_ott {
            let depth = parameters.get(&0).copied().unwrap_or(50.0);
            let low = parameters.get(&4).copied().unwrap_or(0.0);
            let mid = parameters.get(&5).copied().unwrap_or(0.0);
            let high = parameters.get(&6).copied().unwrap_or(0.0);
            visual_block = visual_block
                .child(render_bipolar_db_meter(
                    ds,
                    "OTT",
                    effect.gain_reduction_db(),
                ))
                .child(render_ott_curve(
                    ds,
                    track,
                    id,
                    depth,
                    low,
                    mid,
                    high,
                    effect.band_change_db(),
                    cx,
                ));
            has_visual = true;
        }
        if is_utility_pro {
            let gain = parameters.get(&0).copied().unwrap_or(0.0);
            let width = parameters.get(&1).copied().unwrap_or(100.0);
            let bass_mono = parameters.get(&2).copied().unwrap_or(0.0) >= 0.5;
            let bass_freq = parameters.get(&3).copied().unwrap_or(120.0);
            visual_block = visual_block.child(render_utility_pro_curve(
                ds, track, id, gain, width, bass_mono, bass_freq, cx,
            ));
            has_visual = true;
        }
        if is_shaper {
            let shape = parameters.get(&0).copied().unwrap_or(0.0).round() as u8;
            let rate = parameters.get(&1).copied().unwrap_or(2.0).round() as u8;
            let depth = parameters.get(&2).copied().unwrap_or(80.0);
            let curve = parameters.get(&3).copied().unwrap_or(0.0);
            let phase = parameters.get(&5).copied().unwrap_or(0.0);
            let split_hz = parameters.get(&6).copied().unwrap_or(20.0);
            visual_block = visual_block
                .child(compressor::render_gr_meter(ds, effect.gain_reduction_db()))
                .child(render_shaper_curve(
                    ds, track, id, shape, rate, depth, curve, phase, split_hz, cx,
                ));
            has_visual = true;
        }
        if is_disperser {
            let freq = parameters.get(&0).copied().unwrap_or(220.0);
            let amount = parameters.get(&1).copied().unwrap_or(16.0);
            let pinch = parameters.get(&2).copied().unwrap_or(50.0);
            let spread = parameters.get(&3).copied().unwrap_or(0.0);
            visual_block = visual_block.child(render_disperser_curve(
                ds,
                track,
                id,
                freq,
                amount,
                pinch,
                spread,
                parameters.get(&4).copied().unwrap_or(100.),
                cx,
            ));
            has_visual = true;
        }
        if is_modulation {
            let mode = parameters.get(&0).copied().unwrap_or(0.0).round() as u8;
            let sync = parameters.get(&1).copied().unwrap_or(0.0) >= 0.5;
            let rate_hz = parameters.get(&2).copied().unwrap_or(0.8);
            let rate_div = parameters.get(&3).copied().unwrap_or(2.0).round() as u8;
            let depth = parameters.get(&4).copied().unwrap_or(55.0);
            let feedback = parameters.get(&5).copied().unwrap_or(25.0);
            let stereo = parameters.get(&6).copied().unwrap_or(90.0);
            visual_block = visual_block.child(render_modulation_curve(
                ds, track, id, mode, sync, rate_hz, rate_div, depth, feedback, stereo, cx,
            ));
            has_visual = true;
        }
        if is_grain {
            visual_block = visual_block.child(grain::display(
                ds, target, id, desc, parameters, bpm as f32, cx,
            ));
            has_visual = true;
        }
        if is_erosion {
            let mode = parameters.get(&0).copied().unwrap_or(1.0).round() as u8;
            let freq = parameters.get(&1).copied().unwrap_or(3500.0);
            let width = parameters.get(&2).copied().unwrap_or(1.5);
            let amount = parameters.get(&3).copied().unwrap_or(35.0);
            visual_block = visual_block.child(render_erosion_curve(
                ds, track, id, mode, freq, width, amount, cx,
            ));
            has_visual = true;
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
            let sr = f64::from(effect.sample_rate());
            visual_block = visual_block
                .child(self.spectrum_legend("Input", "Output".into(), "Curve", cx))
                .child(render_multiband_filter_curve(
                    ds,
                    track,
                    id,
                    sr,
                    low_xover,
                    high_xover,
                    solo,
                    modes,
                    cutoffs,
                    qs,
                    gains,
                    mix,
                    v2,
                    v3,
                    self.fx.analyzers.comparison(id, id, ds),
                    cx,
                ));
            has_visual = true;
        }
        if is_echo {
            let mode = parameters.get(&0).copied().unwrap_or(0.0) as u8;
            let time_l = parameters.get(&1).copied().unwrap_or(375.0);
            let time_r = parameters.get(&2).copied().unwrap_or(375.0);
            let feedback = parameters.get(&3).copied().unwrap_or(42.0);
            let lp_hz = parameters.get(&5).copied().unwrap_or(6500.0);
            let div_l = parameters.get(&10).copied().unwrap_or(3.0).round() as u8;
            let div_r = parameters.get(&11).copied().unwrap_or(3.0).round() as u8;
            visual_block = visual_block.child(render_echo_visualizer(
                ds, track, id, mode, v3, tempo_sync, bpm, time_l, time_r, div_l, div_r, feedback,
                lp_hz, cx,
            ));
            has_visual = true;
        }
        if is_reverb {
            let freeze = parameters.get(&0).copied().unwrap_or(0.0) >= 0.5;
            let predelay = parameters.get(&1).copied().unwrap_or(18.0);
            let decay = parameters.get(&2).copied().unwrap_or(2.4);
            let size = parameters.get(&3).copied().unwrap_or(65.0);
            let mix = parameters.get(&8).copied().unwrap_or(32.0);
            let pre_div = parameters.get(&10).copied().unwrap_or(2.0).round() as u8;
            let decay_div = parameters.get(&11).copied().unwrap_or(2.0).round() as u8;
            let early = parameters.get(&12).copied().unwrap_or(35.);
            visual_block = visual_block.child(render_reverb_visualizer(
                ds, track, id, freeze, v3, tempo_sync, bpm, predelay, decay, pre_div, decay_div,
                size, mix, early, cx,
            ));
            has_visual = true;
        }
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
            visual_block = visual_block
                .child(self.spectrum_legend("Input", "Output".into(), "Curve", cx))
                .child(response::plot(
                    ds,
                    response::ResponsePlotCtx {
                        fx_id: id,
                        descriptor: desc,
                        parameters,
                        node: resp_node,
                        rate,
                    },
                    self.fx.analyzers.comparison(id, id, ds),
                    on_edit,
                ));
            has_visual = true;
        }

        let sc_open = self.fx.sidechain_open.contains(&id);
        let sc_drawer =
            ((is_comp || is_transient || is_auto) && track != MASTER_TRACK_ID).then(|| {
                self.render_sidechain_drawer(
                    SidechainDrawerCtx {
                        track,
                        fx_id: id,
                        current: node.sidechain,
                        title: if is_comp {
                            "SIDECHAIN"
                        } else {
                            "DETECTOR SIDECHAIN"
                        },
                        is_comp,
                        parameters: Some(parameters),
                        sc_controls: &sc_controls,
                    },
                    cx,
                )
            });

        let mut controls_col = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .justify_start()
            .gap(px(4.0));

        if !choice_rows.is_empty() || band_location.is_some() {
            let mut mode_bar = device_mode_row(ds);
            if let Some(loc) = band_location {
                mode_bar = mode_bar.child(badge_tag(ds, loc, ds.cyan));
            }
            for row in choice_rows {
                mode_bar = mode_bar.child(row);
            }
            controls_col = controls_col.child(mode_bar);
        }

        if !knob_items.is_empty() {
            controls_col = controls_col.child(device_knob_grid().children(knob_items));
        }

        if is_multiband_filter {
            let mut split = device_split_body(ds);
            if has_visual {
                split = split.child(visual_block);
            }
            return split.child(controls_col.child(knobs::render_multiband_console(
                self,
                ds,
                track,
                id,
                &desc.id,
                &desc.controls,
                parameters,
                cx,
            )));
        }

        if is_two_col {
            let editor = self.render_panel_editor(target, cx);
            if is_comp
                && !sc_open
                && let Some(drawer) = sc_drawer
            {
                return device_split_body(ds)
                    .child(visual_block.child(drawer))
                    .child(controls_col)
                    .children(editor);
            }
            let mut split = device_split_body(ds);
            if has_visual {
                split = split.child(visual_block);
            }
            split = split.child(controls_col);
            if let Some(drawer) = sc_drawer {
                split = split.child(drawer);
            }
            return split.children(editor);
        }

        // Standard Ableton-compact stacked module (top visualizer -> 1-line mode row -> dense knob grid)
        let mut stack = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .justify_start()
            .gap(px(4.0));
        if has_visual {
            stack = stack.child(visual_block);
        }
        stack = stack.child(controls_col);

        if sc_open && let Some(drawer) = sc_drawer {
            device_split_body(ds).child(stack).child(drawer)
        } else {
            if let Some(drawer) = sc_drawer {
                stack = stack.child(drawer);
            }
            device_stack_body(ds).child(stack)
        }
    }
}

pub(super) fn render_lua_component_choices_inline(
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
    if count > 4 || total_chars > 20 {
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
