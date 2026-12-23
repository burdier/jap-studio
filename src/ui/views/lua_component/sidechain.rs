//! Ableton-style collapsible Sidechain drawer: source track picker + trigger signal shaping.
use super::knobs::render_lua_control_knob;
use crate::ui::{
    DawApp, DesignSystem,
    components::{
        button::{badge_tag, choice_button, choice_control, led_dot},
        curve_overlay::{
            CurveAnchor, CurveGesture, CurveModel, CurvePath, GestureHandler, interactive_curve_box,
        },
        device_layout::{DEVICE_KNOB_W, SIDECHAIN_WING_W, device_knob_grid, device_wing},
    },
};
use elevate::{
    musical::{
        fx::{FxEdit, FxId, SidechainSource},
        track::{MASTER_TRACK_ID, TrackId},
    },
    scripting::audio_components::AudioControl,
};
use gpui::{Context, Div, FontWeight, IntoElement, MouseButton, div, prelude::*, px, rgb};
use std::{collections::BTreeMap, rc::Rc};

pub(super) struct SidechainDrawerCtx<'a> {
    pub track: TrackId,
    pub fx_id: FxId,
    pub current: Option<SidechainSource>,
    pub title: &'static str,
    pub is_comp: bool,
    pub parameters: Option<&'a BTreeMap<u32, f32>>,
    pub sc_controls: &'a [&'a AudioControl],
}

fn format_hz(hz: f32) -> String {
    if hz >= 1000.0 {
        format!("{:.1}k", hz / 1000.0)
    } else {
        format!("{hz:.0}")
    }
}

fn sc_band_presets(
    ds: &DesignSystem,
    track: TrackId,
    fx_id: FxId,
    hp: f32,
    lp: f32,
    sc_listen: bool,
    cx: &mut Context<DawApp>,
) -> Div {
    let focus_presets: &[(&str, f32, f32)] = &[
        ("Full Track", 20.0, 20_000.0),
        ("Kick / Sub", 20.0, 150.0),
        ("Mid / Snare", 220.0, 4_500.0),
        ("Tops / Hat", 2_200.0, 20_000.0),
    ];
    let amber = 0xf59e0b_u32;
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap_1()
        .child(
            div().flex().flex_wrap().items_center().gap_1().children(
                focus_presets
                    .iter()
                    .enumerate()
                    .map(|(i, &(label, p_hp, p_lp))| {
                        let active = (hp - p_hp).abs() < 35.0 && (lp - p_lp).abs() < 600.0;
                        choice_button(ds, label, active, ds.cyan)
                            .id(gpui::ElementId::Name(
                                format!("sc-focus-preset-{}-{i}", fx_id.0).into(),
                            ))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, _, cx| {
                                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 9, p_hp));
                                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 14, p_lp));
                                    cx.stop_propagation();
                                    cx.notify();
                                }),
                            )
                    }),
            ),
        )
        .child(
            choice_control(ds, sc_listen, amber)
                .id(("sc-listen-toggle", fx_id.0 as usize))
                .child(led_dot(
                    if sc_listen { amber } else { ds.muted },
                    5.0,
                    sc_listen,
                ))
                .child(if sc_listen { "Listen ON" } else { "Listen" })
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        let next = if sc_listen { 0.0 } else { 1.0 };
                        let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 15, next));
                        cx.stop_propagation();
                        cx.notify();
                    }),
                ),
        )
}

fn render_sc_eq_curve(
    ds: &DesignSystem,
    track: TrackId,
    fx_id: FxId,
    hp: f32,
    lp: f32,
    sc_gain: f32,
    cx: &mut Context<DawApp>,
) -> impl IntoElement + use<> {
    const MIN_F: f32 = 20.0;
    const MAX_F: f32 = 20_000.0;
    let freq_to_norm =
        |f: f32| ((f.clamp(MIN_F, MAX_F) / MIN_F).ln() / (MAX_F / MIN_F).ln()).clamp(0.0, 1.0);
    let norm_to_freq = move |x: f32| MIN_F * (MAX_F / MIN_F).powf(x.clamp(0.0, 1.0));
    let gain_offset = (sc_gain / 24.0) * 0.28;
    let points: Vec<(f32, f32)> = (0..=48)
        .map(|i| {
            let x = i as f32 / 48.0;
            let f = norm_to_freq(x);
            let hp_mag = if hp <= 22.0 {
                1.0
            } else {
                let r = f / hp;
                r / (1.0 + r * r).sqrt()
            };
            let lp_mag = if lp >= 19_500.0 {
                1.0
            } else {
                let r = f / lp;
                1.0 / (1.0 + r * r).sqrt()
            };
            let y = (0.55 + gain_offset) * hp_mag * lp_mag;
            (x, y.clamp(0.02, 0.96))
        })
        .collect();
    let hp_x = freq_to_norm(hp);
    let lp_x = freq_to_norm(lp);
    let y_mid = (0.55 + gain_offset).clamp(0.15, 0.92);
    let model = CurveModel {
        grid_x: vec![0.25, 0.5, 0.75],
        grid_y: vec![0.5],
        curves: vec![CurvePath {
            points,
            color: ds.cyan,
            stroke_px: 1.8,
            fill_alpha: 26,
        }],
        anchors: vec![
            CurveAnchor {
                x: hp_x,
                y: y_mid * 0.72,
                stem: true,
                crosshair: false,
                color: ds.cyan,
            },
            CurveAnchor {
                x: lp_x,
                y: y_mid * 0.72,
                stem: true,
                crosshair: false,
                color: 0xf59e0b,
            },
        ],
        header: "SIDECHAIN EQ".into(),
        readout: format!(
            "HP {} Hz · LP {} Hz · {:+.1} dB",
            format_hz(hp),
            format_hz(lp),
            sc_gain
        )
        .into(),
        x_labels: vec![
            "20".into(),
            "150".into(),
            "1k".into(),
            "5k".into(),
            "20k".into(),
        ],
        height_px: 52.0,
        ..Default::default()
    };
    let on_gesture: GestureHandler =
        Rc::new(cx.listener(move |this, gesture: &CurveGesture, _, cx| {
            match *gesture {
                CurveGesture::Move { x, y, .. } => {
                    let f = norm_to_freq(x);
                    if (x - hp_x).abs() <= (x - lp_x).abs() {
                        let _ = this
                            .edit_fx(track, FxEdit::Parameter(fx_id, 9, f.clamp(20.0, 12_000.0)));
                    } else {
                        let _ = this
                            .edit_fx(track, FxEdit::Parameter(fx_id, 14, f.clamp(80.0, 20_000.0)));
                    }
                    let next_gain = ((y - 0.55) / 0.28 * 24.0).clamp(-24.0, 24.0);
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 8, next_gain));
                }
                CurveGesture::Reset => {
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 8, 0.0));
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 9, 20.0));
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 14, 20_000.0));
                }
                CurveGesture::Wheel { .. } | CurveGesture::Commit => {}
            }
            cx.notify();
        }));
    interactive_curve_box(
        gpui::ElementId::Name(format!("sc-eq-curve-{}", fx_id.0).into()),
        ds,
        model,
        on_gesture,
    )
}

impl DawApp {
    pub(in crate::ui::views) fn sidechain_source_label(
        &self,
        src: Option<SidechainSource>,
    ) -> String {
        match src {
            None => "Off".to_owned(),
            Some(SidechainSource::Drums) => "Drums".to_owned(),
            Some(SidechainSource::Track(tid)) => self
                .tracks
                .iter()
                .find(|t| t.id == tid)
                .map(|t| t.name.to_string())
                .unwrap_or_else(|| format!("Track {}", tid.0)),
        }
    }

    pub(super) fn render_sidechain_drawer(
        &self,
        info: SidechainDrawerCtx<'_>,
        cx: &mut Context<Self>,
    ) -> Div {
        let ds = &self.ds;
        let amber = 0xf59e0b_u32;
        let fx_id = info.fx_id;
        let track = info.track;
        let is_comp = info.is_comp;
        let current = info.current;
        let active = current.is_some();
        let is_open = self.fx.sidechain_open.contains(&fx_id);
        let source_name = self.sidechain_source_label(current);

        let header_row = div()
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .child(
                div()
                    .id(("sc-fold-toggle", fx_id.0 as usize))
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(px(5.))
                    .cursor_pointer()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            if this.fx.sidechain_open.contains(&fx_id) {
                                this.fx.sidechain_open.remove(&fx_id);
                            } else {
                                this.fx.sidechain_open.insert(fx_id);
                            }
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .text_size(px(ds.caption()))
                            .text_color(rgb(if is_open || active { amber } else { ds.muted }))
                            .child(if is_open { "▾" } else { "▸" }),
                    )
                    .child(led_dot(if active { amber } else { ds.muted }, 5.5, active))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(ds.caption()))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(if active {
                                amber
                            } else if is_open {
                                ds.cyan
                            } else {
                                ds.text
                            }))
                            .child(if active {
                                format!("SC · {source_name}")
                            } else if is_open {
                                format!("{} · Source", info.title)
                            } else {
                                "Sidechain".to_owned()
                            }),
                    ),
            )
            .child(if active {
                choice_button(ds, "ON · Off", true, amber)
                    .id(("sc-power-off", fx_id.0 as usize))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            let _ = this.edit_fx(track, FxEdit::Sidechain(fx_id, None));
                            if is_comp {
                                let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 15, 0.0));
                            }
                            this.fx.sidechain_open.remove(&fx_id);
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    )
            } else {
                choice_button(
                    ds,
                    if is_open { "Hide" } else { "Activate" },
                    is_open,
                    ds.cyan,
                )
                .id(("sc-enable-btn", fx_id.0 as usize))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        if this.fx.sidechain_open.contains(&fx_id) {
                            this.fx.sidechain_open.remove(&fx_id);
                        } else {
                            this.fx.sidechain_open.insert(fx_id);
                        }
                        cx.stop_propagation();
                        cx.notify();
                    }),
                )
            });

        let border_col = if active {
            amber
        } else if is_open {
            ds.cyan
        } else {
            ds.frame_border()
        };
        if !is_open {
            return div()
                .w_full()
                .px(px(5.))
                .py(px(2.5))
                .rounded(px(ds.radius_sm))
                .bg(rgb(ds.panel))
                .border_1()
                .border_color(rgb(border_col))
                .child(header_row);
        }
        let mut card = device_wing(ds, SIDECHAIN_WING_W - 12.0, border_col).child(header_row);

        // Step 1: Audio From Track Picker
        let mut source_pills = vec![(String::from("Drums"), SidechainSource::Drums)];
        for candidate in &self.tracks {
            if candidate.id != track && track != MASTER_TRACK_ID {
                source_pills.push((
                    candidate.name.to_string(),
                    SidechainSource::Track(candidate.id),
                ));
            }
        }
        card = card.child(
            div()
                .flex()
                .flex_col()
                .gap(px(4.))
                .pt(px(2.))
                .border_t_1()
                .border_color(rgb(ds.frame_border()))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_size(px(ds.caption()))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(if active { ds.muted } else { ds.cyan }))
                                .child(if active {
                                    "1. Audio From:"
                                } else {
                                    "1. Audio From — Select track:"
                                }),
                        )
                        .when(!active, |r| r.child(badge_tag(ds, "Waiting", ds.cyan))),
                )
                .child(div().flex().flex_wrap().gap(px(3.)).children(
                    source_pills.into_iter().enumerate().map(|(i, (lbl, src))| {
                        let selected = current == Some(src);
                        choice_button(ds, lbl, selected, amber)
                            .id(gpui::ElementId::Name(
                                format!("sc-track-pick-{}-{i}", fx_id.0).into(),
                            ))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, _, cx| {
                                    if let Err(e) =
                                        this.edit_fx(track, FxEdit::Sidechain(fx_id, Some(src)))
                                    {
                                        this.status_message = e;
                                    }
                                    this.fx.sidechain_open.insert(fx_id);
                                    cx.stop_propagation();
                                    cx.notify();
                                }),
                            )
                    }),
                )),
        );

        // Step 2: Sidechain Signal Parameters for the chosen track
        if !active {
            return card;
        }
        if info.is_comp
            && let Some(params) = info.parameters
        {
            let sc_gain = params.get(&8).copied().unwrap_or(0.0);
            let sc_hp = params.get(&9).copied().unwrap_or(20.0);
            let sc_lp = params.get(&14).copied().unwrap_or(20_000.0);
            let sc_listen = params.get(&15).copied().unwrap_or(0.0) >= 0.5;
            card = card
                .child(
                    div()
                        .pt(px(3.))
                        .border_t_1()
                        .border_color(rgb(ds.frame_border()))
                        .text_size(px(ds.caption()))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(amber))
                        .child(format!("2. Sidechain EQ ({source_name}):")),
                )
                .child(sc_band_presets(
                    ds, track, fx_id, sc_hp, sc_lp, sc_listen, cx,
                ))
                .child(render_sc_eq_curve(
                    ds, track, fx_id, sc_hp, sc_lp, sc_gain, cx,
                ));
        } else if !info.sc_controls.is_empty() {
            card = card.child(
                div()
                    .pt(px(3.))
                    .border_t_1()
                    .border_color(rgb(ds.frame_border()))
                    .text_size(px(ds.caption()))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(amber))
                    .child(format!("2. Sidechain Filter ({source_name}):")),
            );
        }

        if !info.sc_controls.is_empty()
            && let Some(params) = info.parameters
        {
            let sc_knobs: Vec<_> = info
                .sc_controls
                .iter()
                .filter(|c| c.choices.is_empty())
                .map(|c| {
                    let val = params.get(&c.id).copied().unwrap_or(c.default);
                    render_lua_control_knob(
                        self,
                        ds,
                        track,
                        fx_id,
                        if is_comp {
                            "hay.fx.compressor"
                        } else {
                            "hay.fx.transient"
                        },
                        c,
                        val,
                        DEVICE_KNOB_W,
                        cx,
                    )
                })
                .collect();
            if !sc_knobs.is_empty() {
                card = card.child(device_knob_grid().children(sc_knobs));
            }
        }

        card
    }
}
