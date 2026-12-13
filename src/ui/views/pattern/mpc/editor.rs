//! Right-hand Visual Sample / Loop / Chop / FX Editor for the active MPC pad.
use crate::ui::{
    DawApp,
    components::{
        button::{choice_button, choice_control},
        sample_wave::{
            SampleSliceMarker, SampleWaveGesture, SampleWaveHandler, SampleWaveModel,
            sample_wave_box,
        },
    },
    pattern_editor::{DrumSampleTarget, MPC_PAD_COUNT, MpcState, PatternAction},
};
use elevate::{
    devices::sampler::{DrumPadMode, END, LOOP_END, LOOP_START, START},
    musical::drums::DrumPiece,
};
use gpui::{
    Context, Div, ElementId, FontWeight, MouseButton, SharedString, component::tooltip::Tooltip,
    div, prelude::*, px, rgb,
};
use std::{path::Path, rc::Rc};

fn source_filename(source: Option<&str>) -> String {
    let Some(path) = source else {
        return "—".into();
    };
    Path::new(path)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(path)
        .to_string()
}

impl DawApp {
    pub(super) fn render_mpc_editor(&self, cx: &mut Context<Self>) -> Div {
        let ds = &self.ds;
        let mpc = &self.pattern_editor.mpc;
        let pad = mpc.selected_pad;
        let lane = mpc.lane_for_pad(pad);
        let bank_lbl = MpcState::bank_label(mpc.bank);
        let pad_badge = format!("{bank_lbl}{:02}", pad + 1);
        let piece = self.pattern_editor.session.kit.pieces.get(lane).cloned();

        let header = self.render_editor_header(&pad_badge, piece.as_ref(), cx);
        let mut body = div()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .overflow_hidden()
            .child(header);

        let Some(piece) = piece else {
            return body.child(self.render_empty_editor(&pad_badge, cx));
        };

        let source = piece.layers.first().map(|l| l.source.clone());
        let slices = self.collect_bank_slices(source.as_deref(), pad);

        // 1. Always-visible interactive Sample / Loop / Slice Waveform
        let wave_el = self.render_editor_waveform(&piece, source.as_deref(), &slices, cx);
        body = body.child(wave_el);

        // 2. Quick clickable slice chips when multiple pads share the same audio source
        if slices.len() > 1 {
            let mut strip = div()
                .w_full()
                .flex()
                .items_center()
                .flex_wrap()
                .gap(px(3.0))
                .child(
                    div()
                        .text_size(px(9.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(ds.muted))
                        .mr(px(2.0))
                        .child(self.tr("mpc.chop_slices_label")),
                );
            for slice in &slices {
                let target_pad = slice.index;
                strip = strip.child(
                    choice_button(ds, slice.label.clone(), slice.active, ds.accent)
                        .id(("mpc-slice-chip", target_pad))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                this.mpc_pad_press(target_pad, 114, None);
                                cx.stop_propagation();
                                cx.notify();
                            }),
                        )
                        .on_mouse_up(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                this.mpc_pad_release();
                                cx.stop_propagation();
                                cx.notify();
                            }),
                        ),
                );
            }
            body = body.child(strip);
        }

        // 3. Tabbed controls below the waveform: Pad FX vs Chop Slicer (zero duplicate bars)
        if mpc.chop_drawer {
            body = body.child(self.render_mpc_chop_tab(source.is_some(), cx));
        } else {
            body = body.child(self.render_pad_fx_tab(&piece, cx));
        }

        body
    }

    fn render_editor_header(
        &self,
        pad_badge: &str,
        piece: Option<&DrumPiece>,
        cx: &mut Context<Self>,
    ) -> Div {
        let ds = &self.ds;
        let chop_tab = self.pattern_editor.mpc.chop_drawer;
        let pad = self.pattern_editor.mpc.selected_pad;
        let name = piece.map_or_else(|| self.tr("mpc.empty_pad").to_string(), |p| p.name.clone());
        let file = source_filename(
            piece
                .and_then(|p| p.layers.first())
                .map(|l| l.source.as_str()),
        );

        let mut actions = div().flex().items_center().gap(px(4.0));
        if let Some(p) = piece {
            let id = p.id;
            let tip_full = self.tr("mpc.full_sample_tooltip");
            actions = actions
                .child(
                    choice_control(ds, false, ds.success)
                        .id("mpc-ed-play")
                        .h(px(22.0))
                        .px(px(7.0))
                        .text_size(px(10.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("▶")
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                this.mpc_pad_press(pad, 114, None);
                                cx.stop_propagation();
                                cx.notify();
                            }),
                        )
                        .on_mouse_up(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                this.mpc_pad_release();
                                cx.stop_propagation();
                                cx.notify();
                            }),
                        ),
                )
                .child(
                    choice_control(ds, false, ds.accent)
                        .id("mpc-ed-full")
                        .h(px(22.0))
                        .px(px(7.0))
                        .text_size(px(9.5))
                        .child(self.tr("mpc.full"))
                        .tooltip(move |window, cx| Tooltip::new(tip_full).build(window, cx))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                this.apply_pattern_action(PatternAction::FullSample(id));
                                cx.stop_propagation();
                                cx.notify();
                            }),
                        ),
                );
        }

        actions = actions
            .child(
                choice_button(ds, self.tr("mpc.tab_pad"), !chop_tab, ds.accent)
                    .id("mpc-tab-pad")
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.pattern_editor.mpc.chop_drawer = false;
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            )
            .child(
                choice_button(ds, self.tr("mpc.tab_chop"), chop_tab, ds.orange)
                    .id("mpc-tab-chop")
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.pattern_editor.mpc.chop_drawer = true;
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            );

        div()
            .w_full()
            .flex_shrink_0()
            .px(px(8.0))
            .py(px(6.0))
            .rounded(px(5.0))
            .bg(rgb(ds.panel))
            .border_1()
            .border_color(rgb(ds.frame_border()))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(8.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .min_w_0()
                    .gap(px(6.0))
                    .child(
                        div()
                            .px(px(6.0))
                            .py(px(2.0))
                            .rounded(px(3.0))
                            .bg(rgb(ds.accent))
                            .font_family("monospace")
                            .text_size(px(10.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(0x0b0e14))
                            .child(format!("PAD {pad_badge}")),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_size(px(12.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(ds.text))
                            .child(name),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .font_family("monospace")
                            .text_size(px(9.5))
                            .text_color(rgb(ds.muted))
                            .child(file),
                    ),
            )
            .child(actions)
    }

    fn render_empty_editor(&self, pad_badge: &str, cx: &mut Context<Self>) -> Div {
        let ds = &self.ds;
        let chop_tab = self.pattern_editor.mpc.chop_drawer;
        if chop_tab {
            return self.render_mpc_chop_tab(false, cx);
        }
        div()
            .flex_1()
            .w_full()
            .rounded(px(5.0))
            .bg(rgb(ds.panel_dark))
            .border_1()
            .border_color(rgb(ds.frame_border()))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(10.0))
            .p(px(20.0))
            .child(
                div()
                    .text_size(px(12.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(ds.text))
                    .child(format!("PAD {pad_badge} · {}", self.tr("mpc.empty_pad"))),
            )
            .child(
                div()
                    .text_size(px(10.5))
                    .text_color(rgb(ds.muted))
                    .child(self.tr("mpc.empty_editor_hint")),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        choice_control(ds, true, ds.accent)
                            .id("mpc-empty-load")
                            .h(px(26.0))
                            .px(px(12.0))
                            .text_size(px(10.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(self.tr("mpc.load_sample"))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _, _, cx| {
                                    this.choose_drum_sample(DrumSampleTarget::NewPiece, cx);
                                    cx.stop_propagation();
                                }),
                            ),
                    )
                    .child(
                        choice_control(ds, true, ds.orange)
                            .id("mpc-empty-chop")
                            .h(px(26.0))
                            .px(px(12.0))
                            .text_size(px(10.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(self.tr("mpc.chop_open_file"))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _, _, cx| {
                                    this.chop_sample_dialog(false, cx);
                                    cx.stop_propagation();
                                }),
                            ),
                    ),
            )
    }

    fn collect_bank_slices(
        &self,
        source: Option<&str>,
        active_pad: usize,
    ) -> Vec<SampleSliceMarker> {
        let Some(src) = source else {
            return Vec::new();
        };
        let mpc = &self.pattern_editor.mpc;
        let bank_lbl = MpcState::bank_label(mpc.bank);
        let pieces = &self.pattern_editor.session.kit.pieces;
        let mut out = Vec::new();
        for pad in 0..MPC_PAD_COUNT {
            let lane = mpc.lane_for_pad(pad);
            let Some(p) = pieces.get(lane) else {
                continue;
            };
            if p.layers.first().is_some_and(|l| l.source == src) {
                out.push(SampleSliceMarker {
                    start: (p.sampler.get(START) * 0.01).clamp(0.0, 1.0),
                    end: (p.sampler.get(END) * 0.01).clamp(0.0, 1.0),
                    label: SharedString::from(format!("{bank_lbl}{:02}", pad + 1)),
                    active: pad == active_pad,
                    index: pad,
                });
            }
        }
        out
    }

    fn render_editor_waveform(
        &self,
        piece: &DrumPiece,
        source: Option<&str>,
        slices: &[SampleSliceMarker],
        cx: &mut Context<Self>,
    ) -> Div {
        let ds = &self.ds;
        let id = piece.id;
        let s = &piece.sampler;
        let mode = s.pad_mode();
        let loop_active = matches!(mode, DrumPadMode::LoopFwd | DrumPadMode::LoopPingPong);
        let start = s.get(START);
        let end = s.get(END);
        let ls = s.get(LOOP_START);
        let le = s.get(LOOP_END);

        let wave = source
            .map(|src| self.drum_wave(src, cx).as_ref().clone())
            .unwrap_or_default();

        let readout = if loop_active {
            format!("S {start:.1}% · E {end:.1}% · LOOP {ls:.1}%–{le:.1}%")
        } else {
            format!("S {start:.1}% · E {end:.1}% · {}", mode.label())
        };

        let model = SampleWaveModel {
            wave,
            start: (start * 0.01).clamp(0.0, 1.0),
            end: (end * 0.01).clamp(0.0, 1.0),
            loop_active,
            loop_start: (ls * 0.01).clamp(0.0, 1.0),
            loop_end: (le * 0.01).clamp(0.0, 1.0),
            reverse: s.reverse,
            slices: slices.to_vec(),
            accent: ds.accent,
            loop_color: ds.cyan,
            header: SharedString::from(source_filename(source)),
            readout: SharedString::from(readout),
            empty_label: SharedString::from(self.tr("mpc.wave_loading")),
            hint: SharedString::from(self.tr(if loop_active {
                "mpc.wave_loop_hint"
            } else {
                "mpc.wave_hint"
            })),
            height_px: 132.0,
        };

        let on_gesture: SampleWaveHandler = Rc::new(cx.listener(
            move |this, gesture: &SampleWaveGesture, _, cx| {
                match *gesture {
                    SampleWaveGesture::SetStart(v) => {
                        this.apply_pattern_action(PatternAction::SampleParam {
                            piece: id,
                            param: START,
                            value: (v * 100.0).clamp(0.0, 99.9),
                        });
                    }
                    SampleWaveGesture::SetEnd(v) => {
                        this.apply_pattern_action(PatternAction::SampleParam {
                            piece: id,
                            param: END,
                            value: (v * 100.0).clamp(0.1, 100.0),
                        });
                    }
                    SampleWaveGesture::SetLoopStart(v) => {
                        this.apply_pattern_action(PatternAction::SampleParam {
                            piece: id,
                            param: LOOP_START,
                            value: (v * 100.0).clamp(0.0, 99.9),
                        });
                    }
                    SampleWaveGesture::SetLoopEnd(v) => {
                        this.apply_pattern_action(PatternAction::SampleParam {
                            piece: id,
                            param: LOOP_END,
                            value: (v * 100.0).clamp(0.1, 100.0),
                        });
                    }
                    SampleWaveGesture::MoveLoopWindow { start, end } => {
                        this.apply_pattern_action(PatternAction::SampleParam {
                            piece: id,
                            param: LOOP_START,
                            value: (start * 100.0).clamp(0.0, 99.9),
                        });
                        this.apply_pattern_action(PatternAction::SampleParam {
                            piece: id,
                            param: LOOP_END,
                            value: (end * 100.0).clamp(0.1, 100.0),
                        });
                    }
                    SampleWaveGesture::SelectSlice(target_pad) => {
                        this.mpc_pad_press(target_pad, 114, None);
                        this.mpc_pad_release();
                    }
                    SampleWaveGesture::ResetRange => {
                        this.apply_pattern_action(PatternAction::FullSample(id));
                    }
                }
                cx.notify();
            },
        ));

        div().w_full().flex_shrink_0().child(sample_wave_box(
            ElementId::from(("mpc-sample-wave", id.0 as usize)),
            ds,
            model,
            on_gesture,
        ))
    }
}
