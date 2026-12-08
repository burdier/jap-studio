//! **Hay LFO** visual module inspired by Ableton Live LFO:
//! live scope, 6 shapes, Sync/Hz, Depth/Phase, and 1-click visual mapping (`Map` + `≡`).
use crate::ui::{
    DawApp,
    components::{
        button::{flat_control, led_dot},
        curve_overlay::{
            CurveAnchor, CurveGesture, CurveModel, CurvePath, GestureHandler, interactive_curve_box,
        },
        fx_knob::{FxKnobConfig, fx_knob},
        slider::{FractionSet, Reset},
    },
};
use elevate::musical::modulation::{LfoDivision, LfoPolarity, LfoRate, LfoShape, LfoSpec};
use gpui::{Context, ElementId, FontWeight, MouseButton, div, prelude::*, px, rgb, rgba};
use std::rc::Rc;

const MAP_AMBER: u32 = 0xf59e0b;

impl DawApp {
    /// Main **Hay LFO** visual panel (Ableton Live LFO style).
    pub(super) fn render_lfo_panel(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let ds = &self.ds;
        let lfos = &self.timeline.modulation.lfos;
        let active_id = self.active_lfo_id();
        let active_lfo = active_id.and_then(|id| self.timeline.modulation.lfo(id));

        let mut panel = div()
            .id("hay-lfo-panel")
            .p_2()
            .flex()
            .flex_col()
            .gap_2()
            .bg(rgb(ds.panel_dark))
            .border_t_1()
            .border_color(rgb(if self.lfo_map_armed() {
                MAP_AMBER
            } else {
                ds.frame_border()
            }));

        // 1. LFO selector row (LFO 1, LFO 2, +, Close)
        let mut tab_row = div()
            .flex()
            .items_center()
            .justify_between()
            .gap_1()
            .flex_wrap();
        let mut chips = div()
            .flex()
            .items_center()
            .gap_1()
            .flex_wrap()
            .child(self.render_mod_type_switcher(cx));
        for lfo in lfos {
            let id = lfo.id;
            let selected = Some(id) == active_id;
            let routes_n = self
                .timeline
                .modulation
                .routes
                .iter()
                .filter(|r| r.source == id && r.enabled)
                .count();
            let chip_label = if routes_n > 0 {
                format!("{} ({routes_n})", lfo.name)
            } else {
                lfo.name.clone()
            };
            chips = chips.child(
                flat_control(ds, selected, ds.cyan)
                    .id(("lfo-tab", id.0 as usize))
                    .h(px(20.0))
                    .px(px(6.0))
                    .gap(px(4.0))
                    .child(led_dot(
                        if lfo.enabled { ds.cyan } else { ds.muted },
                        5.5,
                        lfo.enabled,
                    ))
                    .child(
                        div()
                            .text_size(px(10.0))
                            .text_color(rgb(if selected { ds.cyan } else { ds.text }))
                            .child(chip_label),
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.select_lfo(id);
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            );
        }
        chips = chips.child(
            flat_control(ds, false, ds.accent)
                .id("lfo-add-new")
                .h(px(20.0))
                .px(px(6.0))
                .text_xs()
                .text_color(rgb(ds.accent))
                .child("+ LFO")
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        let _ = this.create_new_lfo();
                        cx.stop_propagation();
                        cx.notify();
                    }),
                ),
        );
        tab_row = tab_row.child(chips);

        if let Some(lfo) = active_lfo {
            let id = lfo.id;
            let enabled = lfo.enabled;
            tab_row = tab_row.child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(
                        flat_control(ds, enabled, ds.cyan)
                            .id("lfo-power")
                            .h(px(20.0))
                            .px(px(6.0))
                            .text_size(px(10.0))
                            .text_color(rgb(if enabled { ds.cyan } else { ds.muted }))
                            .child(if enabled { "ON" } else { "OFF" })
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, _, cx| {
                                    this.set_lfo_enabled(id, !enabled);
                                    cx.stop_propagation();
                                    cx.notify();
                                }),
                            ),
                    )
                    .child(
                        flat_control(ds, false, ds.danger)
                            .id("lfo-delete")
                            .h(px(20.0))
                            .px(px(5.0))
                            .text_size(px(10.0))
                            .text_color(rgb(ds.muted))
                            .child("×")
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, _, cx| {
                                    this.delete_lfo(id);
                                    cx.stop_propagation();
                                    cx.notify();
                                }),
                            ),
                    ),
            );
        }
        panel = panel.child(tab_row);

        let Some(lfo) = active_lfo.cloned() else {
            return panel.child(
                div()
                    .p_2()
                    .rounded(px(ds.radius_sm))
                    .bg(rgb(ds.panel))
                    .border_1()
                    .border_color(rgb(ds.frame_border()))
                    .text_xs()
                    .text_color(rgb(ds.muted))
                    .child(self.tr("lfo.empty_hint")),
            );
        };

        let lfo_id = lfo.id;
        let routes: Vec<_> = self
            .timeline
            .modulation
            .routes
            .iter()
            .filter(|r| r.source == lfo_id)
            .copied()
            .collect();
        let primary_route = routes.first().copied();
        let visual_depth = primary_route.map(|r| r.depth).unwrap_or(1.0);
        let is_mapping = self.lfo_ui.mapping_lfo == Some(lfo_id);

        // 2. Horizontal split body: Left (scope + shapes/mode) | Right (knobs + Map + Multimap)
        let shape_glyph = |shape: LfoShape| -> &'static str {
            match shape {
                LfoShape::Sine => "〜",
                LfoShape::Triangle => "△",
                LfoShape::SawUp => "⟋",
                LfoShape::SawDown => "⟍",
                LfoShape::Square => "⊓",
                LfoShape::SampleAndHold => "⊔",
            }
        };
        let is_sync = matches!(lfo.rate, LfoRate::Sync(_));
        let is_bipolar = lfo.polarity == LfoPolarity::Bipolar;

        let mode_strip = div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(3.0))
            .child(div().flex().items_center().gap(px(2.0)).children(
                LfoShape::ALL.into_iter().map(|shape| {
                    let active = lfo.shape == shape;
                    flat_control(ds, active, ds.cyan)
                        .id(("lfo-shape", shape as usize))
                        .h(px(20.0))
                        .px(px(5.0))
                        .text_size(px(10.0))
                        .text_color(rgb(if active { ds.cyan } else { ds.text }))
                        .child(shape_glyph(shape))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                this.set_lfo_shape(lfo_id, shape);
                                cx.stop_propagation();
                                cx.notify();
                            }),
                        )
                }),
            ))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(2.0))
                    .child(
                        flat_control(ds, is_sync, ds.cyan)
                            .id("lfo-mode-sync")
                            .h(px(20.0))
                            .px(px(5.0))
                            .text_size(px(9.5))
                            .text_color(rgb(if is_sync { ds.cyan } else { ds.text }))
                            .child(if is_sync { "Sync" } else { "Hz" })
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, _, cx| {
                                    this.set_lfo_sync_mode(lfo_id, !is_sync);
                                    cx.stop_propagation();
                                    cx.notify();
                                }),
                            ),
                    )
                    .child(
                        flat_control(ds, is_bipolar, ds.accent)
                            .id("lfo-polarity-toggle")
                            .h(px(20.0))
                            .px(px(5.0))
                            .text_size(px(9.5))
                            .text_color(rgb(if is_bipolar { ds.accent } else { ds.cyan }))
                            .child(if is_bipolar { "±Bip" } else { "+Uni" })
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, _, cx| {
                                    let next = if is_bipolar {
                                        LfoPolarity::Unipolar
                                    } else {
                                        LfoPolarity::Bipolar
                                    };
                                    this.set_lfo_polarity(lfo_id, next);
                                    cx.stop_propagation();
                                    cx.notify();
                                }),
                            ),
                    ),
            );

        let left_col = div()
            .w(px(236.0))
            .flex_shrink_0()
            .flex()
            .flex_col()
            .gap(px(5.0))
            .child(self.render_lfo_scope(&lfo, visual_depth, cx))
            .child(mode_strip);

        // Rotary knobs on one horizontal row: Rate, Phase, Depth (if mapped)
        let rate_fraction = rate_to_fraction(lfo.rate);
        let rate_readout = lfo.rate.label();
        let set_rate: FractionSet = Rc::new(cx.listener(move |this, frac: &f32, _, cx| {
            this.set_lfo_rate(lfo_id, fraction_to_rate(*frac, is_sync));
            cx.notify();
        }));
        let reset_rate: Reset = Rc::new(cx.listener(move |this, _, _, cx| {
            let default_rate = if is_sync {
                LfoRate::Sync(LfoDivision::Quarter)
            } else {
                LfoRate::hz(1.0)
            };
            this.set_lfo_rate(lfo_id, default_rate);
            cx.notify();
        }));

        let phase_fraction = lfo.phase.rem_euclid(1.0);
        let phase_deg = (phase_fraction * 360.0).round() as i32;
        let set_phase: FractionSet = Rc::new(cx.listener(move |this, frac: &f32, _, cx| {
            this.set_lfo_phase(lfo_id, *frac);
            cx.notify();
        }));
        let reset_phase: Reset = Rc::new(cx.listener(move |this, _, _, cx| {
            this.set_lfo_phase(lfo_id, 0.0);
            cx.notify();
        }));

        let mut knobs = div()
            .flex()
            .items_start()
            .gap(px(6.0))
            .child(fx_knob(
                ds,
                FxKnobConfig {
                    id: ElementId::from(("lfo-rate-knob", lfo_id.0 as usize)),
                    label: self.tr("lfo.rate").into(),
                    value_text: rate_readout,
                    fraction: rate_fraction,
                    bipolar: false,
                    color: ds.cyan,
                    width: 68.0,
                    diameter: 28.0,
                    map_armed: false,
                    mods: &[],
                },
                set_rate,
                reset_rate,
            ))
            .child(fx_knob(
                ds,
                FxKnobConfig {
                    id: ElementId::from(("lfo-phase-knob", lfo_id.0 as usize)),
                    label: self.tr("lfo.phase").into(),
                    value_text: format!("{phase_deg}°"),
                    fraction: phase_fraction,
                    bipolar: false,
                    color: ds.cyan,
                    width: 64.0,
                    diameter: 28.0,
                    map_armed: false,
                    mods: &[],
                },
                set_phase,
                reset_phase,
            ));

        if let Some(route) = primary_route {
            let route_id = route.id;
            let depth_frac = ((route.depth + 1.0) * 0.5).clamp(0.0, 1.0);
            let set_depth: FractionSet = Rc::new(cx.listener(move |this, frac: &f32, _, cx| {
                this.set_lfo_route_depth(route_id, *frac * 2.0 - 1.0);
                cx.notify();
            }));
            let reset_depth: Reset = Rc::new(cx.listener(move |this, _, _, cx| {
                this.set_lfo_route_depth(route_id, 0.5);
                cx.notify();
            }));
            knobs = knobs.child(fx_knob(
                ds,
                FxKnobConfig {
                    id: ElementId::from(("lfo-depth-knob", lfo_id.0 as usize)),
                    label: self.tr("lfo.depth").into(),
                    value_text: format!("{:+.0}%", route.depth * 100.0),
                    fraction: depth_frac,
                    bipolar: true,
                    color: ds.accent,
                    width: 64.0,
                    diameter: 28.0,
                    map_armed: false,
                    mods: &[],
                },
                set_depth,
                reset_depth,
            ));
        }

        let multimap_open = self.lfo_ui.multimap_open;
        let map_text = if is_mapping {
            self.tr("lfo.map_waiting").to_string()
        } else {
            self.tr("lfo.map_button").to_string()
        };

        let mut right_col = div()
            .id("lfo-right-col")
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .justify_between()
            .gap(px(5.0))
            .child(knobs)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(
                        flat_control(ds, is_mapping, MAP_AMBER)
                            .id("lfo-map-btn")
                            .flex_1()
                            .h(px(24.0))
                            .px(px(8.0))
                            .justify_center()
                            .bg(if is_mapping {
                                rgba((MAP_AMBER << 8) | 0x33)
                            } else {
                                rgb(ds.panel)
                            })
                            .border_color(rgb(if is_mapping { MAP_AMBER } else { ds.accent }))
                            .text_xs()
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(if is_mapping { MAP_AMBER } else { ds.text }))
                            .child(map_text)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, _, cx| {
                                    this.toggle_lfo_map_mode(lfo_id);
                                    cx.stop_propagation();
                                    cx.notify();
                                }),
                            ),
                    )
                    .child(
                        flat_control(ds, multimap_open, ds.cyan)
                            .id("lfo-multimap-toggle")
                            .h(px(24.0))
                            .px(px(8.0))
                            .text_xs()
                            .text_color(rgb(if multimap_open { ds.cyan } else { ds.text }))
                            .child(format!("≡ {}", routes.len()))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _, _, cx| {
                                    this.lfo_ui.multimap_open = !this.lfo_ui.multimap_open;
                                    cx.stop_propagation();
                                    cx.notify();
                                }),
                            ),
                    ),
            );

        right_col = self.append_mod_mapping_footer(
            right_col,
            lfo_id,
            &routes,
            primary_route,
            is_mapping,
            cx,
        );

        panel = panel.child(
            div()
                .flex()
                .flex_row()
                .items_stretch()
                .gap(px(10.0))
                .child(left_col)
                .child(right_col),
        );

        panel
    }

    fn render_lfo_scope(
        &self,
        lfo: &LfoSpec,
        depth: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let ds = &self.ds;
        let lfo_id = lfo.id;
        let (beat, bpm) = self.lfo_visual_clock();
        let cycles_now = lfo.rate.cycles_at(beat, bpm);
        let live_x = (cycles_now.rem_euclid(2.0) * 0.5) as f32;
        let phase_offset = f64::from(lfo.phase.rem_euclid(1.0));

        // Maps an LFO signal [-1..1] or [0..1] * depth to the vertical axis [0.08..0.92].
        let map_y = |raw: f32| -> f32 {
            let scaled = (raw * depth).clamp(-1.0, 1.0);
            match lfo.polarity {
                LfoPolarity::Bipolar => (0.5 + scaled * 0.42).clamp(0.06, 0.94),
                LfoPolarity::Unipolar => {
                    if depth >= 0.0 {
                        (0.10 + scaled * 0.80).clamp(0.06, 0.94)
                    } else {
                        (0.90 + scaled * 0.80).clamp(0.06, 0.94)
                    }
                }
            }
        };

        let samples = 96usize;
        let mut points = Vec::with_capacity(samples + 1);
        for i in 0..=samples {
            let nx = i as f32 / samples as f32;
            let cycle = f64::from(nx) * 2.0 + phase_offset;
            let raw = lfo.shape.sample(cycle);
            let sig = match lfo.polarity {
                LfoPolarity::Bipolar => raw,
                LfoPolarity::Unipolar => (raw * 0.5 + 0.5).clamp(0.0, 1.0),
            };
            points.push((nx, map_y(sig)));
        }

        let live_raw = lfo.shape.sample(f64::from(live_x) * 2.0 + phase_offset);
        let live_sig = match lfo.polarity {
            LfoPolarity::Bipolar => live_raw,
            LfoPolarity::Unipolar => (live_raw * 0.5 + 0.5).clamp(0.0, 1.0),
        };
        let live_out = if lfo.enabled { live_sig * depth } else { 0.0 };
        let live_y = map_y(if lfo.enabled { live_sig } else { 0.0 });
        let baseline = match lfo.polarity {
            LfoPolarity::Bipolar => Some(0.5),
            LfoPolarity::Unipolar => Some(if depth >= 0.0 { 0.10 } else { 0.90 }),
        };

        let curve_color = if lfo.enabled { ds.cyan } else { ds.muted };
        let model = CurveModel {
            grid_x: vec![0.25, 0.5, 0.75],
            grid_y: vec![0.25, 0.5, 0.75],
            baseline,
            curves: vec![CurvePath {
                points,
                color: curve_color,
                stroke_px: 2.0,
                fill_alpha: if lfo.enabled { 0x30 } else { 0x12 },
            }],
            anchors: vec![CurveAnchor {
                x: live_x,
                y: live_y,
                stem: true,
                crosshair: true,
                color: if lfo.enabled { ds.accent } else { ds.muted },
            }],
            header: format!("{} · {}", lfo.shape.label(), lfo.rate.label()).into(),
            readout: format!("{live_out:+.2}").into(),
            height_px: 78.0,
            ..Default::default()
        };

        let on_gesture: GestureHandler =
            Rc::new(cx.listener(move |this, gesture: &CurveGesture, _, cx| {
                match *gesture {
                    CurveGesture::Move { x, .. } => {
                        this.set_lfo_phase(lfo_id, x);
                    }
                    CurveGesture::Wheel { delta, .. } => {
                        let step = if delta > 0.0 { 1 } else { -1 };
                        this.step_lfo_rate(lfo_id, step);
                    }
                    CurveGesture::Reset => {
                        this.set_lfo_phase(lfo_id, 0.0);
                    }
                    CurveGesture::Commit => {}
                }
                cx.notify();
            }));

        interactive_curve_box(
            gpui::ElementId::from(("hay-lfo-scope", lfo_id.0 as usize)),
            ds,
            model,
            on_gesture,
        )
    }
}

fn rate_to_fraction(rate: LfoRate) -> f32 {
    match rate {
        LfoRate::Sync(div) => {
            let idx = LfoDivision::ALL.iter().position(|d| *d == div).unwrap_or(4);
            idx as f32 / (LfoDivision::ALL.len().saturating_sub(1).max(1)) as f32
        }
        LfoRate::Hz(hz) => {
            let lo = LfoRate::MIN_HZ.ln();
            let hi = LfoRate::MAX_HZ.ln();
            ((hz.clamp(LfoRate::MIN_HZ, LfoRate::MAX_HZ).ln() - lo) / (hi - lo)).clamp(0.0, 1.0)
        }
    }
}

fn fraction_to_rate(fraction: f32, sync: bool) -> LfoRate {
    let f = fraction.clamp(0.0, 1.0);
    if sync {
        let max_idx = LfoDivision::ALL.len() - 1;
        let idx = (f * max_idx as f32).round() as usize;
        LfoRate::Sync(LfoDivision::ALL[idx.min(max_idx)])
    } else {
        let lo = LfoRate::MIN_HZ.ln();
        let hi = LfoRate::MAX_HZ.ln();
        LfoRate::hz((lo + f * (hi - lo)).exp())
    }
}
