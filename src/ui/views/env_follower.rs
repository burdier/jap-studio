//! **Hay Env Follower** visual module (Ableton Live Envelope Follower style):
//! live peak + envelope oscilloscope, Audio From selector (This Track / Drums / Track),
//! Gain / Rise / Fall controls, +Uni / ±Bip, and shared 1-click `🎯 Map` + `≡` Multimap.
use crate::ui::{
    DawApp,
    components::{
        button::{flat_control, led_dot},
        curve_overlay::{
            CurveAnchor, CurveGesture, CurveModel, CurvePath, GestureHandler, interactive_curve_box,
        },
        slider::{FractionSet, Reset, param_slider},
    },
    env_follower::ENV_SCOPE_LEN,
};
use elevate::musical::{
    env_follower::{EnvFollowerSpec, EnvInputSource},
    modulation::LfoPolarity,
};
use gpui::{Context, FontWeight, MouseButton, div, prelude::*, px, rgb, rgba};
use std::rc::Rc;

const MAP_AMBER: u32 = 0xf59e0b;

impl DawApp {
    /// Main **Hay Env Follower** visual panel inside Track FX rack.
    pub(super) fn render_env_follower_panel(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let ds = &self.ds;
        let envs = &self.timeline.modulation.env_followers;
        let active_id = self.active_env_follower_id();
        let active_env = active_id.and_then(|id| self.timeline.modulation.env_follower(id));

        let mut panel = div()
            .id("hay-env-panel")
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

        // 1. Modulator switcher + Env Follower instance tabs + power/delete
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

        for env in envs {
            let id = env.id;
            let selected = Some(id) == active_id;
            let routes_n = self
                .timeline
                .modulation
                .routes
                .iter()
                .filter(|r| r.source == id && r.enabled)
                .count();
            let chip_label = if routes_n > 0 {
                format!("{} ({routes_n})", env.name)
            } else {
                env.name.clone()
            };
            chips = chips.child(
                flat_control(ds, selected, ds.accent)
                    .id(("env-tab", id.0 as usize))
                    .h(px(20.0))
                    .px(px(6.0))
                    .gap(px(4.0))
                    .child(led_dot(
                        if env.enabled { ds.accent } else { ds.muted },
                        5.5,
                        env.enabled,
                    ))
                    .child(
                        div()
                            .text_size(px(10.0))
                            .text_color(rgb(if selected { ds.accent } else { ds.text }))
                            .child(chip_label),
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.select_env_follower(id);
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            );
        }
        chips = chips.child(
            flat_control(ds, false, ds.accent)
                .id("env-add-new")
                .h(px(20.0))
                .px(px(6.0))
                .text_xs()
                .text_color(rgb(ds.accent))
                .child("+ Env")
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        let _ = this.create_new_env_follower();
                        cx.stop_propagation();
                        cx.notify();
                    }),
                ),
        );
        tab_row = tab_row.child(chips);

        if let Some(env) = active_env {
            let id = env.id;
            let enabled = env.enabled;
            tab_row = tab_row.child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(
                        flat_control(ds, enabled, ds.accent)
                            .id("env-power")
                            .h(px(20.0))
                            .px(px(6.0))
                            .text_size(px(10.0))
                            .text_color(rgb(if enabled { ds.accent } else { ds.muted }))
                            .child(if enabled { "ON" } else { "OFF" })
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, _, cx| {
                                    this.set_env_enabled(id, !enabled);
                                    cx.stop_propagation();
                                    cx.notify();
                                }),
                            ),
                    )
                    .child(
                        flat_control(ds, false, ds.danger)
                            .id("env-delete")
                            .h(px(20.0))
                            .px(px(5.0))
                            .text_size(px(10.0))
                            .text_color(rgb(ds.muted))
                            .child("×")
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, _, cx| {
                                    this.delete_env_follower(id);
                                    cx.stop_propagation();
                                    cx.notify();
                                }),
                            ),
                    ),
            );
        }
        panel = panel.child(tab_row);

        let Some(env) = active_env.cloned() else {
            return panel.child(
                div()
                    .p_2()
                    .rounded(px(ds.radius_sm))
                    .bg(rgb(ds.panel))
                    .border_1()
                    .border_color(rgb(ds.frame_border()))
                    .text_xs()
                    .text_color(rgb(ds.muted))
                    .child(self.tr("env.empty_hint")),
            );
        };

        let env_id = env.id;
        let routes: Vec<_> = self
            .timeline
            .modulation
            .routes
            .iter()
            .filter(|r| r.source == env_id)
            .copied()
            .collect();
        let primary_route = routes.first().copied();
        let visual_depth = primary_route.map(|r| r.depth).unwrap_or(1.0);
        let is_mapping = self.lfo_ui.mapping_lfo == Some(env_id);

        // 2. Live scrolling peak + envelope oscilloscope
        panel = panel.child(self.render_env_scope(&env, visual_depth, cx));

        // 3. Audio From selector (`This Track` | `Drums` | Track cycle) + Polarity toggle
        let is_self = matches!(env.input, EnvInputSource::SelfTrack);
        let is_drums = matches!(env.input, EnvInputSource::Drums);
        let is_ext_track = matches!(env.input, EnvInputSource::Track(_));
        let is_bipolar = env.polarity == LfoPolarity::Bipolar;
        let ext_label = match env.input {
            EnvInputSource::Track(tid) => self
                .tracks
                .iter()
                .find(|t| t.id == tid)
                .map(|t| t.name.to_string())
                .unwrap_or_else(|| format!("T{}", tid.0)),
            _ => self.tr("env.input.track_btn").to_string(),
        };

        panel = panel.child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_1()
                .flex_wrap()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(3.0))
                        .child(
                            div()
                                .text_size(px(10.0))
                                .text_color(rgb(ds.muted))
                                .child(self.tr("env.input_from")),
                        )
                        .child(
                            flat_control(ds, is_self, ds.cyan)
                                .id("env-src-self")
                                .h(px(22.0))
                                .px(px(6.0))
                                .text_size(px(10.0))
                                .text_color(rgb(if is_self { ds.cyan } else { ds.text }))
                                .child(self.tr("env.input.self"))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _, _, cx| {
                                        this.set_env_input(env_id, EnvInputSource::SelfTrack);
                                        cx.stop_propagation();
                                        cx.notify();
                                    }),
                                ),
                        )
                        .child(
                            flat_control(ds, is_drums, ds.cyan)
                                .id("env-src-drums")
                                .h(px(22.0))
                                .px(px(6.0))
                                .text_size(px(10.0))
                                .text_color(rgb(if is_drums { ds.cyan } else { ds.text }))
                                .child(self.tr("env.input.drums"))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _, _, cx| {
                                        this.set_env_input(env_id, EnvInputSource::Drums);
                                        cx.stop_propagation();
                                        cx.notify();
                                    }),
                                ),
                        )
                        .when(!self.tracks.is_empty(), |row| {
                            row.child(
                                flat_control(ds, is_ext_track, ds.cyan)
                                    .id("env-src-track-cycle")
                                    .h(px(22.0))
                                    .px(px(6.0))
                                    .text_size(px(10.0))
                                    .text_color(rgb(if is_ext_track { ds.cyan } else { ds.text }))
                                    .child(format!("▸ {ext_label}"))
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, _, _, cx| {
                                            this.cycle_env_track_input(env_id, 1);
                                            cx.stop_propagation();
                                            cx.notify();
                                        }),
                                    )
                                    .on_mouse_down(
                                        MouseButton::Right,
                                        cx.listener(move |this, _, _, cx| {
                                            this.cycle_env_track_input(env_id, -1);
                                            cx.stop_propagation();
                                            cx.notify();
                                        }),
                                    ),
                            )
                        }),
                )
                .child(
                    flat_control(ds, is_bipolar, ds.accent)
                        .id("env-polarity-toggle")
                        .h(px(22.0))
                        .px(px(6.0))
                        .text_size(px(10.0))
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
                                this.set_env_polarity(env_id, next);
                                cx.stop_propagation();
                                cx.notify();
                            }),
                        ),
                ),
        );

        // 4. Gain, Rise, Fall (+ primary Depth) sliders
        let gain_frac = gain_to_fraction(env.gain);
        let gain_text = format!("{:.0}%", env.gain * 100.0);
        let set_gain: FractionSet = Rc::new(cx.listener(move |this, frac: &f32, _, cx| {
            this.set_env_gain(env_id, fraction_to_gain(*frac));
            cx.notify();
        }));
        let reset_gain: Reset = Rc::new(cx.listener(move |this, _, _, cx| {
            this.set_env_gain(env_id, 1.0);
            cx.notify();
        }));

        let rise_frac = log_to_fraction(
            env.rise_ms,
            EnvFollowerSpec::MIN_RISE_MS,
            EnvFollowerSpec::MAX_RISE_MS,
        );
        let rise_text = format_ms(env.rise_ms);
        let set_rise: FractionSet = Rc::new(cx.listener(move |this, frac: &f32, _, cx| {
            this.set_env_rise(
                env_id,
                fraction_to_log(
                    *frac,
                    EnvFollowerSpec::MIN_RISE_MS,
                    EnvFollowerSpec::MAX_RISE_MS,
                ),
            );
            cx.notify();
        }));
        let reset_rise: Reset = Rc::new(cx.listener(move |this, _, _, cx| {
            this.set_env_rise(env_id, 8.0);
            cx.notify();
        }));

        let fall_frac = log_to_fraction(
            env.fall_ms,
            EnvFollowerSpec::MIN_FALL_MS,
            EnvFollowerSpec::MAX_FALL_MS,
        );
        let fall_text = format_ms(env.fall_ms);
        let set_fall: FractionSet = Rc::new(cx.listener(move |this, frac: &f32, _, cx| {
            this.set_env_fall(
                env_id,
                fraction_to_log(
                    *frac,
                    EnvFollowerSpec::MIN_FALL_MS,
                    EnvFollowerSpec::MAX_FALL_MS,
                ),
            );
            cx.notify();
        }));
        let reset_fall: Reset = Rc::new(cx.listener(move |this, _, _, cx| {
            this.set_env_fall(env_id, 140.0);
            cx.notify();
        }));

        let mut sliders = div()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .child(param_slider(
                ds,
                self.tr("env.gain").into(),
                gain_text,
                gain_frac,
                set_gain,
                reset_gain,
            ))
            .child(param_slider(
                ds,
                self.tr("env.rise").into(),
                rise_text,
                rise_frac,
                set_rise,
                reset_rise,
            ))
            .child(param_slider(
                ds,
                self.tr("env.fall").into(),
                fall_text,
                fall_frac,
                set_fall,
                reset_fall,
            ));

        if let Some(route) = primary_route {
            let route_id = route.id;
            let depth_fraction = (route.depth * 0.5 + 0.5).clamp(0.0, 1.0);
            let set_depth: FractionSet = Rc::new(cx.listener(move |this, frac: &f32, _, cx| {
                this.set_lfo_route_depth(route_id, (*frac * 2.0 - 1.0).clamp(-1.0, 1.0));
                cx.notify();
            }));
            let reset_depth: Reset = Rc::new(cx.listener(move |this, _, _, cx| {
                this.set_lfo_route_depth(route_id, 0.5);
                cx.notify();
            }));
            sliders = sliders.child(param_slider(
                ds,
                self.tr("lfo.depth").into(),
                format!("{:+.0}%", route.depth * 100.0),
                depth_fraction,
                set_depth,
                reset_depth,
            ));
        }
        panel = panel.child(sliders);

        // 5. Ableton-style Map button + Quick Polarity Invert + Multimap (≡)
        let multimap_open = self.lfo_ui.multimap_open;
        let map_text = if is_mapping {
            self.tr("lfo.map_waiting").to_string()
        } else {
            self.tr("lfo.map_button").to_string()
        };
        let duck_active = primary_route.is_some_and(|r| r.depth < 0.0);

        panel = panel.child(
            div()
                .flex()
                .items_center()
                .gap_1()
                .child(
                    flat_control(ds, is_mapping, MAP_AMBER)
                        .id("env-map-btn")
                        .flex_1()
                        .h(px(26.0))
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
                                this.toggle_lfo_map_mode(env_id);
                                cx.stop_propagation();
                                cx.notify();
                            }),
                        ),
                )
                .when_some(primary_route, |row, route| {
                    let route_id = route.id;
                    let next_depth = if route.depth >= 0.0 {
                        -route.depth.abs().max(0.45)
                    } else {
                        route.depth.abs()
                    };
                    row.child(
                        flat_control(ds, duck_active, ds.accent)
                            .id("env-duck-toggle")
                            .h(px(26.0))
                            .px(px(7.0))
                            .text_size(px(10.0))
                            .text_color(rgb(if duck_active { ds.accent } else { ds.text }))
                            .child(if duck_active {
                                self.tr("env.duck_on")
                            } else {
                                self.tr("env.duck_off")
                            })
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, _, cx| {
                                    this.set_lfo_route_depth(route_id, next_depth);
                                    cx.stop_propagation();
                                    cx.notify();
                                }),
                            ),
                    )
                })
                .child(
                    flat_control(ds, multimap_open, ds.cyan)
                        .id("env-multimap-toggle")
                        .h(px(26.0))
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

        // 6. 1-click quick destination pills & mapped route inspector (shared with LFO)
        panel =
            self.append_mod_mapping_footer(panel, env_id, &routes, primary_route, is_mapping, cx);
        panel
    }

    fn render_env_scope(
        &self,
        env: &EnvFollowerSpec,
        depth: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let ds = &self.ds;
        let env_id = env.id;
        let history = self.env_ui.scopes.get(&env_id.0);

        let map_env_y = |val: f32| -> f32 {
            let sig = match env.polarity {
                LfoPolarity::Unipolar => val.clamp(0.0, 1.0),
                LfoPolarity::Bipolar => (val.clamp(0.0, 1.0) * 2.0 - 1.0).clamp(-1.0, 1.0),
            };
            let scaled = (sig * depth).clamp(-1.0, 1.0);
            match env.polarity {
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

        let mut env_pts = Vec::with_capacity(ENV_SCOPE_LEN);
        let mut peak_pts = Vec::with_capacity(ENV_SCOPE_LEN);
        let (latest_env, latest_peak) = if let Some(h) = history {
            for i in 0..ENV_SCOPE_LEN {
                let nx = i as f32 / (ENV_SCOPE_LEN - 1) as f32;
                let pk = (0.10 + h.peak[i] * 0.80).clamp(0.06, 0.94);
                peak_pts.push((nx, pk));
                env_pts.push((nx, map_env_y(if env.enabled { h.env[i] } else { 0.0 })));
            }
            (if env.enabled { h.latest_env } else { 0.0 }, h.latest_peak)
        } else {
            for i in 0..ENV_SCOPE_LEN {
                let nx = i as f32 / (ENV_SCOPE_LEN - 1) as f32;
                peak_pts.push((nx, 0.10));
                env_pts.push((nx, map_env_y(0.0)));
            }
            (0.0, 0.0)
        };

        let live_sig = match env.polarity {
            LfoPolarity::Unipolar => latest_env,
            LfoPolarity::Bipolar => (latest_env * 2.0 - 1.0).clamp(-1.0, 1.0),
        };
        let live_out = if env.enabled { live_sig * depth } else { 0.0 };
        let baseline = match env.polarity {
            LfoPolarity::Bipolar => Some(0.5),
            LfoPolarity::Unipolar => Some(if depth >= 0.0 { 0.10 } else { 0.90 }),
        };

        let header = format!(
            "{} · {} / {} · {:.0}%",
            self.env_input_label(env),
            format_ms(env.rise_ms),
            format_ms(env.fall_ms),
            latest_peak * 100.0
        );
        let model = CurveModel {
            grid_x: vec![0.25, 0.5, 0.75],
            grid_y: vec![0.25, 0.5, 0.75],
            baseline,
            curves: vec![
                CurvePath {
                    points: peak_pts,
                    color: ds.muted,
                    stroke_px: 1.0,
                    fill_alpha: 0x16,
                },
                CurvePath {
                    points: env_pts,
                    color: if env.enabled { ds.accent } else { ds.muted },
                    stroke_px: 2.0,
                    fill_alpha: if env.enabled { 0x34 } else { 0x10 },
                },
            ],
            anchors: vec![CurveAnchor {
                x: 1.0,
                y: map_env_y(latest_env),
                stem: false,
                crosshair: true,
                color: if env.enabled { ds.cyan } else { ds.muted },
            }],
            header: header.into(),
            readout: format!("{live_out:+.2}").into(),
            height_px: 78.0,
            ..Default::default()
        };

        let on_gesture: GestureHandler =
            Rc::new(cx.listener(move |this, gesture: &CurveGesture, _, cx| {
                match *gesture {
                    CurveGesture::Move { y, .. } => {
                        this.set_env_gain(env_id, fraction_to_gain(y));
                    }
                    CurveGesture::Wheel { delta, .. } => {
                        if let Some(cur) = this.timeline.modulation.env_follower(env_id) {
                            let factor = if delta > 0.0 { 1.15 } else { 1.0 / 1.15 };
                            this.set_env_fall(env_id, cur.fall_ms * factor);
                        }
                    }
                    CurveGesture::Reset => {
                        this.set_env_gain(env_id, 1.0);
                    }
                    CurveGesture::Commit => {}
                }
                cx.notify();
            }));

        interactive_curve_box(
            gpui::ElementId::from(("hay-env-scope", env_id.0 as usize)),
            ds,
            model,
            on_gesture,
        )
    }
}

fn gain_to_fraction(gain: f32) -> f32 {
    ((gain.clamp(EnvFollowerSpec::MIN_GAIN, EnvFollowerSpec::MAX_GAIN) - EnvFollowerSpec::MIN_GAIN)
        / (EnvFollowerSpec::MAX_GAIN - EnvFollowerSpec::MIN_GAIN))
        .clamp(0.0, 1.0)
}

fn fraction_to_gain(frac: f32) -> f32 {
    EnvFollowerSpec::MIN_GAIN
        + frac.clamp(0.0, 1.0) * (EnvFollowerSpec::MAX_GAIN - EnvFollowerSpec::MIN_GAIN)
}

fn log_to_fraction(val: f32, min_val: f32, max_val: f32) -> f32 {
    let lo = min_val.ln();
    let hi = max_val.ln();
    ((val.clamp(min_val, max_val).ln() - lo) / (hi - lo)).clamp(0.0, 1.0)
}

fn fraction_to_log(frac: f32, min_val: f32, max_val: f32) -> f32 {
    let lo = min_val.ln();
    let hi = max_val.ln();
    (lo + frac.clamp(0.0, 1.0) * (hi - lo)).exp()
}

fn format_ms(ms: f32) -> String {
    if ms >= 100.0 {
        format!("{ms:.0} ms")
    } else if ms >= 10.0 {
        format!("{ms:.1} ms")
    } else {
        format!("{ms:.2} ms")
    }
}
