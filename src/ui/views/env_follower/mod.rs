//! **Hay Env Follower** Ableton-compact `308 px` visual module (`device_layout`):
//! `24 px` header with instance stepper, live `68 px` peak + envelope scope, 1-line Audio From bar,
//! Gain / Rise / Fall / Depth `fx_knob`s + inline `Map` / `Duck` / `≡ N`, and collapsible routes wing.
mod scope;
use self::scope::{
    format_ms, fraction_to_gain, fraction_to_log, gain_to_fraction, log_to_fraction,
};
use crate::ui::{
    DawApp,
    components::{
        button::{choice_button, choice_control, toggle_badge},
        device_layout::{
            ChoiceStepperConfig, DEVICE_KNOB_D, DEVICE_KNOB_W, StepCallback, choice_stepper,
            device_header, device_mode_row, device_scroll_body, device_split_body,
            device_stack_body,
        },
        fx_knob::{FxKnobConfig, fx_knob},
        slider::{FractionSet, Reset},
    },
};
use elevate::musical::{
    env_follower::{EnvFollowerSpec, EnvInputSource},
    modulation::LfoPolarity,
};
use gpui::{Context, ElementId, FontWeight, MouseButton, div, prelude::*, px, rgb, rgba};
use std::rc::Rc;

const MAP_AMBER: u32 = 0xf59e0b;

impl DawApp {
    /// Main **Hay Env Follower** visual panel inside Track FX rack (`308 px` compact module).
    pub(super) fn render_env_follower_panel(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let ds = &self.ds;
        let envs = &self.timeline.modulation.env_followers;
        let active_id = self.active_env_follower_id();
        let active_idx = active_id.and_then(|id| envs.iter().position(|e| e.id == id));
        let active_env = active_idx.and_then(|i| envs.get(i));

        // 1. Canonical 24px device_header: [〜 LFO | ∿ Env] + instance stepper + [+] + [ON] + [×]
        let mut left_hdr = div()
            .flex()
            .items_center()
            .gap(px(3.0))
            .min_w_0()
            .child(self.render_mod_type_switcher(cx));

        if let Some((idx, env)) = active_idx.zip(active_env) {
            let routes_n = self
                .timeline
                .modulation
                .routes
                .iter()
                .filter(|r| r.source == env.id && r.enabled)
                .count();
            let chip_label = if routes_n > 0 {
                format!("{} ({routes_n})", env.name)
            } else {
                env.name.clone()
            };
            if envs.len() > 1 {
                let count = envs.len();
                let prev_id = envs[(idx + count - 1) % count].id;
                let next_id = envs[(idx + 1) % count].id;
                let on_prev: StepCallback = Rc::new(cx.listener(move |this, _, _, cx| {
                    this.select_env_follower(prev_id);
                    cx.stop_propagation();
                    cx.notify();
                }));
                let on_next: StepCallback = Rc::new(cx.listener(move |this, _, _, cx| {
                    this.select_env_follower(next_id);
                    cx.stop_propagation();
                    cx.notify();
                }));
                left_hdr = left_hdr.child(choice_stepper(
                    ds,
                    ChoiceStepperConfig {
                        id: ElementId::from("env-inst-step"),
                        prefix: None,
                        value: chip_label.into(),
                        tooltip: Some("Switch Env instance (L-click next / R-click prev)".into()),
                        active: env.enabled,
                        accent: ds.accent,
                        max_val_w: 72.0,
                    },
                    on_prev,
                    on_next.clone(),
                    on_next,
                ));
            } else {
                left_hdr = left_hdr.child(choice_button(ds, chip_label, env.enabled, ds.accent));
            }
        }

        left_hdr = left_hdr.child(
            toggle_badge(ds, "+", false, ds.accent)
                .id("env-add-new")
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        let _ = this.create_new_env_follower();
                        cx.stop_propagation();
                        cx.notify();
                    }),
                ),
        );

        let mut right_hdr = div().flex().items_center().gap(px(3.0)).flex_shrink_0();
        if let Some(env) = active_env {
            let id = env.id;
            let enabled = env.enabled;
            right_hdr = right_hdr
                .child(
                    toggle_badge(ds, if enabled { "ON" } else { "OFF" }, enabled, ds.accent)
                        .id("env-power")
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
                    toggle_badge(ds, "×", false, ds.danger)
                        .id("env-delete")
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                this.delete_env_follower(id);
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
            .id("hay-env-panel")
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_hidden()
            .flex()
            .flex_col()
            .justify_start()
            .bg(rgb(ds.panel_dark))
            .child(header);

        let Some(env) = active_env.cloned() else {
            return root.child(
                device_scroll_body(ElementId::from("hay-env-body")).child(
                    device_stack_body(ds).child(
                        div()
                            .p(px(6.0))
                            .rounded(px(ds.radius_sm))
                            .bg(rgb(ds.panel))
                            .border_1()
                            .border_color(rgb(ds.frame_border()))
                            .text_xs()
                            .text_color(rgb(ds.muted))
                            .child(self.tr("env.empty_hint")),
                    ),
                ),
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

        // 2. Compact 1-line Audio From & polarity bar
        let is_self = matches!(env.input, EnvInputSource::SelfTrack);
        let is_drums = matches!(env.input, EnvInputSource::Drums);
        let is_ext_track = matches!(env.input, EnvInputSource::Track(_));
        let is_bipolar = env.polarity == LfoPolarity::Bipolar;
        let ext_label: String = match env.input {
            EnvInputSource::Track(tid) => self
                .tracks
                .iter()
                .find(|t| t.id == tid)
                .map(|t| t.name.chars().take(12).collect())
                .unwrap_or_else(|| format!("T{}", tid.0)),
            _ => self.tr("env.input.track_btn").to_string(),
        };

        let source_strip = device_mode_row(ds)
            .justify_between()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(2.0))
                    .child(
                        choice_button(ds, self.tr("env.input.self"), is_self, ds.cyan)
                            .id("env-src-self")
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
                        choice_button(ds, self.tr("env.input.drums"), is_drums, ds.cyan)
                            .id("env-src-drums")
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
                            choice_button(ds, format!("▸ {ext_label}"), is_ext_track, ds.cyan)
                                .id("env-src-track-cycle")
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
                choice_button(
                    ds,
                    if is_bipolar { "±Bip" } else { "+Uni" },
                    is_bipolar,
                    ds.accent,
                )
                .id("env-polarity-toggle")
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
            );

        // 3. Rotary knobs row: Gain, Rise, Fall, Depth + compact Map / Duck / ≡ N cluster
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

        let knob_cell = |slot: &'static str,
                         label: String,
                         val_text: String,
                         frac: f32,
                         bipolar: bool,
                         color: u32,
                         on_set: FractionSet,
                         on_reset: Reset| {
            fx_knob(
                ds,
                FxKnobConfig {
                    id: ElementId::from((slot, env_id.0 as usize)),
                    label: label.into(),
                    value_text: val_text,
                    fraction: frac,
                    bipolar,
                    color,
                    width: DEVICE_KNOB_W,
                    diameter: DEVICE_KNOB_D,
                    map_armed: false,
                    mods: &[],
                },
                on_set,
                on_reset,
            )
        };

        let mut knobs = div()
            .flex()
            .items_start()
            .gap(px(3.0))
            .child(knob_cell(
                "env-gain-knob",
                self.tr("env.gain").to_string(),
                gain_text,
                gain_frac,
                false,
                ds.accent,
                set_gain,
                reset_gain,
            ))
            .child(knob_cell(
                "env-rise-knob",
                self.tr("env.rise").to_string(),
                rise_text,
                rise_frac,
                false,
                ds.cyan,
                set_rise,
                reset_rise,
            ))
            .child(knob_cell(
                "env-fall-knob",
                self.tr("env.fall").to_string(),
                fall_text,
                fall_frac,
                false,
                ds.cyan,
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
            knobs = knobs.child(knob_cell(
                "env-depth-knob",
                self.tr("lfo.depth").to_string(),
                format!("{:+.0}%", route.depth * 100.0),
                depth_fraction,
                true,
                ds.accent,
                set_depth,
                reset_depth,
            ));
        }

        let multimap_open = self.lfo_ui.multimap_open;
        let map_text = if is_mapping {
            "Click…"
        } else {
            self.tr("lfo.map_button")
        };
        let duck_active = primary_route.is_some_and(|r| r.depth < 0.0);

        let mut sub_row = div().flex().items_center().gap(px(2.5));
        if let Some(route) = primary_route {
            let route_id = route.id;
            let next_depth = if route.depth >= 0.0 {
                -route.depth.abs().max(0.45)
            } else {
                route.depth.abs()
            };
            sub_row = sub_row.child(
                choice_button(ds, "Duck", duck_active, ds.accent)
                    .id("env-duck-toggle")
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.set_lfo_route_depth(route_id, next_depth);
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            );
        }
        sub_row = sub_row.child(
            choice_control(ds, multimap_open, ds.cyan)
                .id("env-multimap-toggle")
                .flex_1()
                .h(px(19.0))
                .justify_center()
                .child(format!("≡ {}", routes.len()))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        this.lfo_ui.multimap_open = !this.lfo_ui.multimap_open;
                        cx.stop_propagation();
                        cx.notify();
                    }),
                ),
        );

        let map_cluster = div()
            .flex_1()
            .min_w(px(74.0))
            .flex()
            .flex_col()
            .justify_start()
            .gap(px(3.0))
            .child(
                choice_control(ds, is_mapping, MAP_AMBER)
                    .id("env-map-btn")
                    .w_full()
                    .h(px(21.0))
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
                            this.toggle_lfo_map_mode(env_id);
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            )
            .child(sub_row);

        let bottom_controls = div()
            .w_full()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(4.0))
            .child(knobs)
            .child(map_cluster);

        let mut main_stack = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .justify_start()
            .gap(px(4.0))
            .child(self.render_env_scope(&env, visual_depth, cx))
            .child(source_strip)
            .child(bottom_controls);

        if let Some(pill) = self.render_mod_compact_route_pill(env_id, &routes, primary_route, cx) {
            main_stack = main_stack.child(pill);
        }

        let body = if let Some(wing) = self.render_mod_routes_wing(env_id, &routes, is_mapping, cx)
        {
            device_split_body(ds).child(main_stack).child(wing)
        } else {
            device_stack_body(ds).child(main_stack)
        };
        root.child(device_scroll_body(ElementId::from("hay-env-body")).child(body))
    }
}
