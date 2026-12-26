//! Horizontal signal path, instrument and quick insert menu.
use super::*;

const QUICK_FX: &[(&str, &str)] = &[
    ("Filter", "hay.fx.filter"),
    ("Auto Filter", "hay.fx.lab440_auto_filter"),
    ("EQ 3-Band", "hay.fx.multiband_filter"),
    ("Compressor", "hay.fx.compressor"),
    ("Lab Drive", "hay.fx.lab_drive"),
    ("Saturator", "hay.fx.saturator"),
    ("OTT", "hay.fx.ott"),
    ("Echo", "hay.fx.echo"),
    ("Reverb", "hay.fx.reverb"),
    ("Limiter", "hay.fx.limiter"),
    ("Transient", "hay.fx.transient"),
    ("Mod", "hay.fx.modulation"),
    ("Grain Cloud", "hay.fx.grain_cloud"),
    ("Grain Harmony", "hay.fx.grain_harmony"),
    ("Grain Reverse", "hay.fx.grain_reverse"),
];
impl DawApp {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn render_horizontal_device_strip(
        &self,
        track_id: TrackId,
        active_track: Option<&elevate::musical::track::Track>,
        chain: Option<&FxChain>,
        container: Option<&FxNode>,
        nodes: &[FxNode],
        insert_target: FxTarget,
        cx: &mut Context<Self>,
    ) -> Div {
        let ds = &self.ds;
        let container_id = container.map(|n| n.id);
        let parallel_parent = container
            .filter(|n| matches!(n.kind, FxKind::ParallelChain { .. }))
            .map(|n| n.id);
        let crossover_hz = match container.map(|n| &n.kind) {
            Some(FxKind::Crossover { hz, .. }) => Some(*hz),
            _ => None,
        };

        let mut strip = div()
            .flex()
            .items_start()
            .gap(px(5.0))
            .p(px(6.0))
            .flex_shrink_0();

        // 1. Instrument summary card at the start if we are at the root of a track with an instrument
        if container_id.is_none()
            && let Some(track) = active_track
            && let Some(inst_id) = track.instrument
        {
            let inst_name = if self.is_vst_id(inst_id) {
                self.vst_name(inst_id).to_string()
            } else if self.is_sampler_id(inst_id) {
                format!(
                    "{} · {}",
                    if self.is_chop_id(inst_id) {
                        "Hay Chop"
                    } else {
                        "Hay Sampler"
                    },
                    self.sampler.name()
                )
            } else if self.is_synth_id(inst_id) {
                format!(
                    "{} · {}",
                    self.synth_family(inst_id),
                    self.synth_name(inst_id).trim_start_matches("Lab 440 · ")
                )
            } else if self.is_coopiano_id(inst_id) {
                elevate::catalog::CHOPPIN_NAME.to_string()
            } else {
                format!("Hay Piano · {}", self.instrument.active_name())
            };
            let inst_track = track.id;
            let inst_card = device_shell(ds, DeviceWidth::Mini.px(), false, true)
                .shadow(panel_shadow(ds))
                .child(
                    device_header(ds, false)
                        .child(
                            div()
                                .text_size(px(9.5))
                                .font_weight(FontWeight::BOLD)
                                .text_color(rgb(ds.accent))
                                .child("INSTRUMENT"),
                        )
                        .child(led_dot(ds.accent, 5.0, true)),
                )
                .child(
                    device_stack_body(ds)
                        .gap(px(8.0))
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(ds.text))
                                .child(inst_name),
                        )
                        .child(
                            choice_control(ds, true, ds.accent)
                                .id("fx-rack-open-instrument")
                                .h(px(22.0))
                                .px(px(8.0))
                                .justify_center()
                                .child("Open editor →")
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _, _, cx| {
                                        this.open_track_instrument(inst_track);
                                        if !this.vst_selected() {
                                            this.workspace_focus.bottom_tab = BottomTab::Instrument;
                                        }
                                        cx.stop_propagation();
                                        cx.notify();
                                    }),
                                ),
                        ),
                );
            strip = strip.child(inst_card);
            let gap = signal_separator(ds, false);
            strip = if let Some(first) = nodes.first() {
                strip.child(self.fx_drop_gap(gap, track_id, FxPlacement::Before(first.id), cx))
            } else {
                strip.child(gap)
            };
        }

        // 2. Horizontal cards for each FX or tree container
        for (index, node) in nodes.iter().enumerate() {
            if index > 0 {
                strip = strip.child(self.fx_drop_gap(
                    signal_separator(ds, parallel_parent.is_some()),
                    track_id,
                    FxPlacement::Before(node.id),
                    cx,
                ));
            }
            let band_label = crossover_hz.map(|hz| {
                if index == 0 {
                    format!("Low · < {hz} Hz")
                } else {
                    format!("High · > {hz} Hz")
                }
            });
            strip = strip.child(self.render_fx_device_card(
                track_id,
                chain,
                node,
                parallel_parent,
                band_label,
                cx,
            ));
        }

        // 3. Inline LFO / Envelope Follower card when open
        if self.lfo_ui.open {
            if !nodes.is_empty() {
                strip = strip.child(self.fx_drop_gap(
                    signal_separator(ds, false),
                    track_id,
                    FxPlacement::After(nodes.last().unwrap().id),
                    cx,
                ));
            }
            strip = strip.child(
                device_card(ds, self.modulator_card_width(), self.lfo_map_armed(), true)
                    .id("fx-rack-lfo-card")
                    .child(self.render_modulator_dock_panel(cx)),
            );
        }

        // 4. Trailing quick "+ Add FX" card (not applicable at the fixed root of a 2-band Crossover)
        if crossover_hz.is_none() {
            if !nodes.is_empty() || self.lfo_ui.open {
                let gap = signal_separator(ds, parallel_parent.is_some());
                strip = if let Some(last) = nodes.last().filter(|_| !self.lfo_ui.open) {
                    strip.child(self.fx_drop_gap(gap, track_id, FxPlacement::After(last.id), cx))
                } else {
                    strip.child(gap)
                };
            }
            strip = strip.child(self.render_fx_quick_add_card(track_id, insert_target, cx));
        }
        let viewport = div()
            .id("fx-rack-horizontal")
            .flex_1()
            .min_h_0()
            .min_w_0()
            .overflow_scroll()
            .track_scroll(&self.fx.rack_scroll)
            .on_scroll(cx.listener(|this, event: &gpui::ScrollEvent, _, cx| {
                this.scroll_fx_rack(event);
                cx.stop_propagation();
                cx.notify();
            }))
            .child(strip)
            .into_any_element();
        self.wrap_fx_rack_scrollbars(viewport, cx)
    }
    fn render_fx_quick_add_card(
        &self,
        track_id: TrackId,
        target: FxTarget,
        cx: &mut Context<Self>,
    ) -> Div {
        let ds = &self.ds;
        let can_add = track_id == MASTER_TRACK_ID || !self.tracks.is_empty();
        device_shell(ds, 198.0, false, can_add)
            .child(
                device_header(ds, false).child(
                    div()
                        .text_size(px(9.5))
                        .font_weight(FontWeight::BOLD)
                        .text_color(rgb(ds.muted))
                        .child("+ ADD EFFECT"),
                ),
            )
            .child(
                device_stack_body(ds)
                    .gap(px(6.0))
                    .child(
                        div().flex().flex_wrap().gap(px(3.0)).children(
                            QUICK_FX
                                .iter()
                                .enumerate()
                                .map(|(idx, &(label, catalog_id))| {
                                    choice_button(ds, label, false, ds.accent)
                                        .id(("quick-fx", idx))
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(move |this, _, _, cx| {
                                                if !can_add {
                                                    this.status_message =
                                                        "Create or select a track first".into();
                                                } else if let Err(e) =
                                                    this.insert_fx(target, catalog_id)
                                                {
                                                    this.status_message = e;
                                                }
                                                cx.stop_propagation();
                                                cx.notify();
                                            }),
                                        )
                                }),
                        ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(4.0))
                            .child(
                                choice_control(ds, false, ds.cyan)
                                    .id("quick-fx-container")
                                    .h(px(21.0))
                                    .justify_center()
                                    .text_color(rgb(ds.cyan))
                                    .child("+ Container (Series / ∥)")
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, _, _, cx| {
                                            if !can_add {
                                                this.status_message =
                                                    "Create or select a track first".into();
                                            } else if let Err(e) =
                                                this.execute_fx_at(target, "fx.container")
                                            {
                                                this.status_message = e;
                                            }
                                            cx.stop_propagation();
                                            cx.notify();
                                        }),
                                    ),
                            )
                            .child(
                                choice_control(ds, true, ds.accent)
                                    .id("quick-fx-palette")
                                    .h(px(22.0))
                                    .justify_center()
                                    .child("Browser / VST3 [+]")
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, _, _, cx| {
                                            if !can_add {
                                                this.status_message =
                                                    "Create or select a track first".into();
                                            } else {
                                                this.open_fx_palette(target);
                                            }
                                            cx.stop_propagation();
                                            cx.notify();
                                        }),
                                    ),
                            ),
                    ),
            )
    }
}
fn signal_separator(ds: &DesignSystem, parallel: bool) -> Div {
    div()
        .w(px(14.0))
        .h_full()
        .max_h(px(DEVICE_MAX_H))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(12.0))
        .font_weight(if parallel {
            FontWeight::BOLD
        } else {
            FontWeight::NORMAL
        })
        .text_color(rgb(if parallel { ds.cyan } else { ds.muted }))
        .child(if parallel { "∥" } else { "→" })
}
