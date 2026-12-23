//! Docked audio editor: Peak+RMS waveform, time ruler, dB scale, Scissors, and audio processes.
use crate::{
    audio::{AudioClip, groove::Focus, sample_edit::Coefficients},
    ui::{
        DawApp,
        components::button::flat_control,
        components::curve_overlay::{
            CurveAnchor, CurveGesture, CurveModel, CurvePath, interactive_curve_box,
        },
        sample_editor::{AudioPage, SampleTool},
    },
};
use elevate::musical::sample_edit::{Bell, Process};
use gpui::{
    Bounds, Context, Div, IntoElement, MouseButton, ScrollDelta, canvas,
    component::tooltip::Tooltip, div, fill, point, prelude::*, px, rgb, rgba, size,
};
use std::rc::Rc;

mod processing;
mod waveform;

fn clock(frame: usize, rate: f64) -> String {
    let ms = (frame as f64 * 1000. / rate).round() as u64;
    format!("{}:{:02}.{:03}", ms / 60000, (ms / 1000) % 60, ms % 1000)
}

impl DawApp {
    fn sample_button(
        &self,
        label: &'static str,
        active: bool,
        cx: &mut Context<Self>,
        action: impl Fn(&mut DawApp, &mut Context<DawApp>) + 'static,
    ) -> Div {
        crate::ui::components::button::pill_button(&self.ds, label, active, self.ds.accent)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| {
                    action(this, cx);
                    cx.stop_propagation();
                    cx.notify()
                }),
            )
    }

    fn sample_tool_button(
        &self,
        id: &'static str,
        label: &'static str,
        tip: &'static str,
        active: bool,
        accent_color: u32,
        cx: &mut Context<Self>,
        action: impl Fn(&mut DawApp, &mut Context<DawApp>) + 'static,
    ) -> gpui::AnyElement {
        flat_control(&self.ds, active, accent_color)
            .id(id)
            .px(px(8.))
            .h(px(23.))
            .whitespace_nowrap()
            .flex_shrink_0()
            .text_size(px(11.))
            .text_color(rgb(if active { accent_color } else { self.ds.text }))
            .cursor_pointer()
            .tooltip(move |window, cx| Tooltip::new(tip).build(window, cx))
            .child(label)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| {
                    action(this, cx);
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .into_any_element()
    }

    pub(super) fn render_sample_editor(
        &self,
        c: &AudioClip,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let e = &self.timeline.sample_editor;
        let ds = &self.ds;
        let rate = f64::from(c.file.sample_rate).max(1.0);
        let (a, b) = e.span(c, e.selection);
        let has_selection = e.selection.is_some();
        let tool = e.tool;
        let chord_count = e
            .chord_draft(c)
            .map_or(0, |d| d.cuts.len().saturating_sub(1));
        let hover_frame = e.hover_frame;
        let edit_count = c.processing.edit.ranges.len();
        let play = e.listening.is_some()
            || e.audition
                .as_ref()
                .is_some_and(|a| a.finished() == Ok(false));
        let paused = e.audition.as_ref().is_some_and(|p| p.paused());
        let cursor = e
            .audition
            .as_ref()
            .filter(|p| p.finished() == Ok(false))
            .zip(e.preview_range)
            .map(|(p, (start, end))| {
                start + (p.position() * (end - start) as f64).round() as usize
            });
        let cursor = cursor.or_else(|| {
            let seconds = (self.timeline.visual_playhead()? - c.start_beat)
                / self.timeline.tempo.beats_per_second();
            if !(0.0..c.length_seconds()).contains(&seconds) || c.cycle_seconds() <= 0. {
                return None;
            }
            let offset = if c.props.looped {
                seconds % c.cycle_seconds()
            } else {
                seconds
            };
            Some(((c.trim_start + offset) * rate).round() as usize)
        });
        let tab = e.tab;

        let border_col = ds.frame_border();
        let (lo, hi) = e.visible(c);
        let (va, vb) = e.span(c, e.zoom);
        let duration = clock(hi - lo, rate);
        let format = match e.waveform.for_file(&c.file) {
            Some(data) if data.mono => "Mono",
            Some(_) => "Stereo",
            None => self.tr("audio.loading_wave"),
        };
        let peer = div();
        #[cfg(feature = "p2p")]
        let peer = peer.children(
            self.timeline
                .peer_clip
                .as_ref()
                .filter(|(id, _)| *id == c.id.value())
                .map(|(_, name)| div().text_color(rgb(ds.cyan)).child(name.clone())),
        );

        let toolbar = div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap_1()
            .flex_wrap()
            .px_2()
            .py_1()
            .border_b_1()
            .border_color(rgb(border_col))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(self.sample_tool_button(
                        "sample-play",
                        if play && !paused {
                            self.tr("audio.pause")
                        } else {
                            self.tr("audio.play")
                        },
                        "Audition selection or clip",
                        play && !paused,
                        ds.success,
                        cx,
                        |s, c| s.listen_sample(c),
                    ))
                    .child(self.sample_tool_button(
                        "sample-stop",
                        self.tr("audio.stop"),
                        "Stop audition",
                        false,
                        ds.muted,
                        cx,
                        |s, _| s.timeline.sample_editor.silence(),
                    ))
                    .child(self.sample_tool_button(
                        "sample-rewind",
                        self.tr("audio.rewind"),
                        "Return to start",
                        false,
                        ds.muted,
                        cx,
                        |s, _| {
                            if let Some(p) = s
                                .timeline
                                .sample_editor
                                .audition
                                .as_ref()
                                .filter(|p| p.finished() == Ok(false))
                            {
                                p.rewind()
                            }
                        },
                    ))
                    .child(self.sample_tool_button(
                        "sample-loop",
                        self.tr("audio.loop"),
                        "Toggle audition loop",
                        e.looping,
                        ds.cyan,
                        cx,
                        |s, _| {
                            let e = &mut s.timeline.sample_editor;
                            e.looping = !e.looping;
                            if let Some(p) = &e.audition {
                                p.set_looping(e.looping)
                            }
                        },
                    ))
                    // Separator
                    .child(div().w(px(1.)).h(px(16.)).mx(px(2.)).bg(rgb(border_col)))
                    // Tools: Select and Scissors
                    .child(self.sample_tool_button(
                        "sample-tool-select",
                        self.tr("audio.select"),
                        "Select tool: drag across the waveform to select a range",
                        tool == SampleTool::Select,
                        ds.accent,
                        cx,
                        |s, _| s.timeline.sample_editor.tool = SampleTool::Select,
                    ))
                    .child(self.sample_tool_button(
                        "sample-tool-scissors",
                        self.tr("audio.scissors"),
                        "Scissors tool: click on the waveform to split the clip at that point",
                        tool == SampleTool::Scissors,
                        ds.warning,
                        cx,
                        |s, _| s.timeline.sample_editor.tool = SampleTool::Scissors,
                    )),
            )
            .child(div().w(px(1.)).h(px(16.)).mx_1().bg(rgb(border_col)))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(self.sample_tool_button(
                        "sample-zoom-out",
                        "−",
                        "Zoom out waveform (or mouse wheel)",
                        false,
                        ds.muted,
                        cx,
                        |s, _| s.zoom_sample_by(1.6, None),
                    ))
                    .child(self.sample_tool_button(
                        "sample-zoom-in",
                        "+",
                        "Zoom in waveform (or mouse wheel)",
                        false,
                        ds.muted,
                        cx,
                        |s, _| s.zoom_sample_by(0.6, None),
                    ))
                    .when(has_selection, |row| {
                        row.child(self.sample_tool_button(
                            "sample-zoom-range",
                            self.tr("audio.zoom_range"),
                            "Zoom to selection",
                            false,
                            ds.accent,
                            cx,
                            |s, _| {
                                let e = &mut s.timeline.sample_editor;
                                e.zoom = e.selection
                            },
                        ))
                    })
                    .child(self.sample_tool_button(
                        "sample-zoom-fit",
                        self.tr("audio.fit"),
                        "Show entire clip",
                        false,
                        ds.accent,
                        cx,
                        |s, _| s.timeline.sample_editor.zoom = None,
                    )),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(rgb(ds.muted))
                    .text_size(px(11.))
                    .child(format!(
                        "{:.1} kHz   ·   {format}   ·   {duration}",
                        rate / 1000.
                    )),
            )
            .child(peer)
            .when(c.props.locked, |v| {
                v.child(
                    div()
                        .text_color(rgb(ds.warning))
                        .child(self.tr("clip.locked")),
                )
            })
            .when(e.job.is_some(), |v| {
                v.child(
                    div()
                        .text_color(rgb(ds.cyan))
                        .child(self.tr("audio.processing")),
                )
            });

        let readout = div()
            .flex()
            .items_center()
            .gap_2()
            .px_2()
            .h(px(24.))
            .flex_shrink_0()
            .text_size(px(10.5))
            .text_color(rgb(ds.muted))
            .child(
                div()
                    .font_family("monospace")
                    .text_color(rgb(ds.text))
                    .child(clock(
                        cursor.or(hover_frame).unwrap_or(a).saturating_sub(lo),
                        rate,
                    )),
            )
            .child(div().flex_1().min_w_0().truncate().child(match tool {
                SampleTool::Select => self.tr("audio.drag_hint"),
                SampleTool::Scissors => self.tr("audio.split_hint"),
            }))
            .child(format!(
                "{:.2}×",
                (hi - lo) as f64 / (vb - va).max(1) as f64
            ));

        let track_index = c.track;
        let label = |s: &'static str| div().text_size(px(10.5)).text_color(rgb(ds.muted)).child(s);
        let row = || div().flex().items_center().flex_wrap().gap_1();
        let tools = match tab {
            AudioPage::Edit => div()
                .flex()
                .flex_col()
                .gap_2()
                .child(label(self.tr("audio.process")))
                .child(
                    row()
                        .when(has_selection, |row| {
                            row.child(self.sample_tool_button(
                                "sample-crop",
                                self.tr("audio.crop"),
                                "Crop the clip in the Arrangement to the current selection",
                                false,
                                ds.accent,
                                cx,
                                |s, _| s.crop_sample_to_selection(),
                            ))
                        })
                        .child(self.sample_tool_button(
                            "sample-fade-in",
                            "Fade In",
                            "Apply fade in to the selection or clip",
                            false,
                            ds.cyan,
                            cx,
                            |s, c| s.sample_operation(Some(Process::FadeIn), c),
                        ))
                        .child(self.sample_tool_button(
                            "sample-fade-out",
                            "Fade Out",
                            "Apply fade out to the selection or clip",
                            false,
                            ds.cyan,
                            cx,
                            |s, c| s.sample_operation(Some(Process::FadeOut), c),
                        ))
                        .child(self.sample_tool_button(
                            "sample-silence",
                            self.tr("audio.silence"),
                            "Silence the selected range",
                            false,
                            ds.muted,
                            cx,
                            |s, c| s.sample_operation(Some(Process::Silence), c),
                        ))
                        .child(self.sample_tool_button(
                            "sample-reverse",
                            self.tr("audio.reverse"),
                            "Reverse audio in the range",
                            false,
                            ds.accent,
                            cx,
                            |s, c| s.sample_operation(Some(Process::Reverse), c),
                        ))
                        .child(self.sample_tool_button(
                            "sample-normalize",
                            self.tr("audio.normalize"),
                            "Normalize peaks to -0.1 dBFS",
                            false,
                            ds.accent,
                            cx,
                            |s, c| s.sample_operation(Some(Process::Normalize), c),
                        ))
                        .when(edit_count > 0, |row| {
                            row.child(self.sample_tool_button(
                                "sample-undo",
                                self.tr("audio.undo"),
                                "Undo the last applied process",
                                false,
                                ds.warning,
                                cx,
                                |s, c| s.sample_operation(None, c),
                            ))
                        }),
                )
                .child(label(self.tr("audio.extract")))
                .child(
                    row()
                        .child(self.sample_tool_button(
                            "sample-separate-stems",
                            self.stems_button(),
                            self.tr("stems.tip"),
                            self.stem_job.is_some(),
                            ds.accent,
                            cx,
                            |s, c| s.toggle_stems(c),
                        ))
                        .child(self.sample_tool_button(
                            "sample-audio-to-midi",
                            if self.audio_to_midi_task.is_some() {
                                "MIDI…"
                            } else {
                                "Audio → MIDI"
                            },
                            "Transcribe the clip or selection to polyphonic MIDI (Basic Pitch)",
                            self.audio_to_midi_task.is_some(),
                            ds.success,
                            cx,
                            |s, c| s.convert_audio_clip_to_midi(c),
                        )),
                ),
            AudioPage::Extract => div()
                .flex()
                .flex_col()
                .gap_2()
                .child(label(self.tr("groove.extract_audio")))
                .child(
                    row().children(
                        [
                            (
                                "sample-groove",
                                "Groove Pool",
                                "groove.extract_audio",
                                Focus::Kit,
                            ),
                            (
                                "sample-hats-groove",
                                "Hi-hats",
                                "groove.hats_extract",
                                Focus::Hats,
                            ),
                            (
                                "sample-kick-groove",
                                self.tr("groove.kick"),
                                "groove.kick_extract",
                                Focus::Kick,
                            ),
                            (
                                "sample-snare-groove",
                                self.tr("groove.snare"),
                                "groove.snare_extract",
                                Focus::Snare,
                            ),
                        ]
                        .into_iter()
                        .map(|(id, label, tip, focus)| {
                            self.sample_tool_button(
                                id,
                                label,
                                self.tr(tip),
                                false,
                                ds.cyan,
                                cx,
                                move |s, c| s.extract_clip_groove(true, focus, c),
                            )
                        }),
                    ),
                ),
            AudioPage::Eq => div()
                .flex()
                .flex_col()
                .gap_2()
                .child(self.sample_bell(c, cx))
                .child(self.sample_button("Weave EQ", false, cx, move |s, _| {
                    s.select_tejer_band(track_index, None)
                })),
            AudioPage::Warp => self.sample_tuning(c, cx),
            AudioPage::Chop => self.sample_mpc_chop(c, a, b, cx),
        };

        let inspector = div()
            .w(px(320.))
            .max_w(gpui::relative(0.36))
            .flex_shrink_0()
            .min_h_0()
            .border_l_1()
            .border_color(rgb(border_col))
            .bg(rgb(ds.arrangement_header()))
            .flex()
            .flex_col()
            .child(
                div()
                    .px_2()
                    .py_1()
                    .flex()
                    .items_center()
                    .gap_1()
                    .flex_shrink_0()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .child(c.name.clone()),
                    ),
            )
            .child(
                div()
                    .id("sample-tools")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .px_2()
                    .pb_2()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_2()
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .rounded(px(ds.radius_sm))
                                    .bg(rgb(ds.arrangement_surface()))
                                    .p_2()
                                    .gap_1()
                                    .child(
                                        row()
                                            .justify_between()
                                            .child(label(if has_selection {
                                                self.tr("audio.selection")
                                            } else {
                                                self.tr("audio.whole")
                                            }))
                                            .when(has_selection, |r| {
                                                r.child(self.sample_button(
                                                    self.tr("audio.clear"),
                                                    false,
                                                    cx,
                                                    |s, _| {
                                                        let e = &mut s.timeline.sample_editor;
                                                        e.selection = None;
                                                        e.anchor = None;
                                                    },
                                                ))
                                            }),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .justify_between()
                                            .gap_1()
                                            .flex_wrap()
                                            .children(
                                                [
                                                    (self.tr("audio.start"), a - lo),
                                                    (self.tr("audio.end"), b - lo),
                                                    (self.tr("audio.length"), b - a),
                                                ]
                                                .into_iter()
                                                .map(|(name, frame)| {
                                                    div()
                                                        .flex()
                                                        .flex_col()
                                                        .gap_1()
                                                        .child(label(name))
                                                        .child(
                                                            div()
                                                                .font_family("monospace")
                                                                .text_size(px(11.))
                                                                .child(clock(frame, rate)),
                                                        )
                                                }),
                                            ),
                                    ),
                            )
                            .child(
                                row().children(
                                    [
                                        (AudioPage::Edit, self.tr("audio.tools")),
                                        (AudioPage::Eq, "EQ"),
                                        (AudioPage::Warp, "Warp"),
                                        (AudioPage::Chop, "Chop"),
                                        (AudioPage::Extract, "Groove"),
                                    ]
                                    .into_iter()
                                    .map(|(page, name)| {
                                        self.sample_button(name, tab == page, cx, move |s, _| {
                                            s.timeline.sample_editor.tab = page;
                                        })
                                    }),
                                ),
                            )
                            .child(tools),
                    ),
            );

        div()
            .id("sample-edit-dock")
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .overflow_hidden()
            .bg(rgb(ds.panel))
            .text_color(rgb(ds.text))
            .text_size(px(12.))
            .when_else(
                chord_count > 0,
                |panel| {
                    panel.child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap_1()
                            .child(format!("{chord_count} segments · Drag a cut"))
                            .child(
                                self.sample_button("Audition", play, cx, |s, c| s.listen_sample(c)),
                            )
                            .child(self.sample_button("Apply", true, cx, |s, c| s.apply_chords(c)))
                            .child(self.sample_button("Cancel", false, cx, |s, _| {
                                s.timeline.sample_editor.silence();
                                s.timeline.sample_editor.chords = None;
                            })),
                    )
                },
                |panel| panel.child(toolbar),
            )
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .min_h_0()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .min_h_0()
                            .flex()
                            .flex_col()
                            .child(self.sample_wave(c, cursor, cx))
                            .child(readout),
                    )
                    .child(inspector),
            )
    }
}
