//! Módulo visual **Hay LFO** inspirado en Ableton Live LFO:
//! gráfica en vivo, 6 formas, Sync/Hz, Depth/Phase y mapeo gráfico en 1 clic (`Map` + `≡`).
use crate::ui::{
    DawApp,
    components::{
        button::{flat_control, led_dot},
        curve_overlay::{
            CurveAnchor, CurveGesture, CurveModel, CurvePath, GestureHandler, interactive_curve_box,
        },
        slider::{FractionSet, Reset, param_slider},
    },
};
use elevate::musical::modulation::{LfoDivision, LfoPolarity, LfoRate, LfoShape, LfoSpec};
use gpui::{Context, Div, FontWeight, MouseButton, div, prelude::*, px, rgb, rgba};
use std::rc::Rc;

const MAP_AMBER: u32 = 0xf59e0b;

impl DawApp {
    /// Barra compacta siempre visible en Track FX para abrir/alternar **Hay LFO** en 1 clic.
    pub(super) fn render_lfo_toggle_bar(&self, cx: &mut Context<Self>) -> Div {
        let ds = &self.ds;
        let open = self.lfo_ui.open;
        let armed = self.lfo_map_armed();
        let total_lfos = self.timeline.modulation.lfos.len();
        let track_routes = self
            .tracks
            .get(self.cursor_row)
            .map(|t| self.track_lfo_count(t.id))
            .unwrap_or(0);
        let accent = if armed { MAP_AMBER } else { ds.cyan };
        let badge = if armed {
            self.tr("lfo.map_armed_short").to_string()
        } else if track_routes > 0 {
            format!("{track_routes}·ON")
        } else if total_lfos > 0 {
            format!("{total_lfos}")
        } else {
            "+".to_string()
        };

        div()
            .px_2()
            .py(px(4.0))
            .border_t_1()
            .border_color(rgb(ds.frame_border()))
            .bg(rgb(ds.panel_dark))
            .flex()
            .items_center()
            .justify_between()
            .gap_1()
            .child(
                flat_control(ds, open || armed, accent)
                    .id("fx-lfo-toggle")
                    .flex_1()
                    .h(px(22.0))
                    .px(px(8.0))
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(led_dot(
                                if track_routes > 0 || armed {
                                    accent
                                } else {
                                    ds.muted
                                },
                                6.0,
                                track_routes > 0 || open || armed,
                            ))
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(if open || armed { accent } else { ds.text }))
                                    .child(self.tr("lfo.title")),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(10.0))
                            .font_family("monospace")
                            .text_color(rgb(if track_routes > 0 || armed {
                                accent
                            } else {
                                ds.muted
                            }))
                            .child(badge),
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.toggle_lfo_panel();
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            )
    }

    /// Panel visual principal **Hay LFO** (estilo Ableton Live LFO).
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

        // 1. Fila selector de LFOs (LFO 1, LFO 2, +, Cerrar)
        let mut tab_row = div()
            .flex()
            .items_center()
            .justify_between()
            .gap_1()
            .flex_wrap();
        let mut chips = div().flex().items_center().gap_1().flex_wrap();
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

        // 2. Osciloscopio en vivo (gráfica Ableton-style con punto luminoso animado)
        panel = panel.child(self.render_lfo_scope(&lfo, visual_depth, cx));

        // 3. Selector de 6 formas + toggles Sync/Hz y Bipolar/Unipolar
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

        panel = panel.child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_1()
                .flex_wrap()
                .child(div().flex().items_center().gap(px(2.0)).children(
                    LfoShape::ALL.into_iter().map(|shape| {
                        let active = lfo.shape == shape;
                        flat_control(ds, active, ds.cyan)
                            .id(("lfo-shape", shape as usize))
                            .h(px(22.0))
                            .px(px(6.0))
                            .text_xs()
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
                        .gap(px(3.0))
                        .child(
                            flat_control(ds, is_sync, ds.cyan)
                                .id("lfo-mode-sync")
                                .h(px(22.0))
                                .px(px(6.0))
                                .text_size(px(10.0))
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
                                        this.set_lfo_polarity(lfo_id, next);
                                        cx.stop_propagation();
                                        cx.notify();
                                    }),
                                ),
                        ),
                ),
        );

        // 4. Sliders continuos: Rate, Depth (si hay ruta) y Phase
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

        let mut sliders = div().flex().flex_wrap().gap_2().child(param_slider(
            ds,
            self.tr("lfo.rate").into(),
            rate_readout,
            rate_fraction,
            set_rate,
            reset_rate,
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
            sliders = sliders.child(param_slider(
                ds,
                self.tr("lfo.depth").into(),
                format!("{:+.0}%", route.depth * 100.0),
                depth_frac,
                set_depth,
                reset_depth,
            ));
        }

        sliders = sliders.child(param_slider(
            ds,
            self.tr("lfo.phase").into(),
            format!("{phase_deg}°"),
            phase_fraction,
            set_phase,
            reset_phase,
        ));
        panel = panel.child(sliders);

        // 5. Botón Map estilo Ableton + Multimap (≡) + Destino principal
        let multimap_open = self.lfo_ui.multimap_open;
        let primary_label = primary_route
            .map(|r| self.lfo_param_display_name(r.track, r.param))
            .unwrap_or_else(|| self.tr("lfo.unmapped").to_string());
        let map_text = if is_mapping {
            self.tr("lfo.map_waiting").to_string()
        } else {
            self.tr("lfo.map_button").to_string()
        };

        panel = panel.child(
            div()
                .flex()
                .items_center()
                .gap_1()
                .child(
                    flat_control(ds, is_mapping, MAP_AMBER)
                        .id("lfo-map-btn")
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
                                this.toggle_lfo_map_mode(lfo_id);
                                cx.stop_propagation();
                                cx.notify();
                            }),
                        ),
                )
                .child(
                    flat_control(ds, multimap_open, ds.cyan)
                        .id("lfo-multimap-toggle")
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

        // 6. Píldoras de mapeo en 1 clic (aparecen cuando `Map` está armado o si no hay destinos aún)
        if is_mapping || routes.is_empty() {
            let quick = self.lfo_quick_targets_for_selected_track();
            let last_vst = self.last_touched_vst_target();
            let mut pills = div().flex().flex_wrap().items_center().gap_1();
            for (idx, (t_id, param, label)) in quick.into_iter().enumerate() {
                pills = pills.child(
                    flat_control(ds, false, MAP_AMBER)
                        .id(("lfo-quick-map", idx))
                        .px(px(6.0))
                        .py(px(2.0))
                        .text_size(px(10.0))
                        .text_color(rgb(ds.text))
                        .child(format!("+ {label}"))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                this.map_lfo_target(lfo_id, t_id, param);
                                cx.stop_propagation();
                                cx.notify();
                            }),
                        ),
                );
            }
            if let Some((_, vst_label)) = last_vst {
                pills = pills.child(
                    flat_control(ds, false, ds.cyan)
                        .id("lfo-quick-map-vst")
                        .px(px(6.0))
                        .py(px(2.0))
                        .text_size(px(10.0))
                        .text_color(rgb(ds.cyan))
                        .child(format!("+ VST3: {vst_label}"))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                this.map_lfo_last_touched_vst(lfo_id);
                                cx.stop_propagation();
                                cx.notify();
                            }),
                        ),
                );
            }
            panel = panel.child(
                div()
                    .p(px(6.0))
                    .rounded(px(ds.radius_sm))
                    .bg(rgb(ds.panel))
                    .border_1()
                    .border_color(rgb(if is_mapping {
                        MAP_AMBER
                    } else {
                        ds.frame_border()
                    }))
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .text_size(px(10.0))
                            .text_color(rgb(if is_mapping { MAP_AMBER } else { ds.muted }))
                            .child(self.tr("lfo.quick_targets_hint")),
                    )
                    .child(pills),
            );
        }

        // 7. Resumen del destino principal (compacto) o lista completa Multimap (`≡`)
        if !routes.is_empty() {
            if multimap_open || routes.len() > 1 {
                let mut list = div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .p(px(6.0))
                    .rounded(px(ds.radius_sm))
                    .bg(rgb(ds.panel))
                    .border_1()
                    .border_color(rgb(ds.frame_border()));
                for route in routes {
                    let route_id = route.id;
                    let depth = route.depth;
                    let route_on = route.enabled;
                    let name = self.lfo_param_display_name(route.track, route.param);
                    list = list.child(
                        div()
                            .id(("lfo-route-row", route_id as usize))
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_1()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    .flex_1()
                                    .min_w_0()
                                    .cursor_pointer()
                                    .child(led_dot(
                                        if route_on { ds.cyan } else { ds.muted },
                                        5.5,
                                        route_on,
                                    ))
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .truncate()
                                            .text_size(px(10.0))
                                            .text_color(rgb(if route_on {
                                                ds.text
                                            } else {
                                                ds.muted
                                            }))
                                            .child(name),
                                    )
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, _, _, cx| {
                                            this.toggle_lfo_route_enabled(route_id);
                                            cx.stop_propagation();
                                            cx.notify();
                                        }),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(2.0))
                                    .child(
                                        flat_control(ds, false, ds.accent)
                                            .id(("lfo-r-dec", route_id as usize))
                                            .px(px(4.0))
                                            .text_size(px(10.0))
                                            .child("−")
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(move |this, _, _, cx| {
                                                    this.set_lfo_route_depth(route_id, depth - 0.1);
                                                    cx.stop_propagation();
                                                    cx.notify();
                                                }),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .w(px(36.0))
                                            .text_center()
                                            .font_family("monospace")
                                            .text_size(px(10.0))
                                            .text_color(rgb(ds.cyan))
                                            .child(format!("{:+.0}%", depth * 100.0)),
                                    )
                                    .child(
                                        flat_control(ds, false, ds.accent)
                                            .id(("lfo-r-inc", route_id as usize))
                                            .px(px(4.0))
                                            .text_size(px(10.0))
                                            .child("+")
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(move |this, _, _, cx| {
                                                    this.set_lfo_route_depth(route_id, depth + 0.1);
                                                    cx.stop_propagation();
                                                    cx.notify();
                                                }),
                                            ),
                                    )
                                    .child(
                                        flat_control(ds, false, ds.cyan)
                                            .id(("lfo-r-inv", route_id as usize))
                                            .px(px(4.0))
                                            .text_size(px(10.0))
                                            .child("±")
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(move |this, _, _, cx| {
                                                    this.set_lfo_route_depth(route_id, -depth);
                                                    cx.stop_propagation();
                                                    cx.notify();
                                                }),
                                            ),
                                    )
                                    .child(
                                        flat_control(ds, false, ds.danger)
                                            .id(("lfo-r-del", route_id as usize))
                                            .px(px(4.0))
                                            .text_size(px(10.0))
                                            .text_color(rgb(ds.muted))
                                            .child("×")
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(move |this, _, _, cx| {
                                                    this.remove_lfo_route(route_id);
                                                    cx.stop_propagation();
                                                    cx.notify();
                                                }),
                                            ),
                                    ),
                            ),
                    );
                }
                panel = panel.child(list);
            } else if let Some(route) = primary_route {
                let route_id = route.id;
                panel = panel.child(
                    div()
                        .px(px(6.0))
                        .py(px(4.0))
                        .rounded(px(ds.radius_sm))
                        .bg(rgb(ds.panel))
                        .border_1()
                        .border_color(rgb(ds.frame_border()))
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_1()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_size(px(10.0))
                                .text_color(rgb(ds.cyan))
                                .child(format!("→ {primary_label}")),
                        )
                        .child(
                            flat_control(ds, false, ds.danger)
                                .id("lfo-primary-unmap")
                                .px(px(5.0))
                                .text_size(px(10.0))
                                .text_color(rgb(ds.muted))
                                .child("×")
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _, _, cx| {
                                        this.remove_lfo_route(route_id);
                                        cx.stop_propagation();
                                        cx.notify();
                                    }),
                                ),
                        ),
                );
            }
        }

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

        // Mapea una señal LFO [-1..1] o [0..1] * depth al eje vertical [0.08..0.92].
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
