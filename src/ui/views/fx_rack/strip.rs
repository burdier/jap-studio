//! Horizontal signal path, instrument and quick insert menu.
use super::*;

const QUICK_FX: &[(&str, &str)] = &[
    ("Filter", "hay.fx.filter"),
    ("EQ 3-Band", "hay.fx.multiband_filter"),
    ("Compressor", "hay.fx.compressor"),
    ("Saturator", "hay.fx.saturator"),
    ("OTT", "hay.fx.ott"),
    ("Echo", "hay.fx.echo"),
    ("Reverb", "hay.fx.reverb"),
    ("Limiter", "hay.fx.limiter"),
    ("Transient", "hay.fx.transient"),
    ("Mod", "hay.fx.modulation"),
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
    ) -> gpui::Stateful<Div> {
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
            .id("fx-rack-horizontal")
            .flex_1()
            .min_h_0()
            .min_w_0()
            .overflow_x_scroll()
            .p(px(8.0))
            .flex()
            .items_stretch()
            .gap(px(6.0));

        // 1. Instrument summary card at the start if we are at the root of a track with an instrument
        if container_id.is_none()
            && let Some(track) = active_track
            && let Some(inst_id) = track.instrument
        {
            let inst_name = if self.is_vst_id(inst_id) {
                self.vst_name(inst_id).to_string()
            } else if self.is_sampler_id(inst_id) {
                format!("Hay Sampler · {}", self.sampler.name())
            } else if self.is_synth_id(inst_id) {
                format!("Hay Synth · {}", self.synth_name(inst_id))
            } else {
                format!("Hay Piano · {}", self.instrument.active_name())
            };
            let inst_track = track.id;
            let inst_card = div()
                .w(px(195.0))
                .h_full()
                .flex_shrink_0()
                .flex()
                .flex_col()
                .justify_between()
                .overflow_hidden()
                .rounded(px(ds.radius_md))
                .bg(machined_fill(ds, ds.panel))
                .border_1()
                .border_color(rgb(ds.module_border()))
                .shadow(panel_shadow(ds))
                .child(
                    div()
                        .h(px(26.0))
                        .px(px(8.0))
                        .flex()
                        .items_center()
                        .justify_between()
                        .bg(rgb(ds.panel_dark))
                        .border_b_1()
                        .border_color(rgb(ds.module_border()))
                        .child(
                            div()
                                .text_size(px(10.0))
                                .font_weight(FontWeight::BOLD)
                                .text_color(rgb(ds.accent))
                                .child("INSTRUMENT"),
                        )
                        .child(led_dot(ds.accent, 5.0, true)),
                )
                .child(
                    div()
                        .flex_1()
                        .p(px(10.0))
                        .flex()
                        .flex_col()
                        .justify_between()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(ds.text))
                                .child(inst_name),
                        )
                        .child(
                            flat_control(ds, true, ds.accent)
                                .id("fx-rack-open-instrument")
                                .h(px(24.0))
                                .px(px(8.0))
                                .justify_center()
                                .rounded(px(ds.radius_sm))
                                .text_size(px(10.5))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(ds.text))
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
            strip = strip.child(inst_card).child(signal_separator(ds, false));
        }

        // 2. Horizontal cards for each FX or tree container
        for (index, node) in nodes.iter().enumerate() {
            if index > 0 {
                strip = strip.child(signal_separator(ds, parallel_parent.is_some()));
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
                nodes,
                index,
                node,
                parallel_parent,
                band_label,
                cx,
            ));
        }

        // 3. Inline LFO card when open
        if self.lfo_ui.open {
            if !nodes.is_empty() {
                strip = strip.child(signal_separator(ds, false));
            }
            strip = strip.child(
                device_card(ds, true, true)
                    .w(px(540.0))
                    .id("fx-rack-lfo-card")
                    .overflow_y_scroll()
                    .child(self.render_modulator_dock_panel(cx)),
            );
        }

        // 4. Trailing quick "+ Add FX" card (not applicable at the fixed root of a 2-band Crossover)
        if crossover_hz.is_none() {
            if !nodes.is_empty() || self.lfo_ui.open {
                strip = strip.child(signal_separator(ds, parallel_parent.is_some()));
            }
            strip = strip.child(self.render_fx_quick_add_card(track_id, insert_target, cx));
        }
        strip
    }
    fn render_fx_quick_add_card(
        &self,
        track_id: TrackId,
        target: FxTarget,
        cx: &mut Context<Self>,
    ) -> Div {
        let ds = &self.ds;
        let can_add = track_id == MASTER_TRACK_ID || !self.tracks.is_empty();
        div()
            .w(px(228.0))
            .h_full()
            .flex_shrink_0()
            .flex()
            .flex_col()
            .justify_between()
            .p(px(10.0))
            .rounded(px(ds.radius_md))
            .bg(rgb(ds.panel))
            .border_1()
            .border_color(rgb(ds.module_border()))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .text_size(px(10.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(ds.muted))
                            .child("+ ADD EFFECT"),
                    )
                    .child(
                        div().flex().flex_wrap().gap(px(4.0)).children(
                            QUICK_FX
                                .iter()
                                .enumerate()
                                .map(|(idx, &(label, catalog_id))| {
                                    flat_control(ds, false, ds.accent)
                                        .id(("quick-fx", idx))
                                        .h(px(22.0))
                                        .px(px(7.0))
                                        .rounded(px(ds.radius_sm))
                                        .text_size(px(10.0))
                                        .text_color(rgb(if can_add { ds.text } else { ds.muted }))
                                        .child(label)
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
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(5.0))
                    .child(
                        flat_control(ds, false, ds.cyan)
                            .id("quick-fx-container")
                            .h(px(24.0))
                            .px(px(8.0))
                            .justify_center()
                            .rounded(px(ds.radius_sm))
                            .text_size(px(10.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(ds.cyan))
                            .child("+ Container (Series / Parallel)")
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
                        flat_control(ds, true, ds.accent)
                            .id("quick-fx-palette")
                            .h(px(26.0))
                            .px(px(8.0))
                            .justify_center()
                            .rounded(px(ds.radius_sm))
                            .text_size(px(10.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(ds.text))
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
            )
    }
}
fn signal_separator(ds: &DesignSystem, parallel: bool) -> Div {
    div()
        .w(px(14.0))
        .h_full()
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
