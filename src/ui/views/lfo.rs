//! **Hay LFO** Ableton-compact `308 px` visual module (`device_layout`):
//! `24 px` header with instance stepper, live `68 px` scope, 1-line shape/Sync/polarity bar,
//! dense `fx_knob` row + inline `Map` / `≡ N`, and collapsible right-hand routes wing.
use crate::ui::{
    DawApp,
    components::{
        button::{choice_button, choice_control, toggle_badge},
        curve_overlay::{
            CurveAnchor, CurveGesture, CurveModel, CurvePath, GestureHandler, interactive_curve_box,
        },
        device_layout::{
            ChoiceStepperConfig, DEVICE_CURVE_H, DEVICE_KNOB_D, DEVICE_KNOB_W, StepCallback,
            choice_stepper, device_header, device_mode_row, device_scroll_body, device_split_body,
            device_stack_body,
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
    /// Main **Hay LFO** visual panel (Ableton Live LFO compact module).
    pub(super) fn render_lfo_panel(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let ds = &self.ds;
        let lfos = &self.timeline.modulation.lfos;
        let active_id = self.active_lfo_id();
        let active_idx = active_id.and_then(|id| lfos.iter().position(|l| l.id == id));
        let active_lfo = active_idx.and_then(|i| lfos.get(i));

        // 1. Canonical 24px device_header: [〜 LFO | ∿ Env] + instance stepper + [+] + [ON] + [×]
        let mut left_hdr = div()
            .flex()
            .items_center()
            .gap(px(3.0))
            .min_w_0()
            .child(self.render_mod_type_switcher(cx));

        if let Some((idx, lfo)) = active_idx.zip(active_lfo) {
            let routes_n = self
                .timeline
                .modulation
                .routes
                .iter()
                .filter(|r| r.source == lfo.id && r.enabled)
                .count();
            let chip_label = if routes_n > 0 {
                format!("{} ({routes_n})", lfo.name)
            } else {
                lfo.name.clone()
            };
            if lfos.len() > 1 {
                let count = lfos.len();
                let prev_id = lfos[(idx + count - 1) % count].id;
                let next_id = lfos[(idx + 1) % count].id;
                let on_prev: StepCallback = Rc::new(cx.listener(move |this, _, _, cx| {
                    this.select_lfo(prev_id);
                    cx.stop_propagation();
                    cx.notify();
                }));
                let on_next: StepCallback = Rc::new(cx.listener(move |this, _, _, cx| {
                    this.select_lfo(next_id);
                    cx.stop_propagation();
                    cx.notify();
                }));
                left_hdr = left_hdr.child(choice_stepper(
                    ds,
                    ChoiceStepperConfig {
                        id: ElementId::from("lfo-inst-step"),
                        prefix: None,
                        value: chip_label.into(),
                        tooltip: Some("Switch LFO instance (L-click next / R-click prev)".into()),
                        active: lfo.enabled,
                        accent: ds.cyan,
                        max_val_w: 72.0,
                    },
                    on_prev,
                    on_next.clone(),
                    on_next,
                ));
            } else {
                left_hdr = left_hdr.child(choice_button(ds, chip_label, lfo.enabled, ds.cyan));
            }
        }

        left_hdr = left_hdr.child(
            toggle_badge(ds, "+", false, ds.accent)
                .id("lfo-add-new")
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        let _ = this.create_new_lfo();
                        cx.stop_propagation();
                        cx.notify();
                    }),
                ),
        );

        let mut right_hdr = div().flex().items_center().gap(px(3.0)).flex_shrink_0();
        if let Some(lfo) = active_lfo {
            let id = lfo.id;
            let enabled = lfo.enabled;
            right_hdr = right_hdr
                .child(
                    toggle_badge(ds, if enabled { "ON" } else { "OFF" }, enabled, ds.cyan)
                        .id("lfo-power")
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
                    toggle_badge(ds, "×", false, ds.danger)
                        .id("lfo-delete")
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                this.delete_lfo(id);
                                cx.stop_propagation();
                                cx.notify();
                            }),
                        ),
                );
        }

        let header = device_header(ds, self.lfo_map_armed())
            .child(left_hdr)
            .child(right_hdr);

        let root = div()
            .id("hay-lfo-panel")
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_hidden()
            .flex()
            .flex_col()
            .justify_start()
            .bg(rgb(ds.panel_dark))
            .child(header);

        let Some(lfo) = active_lfo.cloned() else {
            return root.child(
                device_scroll_body(ElementId::from("hay-lfo-body")).child(
                    device_stack_body(ds).child(
                        div()
                            .p(px(6.0))
                            .rounded(px(ds.radius_sm))
                            .bg(rgb(ds.panel))
                            .border_1()
                            .border_color(rgb(ds.frame_border()))
                            .text_xs()
                            .text_color(rgb(ds.muted))
                            .child(self.tr("lfo.empty_hint")),
                    ),
                ),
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

        // 2. Compact 1-line mode bar: 6 waveform glyphs + Sync/Hz + ±Bip/+Uni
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

        let mode_strip = device_mode_row(ds)
            .justify_between()
            .child(div().flex().items_center().gap(px(2.0)).children(
                LfoShape::ALL.into_iter().map(|shape| {
                    let active = lfo.shape == shape;
                    choice_button(ds, shape_glyph(shape), active, ds.cyan)
                        .id(("lfo-shape", shape as usize))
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
                        choice_button(ds, if is_sync { "Sync" } else { "Hz" }, is_sync, ds.cyan)
                            .id("lfo-mode-sync")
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
                        choice_button(
                            ds,
                            if is_bipolar { "±" } else { "+" },
                            is_bipolar,
                            ds.accent,
                        )
                        .id("lfo-polarity-toggle")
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

        // 3. Dense bottom row: Rate + Phase + Depth knobs on left, Map + ≡ N cluster on right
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
            .gap(px(3.0))
            .child(fx_knob(
                ds,
                FxKnobConfig {
                    id: ElementId::from(("lfo-rate-knob", lfo_id.0 as usize)),
                    label: self.tr("lfo.rate").into(),
                    value_text: rate_readout,
                    fraction: rate_fraction,
                    bipolar: false,
                    color: ds.cyan,
                    width: DEVICE_KNOB_W,
                    diameter: DEVICE_KNOB_D,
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
                    width: DEVICE_KNOB_W,
                    diameter: DEVICE_KNOB_D,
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
                    width: DEVICE_KNOB_W,
                    diameter: DEVICE_KNOB_D,
                    map_armed: false,
                    mods: &[],
                },
                set_depth,
                reset_depth,
            ));
        }

        let multimap_open = self.lfo_ui.multimap_open;
        let map_text = if is_mapping {
            "Click knob…"
        } else {
            self.tr("lfo.map_button")
        };

        let map_cluster = div()
            .flex_1()
            .min_w(px(84.0))
            .flex()
            .flex_col()
            .justify_start()
            .gap(px(3.0))
            .child(
                choice_control(ds, is_mapping, MAP_AMBER)
                    .id("lfo-map-btn")
                    .w_full()
                    .h(px(22.0))
                    .justify_center()
                    .when(is_mapping, |b| {
                        b.bg(rgba((MAP_AMBER << 8) | 0x2e))
                            .border_color(rgb(MAP_AMBER))
                            .text_color(rgb(MAP_AMBER))
                    })
                    .font_weight(FontWeight::BOLD)
                    .child(map_text.to_string())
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
                choice_control(ds, multimap_open, ds.cyan)
                    .id("lfo-multimap-toggle")
                    .w_full()
                    .h(px(20.0))
                    .justify_center()
                    .child(format!("≡ {} Routes", routes.len()))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.lfo_ui.multimap_open = !this.lfo_ui.multimap_open;
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            );

        let bottom_controls = div()
            .w_full()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(5.0))
            .child(knobs)
            .child(map_cluster);

        let mut main_stack = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .justify_start()
            .gap(px(4.0))
            .child(self.render_lfo_scope(&lfo, visual_depth, cx))
            .child(mode_strip)
            .child(bottom_controls);

        if let Some(pill) = self.render_mod_compact_route_pill(lfo_id, &routes, primary_route, cx) {
            main_stack = main_stack.child(pill);
        }

        let body = if let Some(wing) = self.render_mod_routes_wing(lfo_id, &routes, is_mapping, cx)
        {
            device_split_body(ds).child(main_stack).child(wing)
        } else {
            device_stack_body(ds).child(main_stack)
        };
        root.child(device_scroll_body(ElementId::from("hay-lfo-body")).child(body))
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
            height_px: DEVICE_CURVE_H,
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
