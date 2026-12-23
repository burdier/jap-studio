//! Per-clip processing panels. DSP and edits live in the existing controllers.
use super::*;
impl DawApp {
    pub(super) fn sample_mpc_chop(
        &self,
        c: &AudioClip,
        range_start: usize,
        range_end: usize,
        cx: &mut Context<Self>,
    ) -> Div {
        let ds = &self.ds;
        let mpc = &self.pattern_editor.mpc;
        let slices = mpc.chop_slices;
        let by_transients = mpc.chop_transients;
        let choke = mpc.chop_choke;
        let source = c
            .original_file()
            .source_path
            .as_ref()
            .or(c.file.source_path.as_ref())
            .and_then(|p| p.to_str())
            .map(str::to_owned);
        let clip_name = c.name.clone();
        let file = c.file.clone();

        let count_row = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_1()
            .child(
                div()
                    .text_xs()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(rgb(ds.orange))
                    .mr(px(4.))
                    .child("MPC CHOP"),
            )
            .children([4usize, 8, 16].into_iter().map(|n| {
                let active = slices == n;
                flat_control(ds, active, ds.orange)
                    .id(("sample-chop-count", n))
                    .h(px(22.))
                    .px(px(8.))
                    .rounded(px(4.))
                    .font_family("monospace")
                    .text_size(px(10.5))
                    .text_color(rgb(if active { ds.text } else { ds.muted }))
                    .child(format!("{n} pads"))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.pattern_editor.mpc.chop_slices = n;
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    )
            }))
            .child(div().w(px(1.)).h(px(14.)).mx(px(3.)).bg(rgb(ds.border)))
            .child(
                flat_control(ds, by_transients, ds.cyan)
                    .id("sample-chop-transients")
                    .h(px(22.))
                    .px(px(8.))
                    .rounded(px(4.))
                    .text_size(px(10.5))
                    .text_color(rgb(if by_transients { ds.text } else { ds.muted }))
                    .child("By transients")
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.pattern_editor.mpc.chop_transients = true;
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            )
            .child(
                flat_control(ds, !by_transients, ds.cyan)
                    .id("sample-chop-equal")
                    .h(px(22.))
                    .px(px(8.))
                    .rounded(px(4.))
                    .text_size(px(10.5))
                    .text_color(rgb(if !by_transients { ds.text } else { ds.muted }))
                    .child("Equal grid")
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.pattern_editor.mpc.chop_transients = false;
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            )
            .child(
                flat_control(ds, choke, ds.warning)
                    .id("sample-chop-choke")
                    .h(px(22.))
                    .px(px(8.))
                    .rounded(px(4.))
                    .text_size(px(10.5))
                    .text_color(rgb(if choke { ds.text } else { ds.muted }))
                    .tooltip(|window, cx| {
                        Tooltip::new("Mutual choke (Group 1): each slice cuts the previous one")
                            .build(window, cx)
                    })
                    .child(if choke { "Choke G1: ON" } else { "Choke: OFF" })
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.pattern_editor.mpc.chop_choke =
                                !this.pattern_editor.mpc.chop_choke;
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            );

        let send_row = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .child({
                let src = source.clone();
                let name = clip_name.clone();
                let f = file.clone();
                flat_control(ds, true, ds.orange)
                    .id("sample-chop-send-add")
                    .h(px(26.))
                    .px(px(12.))
                    .rounded(px(5.))
                    .text_size(px(11.))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(rgb(ds.text))
                    .child(format!("✂ Send {slices} slices to MPC Pads"))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            if let Some(path) = src.clone() {
                                this.chop_audio_to_mpc_pads(
                                    path,
                                    &name,
                                    &f.frames,
                                    f.sample_rate,
                                    range_start,
                                    range_end,
                                    slices,
                                    by_transients,
                                    choke,
                                    false,
                                );
                            } else {
                                this.status_message =
                                    "This clip has no source file on disk to chop".into();
                            }
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    )
            })
            .child({
                let src = source;
                let name = clip_name;
                let f = file;
                flat_control(ds, false, ds.danger)
                    .id("sample-chop-send-replace")
                    .h(px(26.))
                    .px(px(10.))
                    .rounded(px(5.))
                    .text_size(px(10.5))
                    .text_color(rgb(ds.muted))
                    .tooltip(|window, cx| {
                        Tooltip::new("Replaces the current kit with these slices in Bank A")
                            .build(window, cx)
                    })
                    .child("Replace kit in Bank A")
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            if let Some(path) = src.clone() {
                                this.chop_audio_to_mpc_pads(
                                    path,
                                    &name,
                                    &f.frames,
                                    f.sample_rate,
                                    range_start,
                                    range_end,
                                    slices,
                                    by_transients,
                                    choke,
                                    true,
                                );
                            } else {
                                this.status_message =
                                    "This clip has no source file on disk to chop".into();
                            }
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    )
            });

        div()
            .flex()
            .flex_col()
            .gap_2()
            .p_2()
            .rounded(px(6.))
            .bg(rgb(ds.panel_dark))
            .border_1()
            .border_color(rgb(ds.border))
            .child(count_row)
            .child(send_row)
    }

    pub(super) fn sample_tuning(&self, c: &AudioClip, cx: &mut Context<Self>) -> Div {
        use crate::ui::components::{button::flat_control, slider::param_slider};
        use elevate::musical::sample_edit::WarpMode;

        let ds = &self.ds;
        let warp = c.processing.edit.warp;
        let project_bpm = self.timeline.tempo.bpm();
        let orig_frames = c.original_file().frames.len();
        let orig_rate = c.original_file().sample_rate;
        let stretch = warp.stretch_factor(project_bpm);
        let speed = if stretch > 0.0 { 1.0 / stretch } else { 1.0 };

        let mode_pills = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_1()
            .child(
                div()
                    .text_xs()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(rgb(if warp.mode != WarpMode::Off {
                        ds.cyan
                    } else {
                        ds.muted
                    }))
                    .mr(px(4.))
                    .child("WARP"),
            )
            .children(
                [
                    WarpMode::Off,
                    WarpMode::RePitch,
                    WarpMode::Beats,
                    WarpMode::Complex,
                ]
                .into_iter()
                .map(|mode| {
                    let active = warp.mode == mode;
                    let accent = if mode == WarpMode::Off {
                        ds.muted
                    } else {
                        ds.cyan
                    };
                    let mut next = warp;
                    next.mode = mode;
                    if warp.mode == WarpMode::Off && mode != WarpMode::Off {
                        // When enabling Warp for the first time, automatically estimate the loop BPM.
                        next.original_bpm = crate::audio::sample_warp::estimate_loop_bpm(
                            orig_frames,
                            orig_rate,
                            project_bpm,
                        );
                    }
                    flat_control(ds, active, accent)
                        .px(px(7.))
                        .py(px(3.))
                        .text_xs()
                        .text_color(rgb(if active { accent } else { ds.text }))
                        .child(mode.label())
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                this.apply_sample_warp(next, cx);
                                cx.stop_propagation();
                                cx.notify();
                            }),
                        )
                }),
            );

        let warp_details = (warp.mode != WarpMode::Off).then(|| {
            let step_btn = |label: &'static str,
                            next: elevate::musical::sample_edit::WarpSettings,
                            active: bool,
                            cx: &mut Context<Self>| {
                flat_control(ds, active, ds.accent)
                    .px(px(6.))
                    .py(px(2.))
                    .text_xs()
                    .text_color(rgb(if active { ds.accent } else { ds.text }))
                    .child(label)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.apply_sample_warp(next, cx);
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    )
            };
            let with_bpm = |delta: f32| {
                let mut w = warp;
                w.original_bpm = (w.original_bpm + delta).clamp(20.0, 300.0);
                w
            };
            let mut auto_w = warp;
            auto_w.original_bpm =
                crate::audio::sample_warp::estimate_loop_bpm(orig_frames, orig_rate, project_bpm);
            let mut match_daw = warp;
            match_daw.original_bpm = (project_bpm as f32).clamp(20.0, 300.0);
            let mut half_w = warp;
            half_w.rate = 0.5;
            let mut norm_w = warp;
            norm_w.rate = 1.0;
            let mut dbl_w = warp;
            dbl_w.rate = 2.0;

            div()
                .flex()
                .flex_col()
                .gap_1()
                .p_2()
                .rounded(px(ds.radius_sm))
                .bg(rgb(ds.panel_dark))
                .border_1()
                .border_color(rgb(ds.frame_border()))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .text_xs()
                        .child(
                            div()
                                .text_color(rgb(ds.text))
                                .child(format!("Source BPM: {:.1}", warp.original_bpm)),
                        )
                        .child(
                            div()
                                .text_color(rgb(ds.cyan))
                                .child(format!("→ {:.1} BPM (×{speed:.2})", project_bpm)),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap_1()
                        .child(step_btn("-10", with_bpm(-10.0), false, cx))
                        .child(step_btn("-1", with_bpm(-1.0), false, cx))
                        .child(step_btn("Auto", auto_w, false, cx))
                        .child(step_btn("=DAW", match_daw, false, cx))
                        .child(step_btn("+1", with_bpm(1.0), false, cx))
                        .child(step_btn("+10", with_bpm(10.0), false, cx))
                        .child(div().w(px(6.)))
                        .child(step_btn(":2", half_w, (warp.rate - 0.5).abs() < 0.01, cx))
                        .child(step_btn("1×", norm_w, (warp.rate - 1.0).abs() < 0.01, cx))
                        .child(step_btn("×2", dbl_w, (warp.rate - 2.0).abs() < 0.01, cx)),
                )
        });

        let tuning = self
            .timeline
            .sample_editor
            .tuning
            .unwrap_or((c.props.pitch_semitones, c.processing.edit.fine_cents));
        let mut row = div().flex().flex_wrap().gap_3();
        for (label, value, limit, fine) in [
            ("Transpose", tuning.0, 24_i8, false),
            ("Fine tune", tuning.1, 100_i8, true),
        ] {
            let unit = if fine { "ct" } else { "st" };
            let change = move |s: &mut DawApp, v: i8| {
                if let Some(c) = s.shown_sample().filter(|c| !c.props.locked) {
                    let mut pair = s
                        .timeline
                        .sample_editor
                        .tuning
                        .unwrap_or((c.props.pitch_semitones, c.processing.edit.fine_cents));
                    if fine {
                        pair.1 = v
                    } else {
                        pair.0 = v
                    }
                    s.timeline.sample_editor.tuning = Some(pair);
                }
            };
            row = row.child(param_slider(
                &self.ds,
                label.into(),
                format!("{value:+} {unit}"),
                (f32::from(value) / f32::from(limit) + 1.) / 2.,
                Rc::new(cx.listener(move |s, &fraction: &f32, _, cx| {
                    change(s, ((fraction * 2. - 1.) * f32::from(limit)).round() as i8);
                    cx.notify()
                })),
                Rc::new(cx.listener(move |s, _: &(), _, cx| {
                    change(s, 0);
                    cx.notify()
                })),
            ));
        }
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(mode_pills)
            .children(warp_details)
            .child(row)
            .child(div().flex().child(self.sample_button(
                "Apply tuning",
                self.timeline.sample_editor.tuning.is_some(),
                cx,
                |s, cx| s.apply_sample_tuning(cx),
            )))
    }

    pub(super) fn sample_bell(
        &self,
        c: &AudioClip,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let b = self
            .timeline
            .sample_editor
            .draft
            .unwrap_or(c.processing.edit.bell);
        let rate = c.file.sample_rate;
        let max_hz = (f64::from(rate) * 0.49).clamp(21., 20000.);
        use crate::ui::components::frequency;
        let hz = move |x| f64::from(frequency::hz(x)).min(max_hz);
        let coeff = Coefficients::bell(b, rate);
        let points = (0..=128)
            .map(|i| {
                let x = frequency::x(max_hz as f32) * i as f32 / 128.;
                (x, frequency::gain_y(coeff.db(hz(x), rate) as f32))
            })
            .collect();
        let model = CurveModel {
            header: "Bell · wheel for Q".into(),
            readout: format!("{:.0} Hz   {:+.1} dB   Q {:.2}", b.hz, b.db, b.q).into(),
            curves: vec![CurvePath {
                points,
                color: self.ds.focus_ink(),
                stroke_px: 2.,
                fill_alpha: 32,
            }],
            anchors: vec![CurveAnchor {
                x: frequency::x(b.hz.min(max_hz) as f32),
                y: frequency::gain_y(b.db as f32),
                stem: false,
                crosshair: false,
                color: self.ds.focus_ink(),
            }],
            ..frequency::response()
        };
        let id = c.id;
        let weak = cx.weak_entity();
        let curve = interactive_curve_box(
            ("sample-bell", id.value() as usize).into(),
            &self.ds,
            model,
            Rc::new(move |g, _, cx| {
                let _ = weak.update(cx, |s, cx| {
                    let Some(clip) = s.shown_sample().filter(|c| c.id == id && !c.props.locked)
                    else {
                        return;
                    };
                    let mut bell = clip.processing.edit.bell;
                    match *g {
                        CurveGesture::Move { x, y, .. } => {
                            bell.hz = hz(x);
                            bell.db = f64::from(frequency::gain_db(y).clamp(-18., 18.));
                            s.timeline.sample_editor.draft = Some(bell);
                        }
                        CurveGesture::Commit => {
                            if let Some(draft) = s.timeline.sample_editor.draft.take() {
                                s.commit_bell(draft, cx)
                            }
                        }
                        CurveGesture::Wheel { delta, fine, .. } => {
                            bell.q = (bell.q + f64::from(delta) * if fine { 0.05 } else { 0.25 })
                                .clamp(0.25, 8.);
                            s.commit_bell(bell, cx)
                        }
                        CurveGesture::Reset => {
                            s.timeline.sample_editor.draft = None;
                            s.commit_bell(Bell::default(), cx)
                        }
                    }
                    cx.notify();
                });
            }),
        );
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(curve)
            .child(self.sample_button(
                if b.enabled {
                    "EQ active"
                } else {
                    "EQ bypassed"
                },
                b.enabled,
                cx,
                |s, cx| {
                    if let Some(clip) = s.shown_sample() {
                        let mut bell = clip.processing.edit.bell;
                        bell.enabled = !bell.enabled;
                        s.commit_bell(bell, cx)
                    }
                },
            ))
    }
}
