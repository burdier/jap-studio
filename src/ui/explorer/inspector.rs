use super::{Explorer, ExplorerEvent};
use crate::ui::i18n::{active_language, tr};
use elevate::explorer::EntryKind;
use gpui::{Context, Div, MouseButton, div, prelude::*, px, rgb};
use std::path::PathBuf;

impl Explorer {
    pub(super) fn render_selection_link(
        &self,
        selected: Option<&elevate::explorer::Row>,
        status: Option<String>,
        cx: &mut Context<Self>,
    ) -> impl gpui::IntoElement + use<> {
        let style = self.style;
        div()
            .id("reveal-browser-selection")
            .h(px(21.))
            .flex()
            .items_center()
            .gap_1()
            .min_w_0()
            .when_some(selected, |line, row| {
                let path = row.entry.path.to_string_lossy().into_owned();
                line.cursor_pointer()
                    .text_color(rgb(style.accent))
                    .child("◎")
                    .child(
                        div()
                            .min_w_0()
                            .flex_1()
                            .truncate()
                            .child(row.entry.name.clone()),
                    )
                    .tooltip(move |window, cx| {
                        gpui::component::tooltip::Tooltip::new(path.clone()).build(window, cx)
                    })
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, window, cx| {
                            window.focus(&this.focus, cx);
                            this.reveal_selected();
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    )
            })
            .when_some(status, |line, text| {
                line.child(div().min_w_0().truncate().child(text))
            })
    }

    pub(super) fn render_selected_inspector(
        &self,
        selected: PathBuf,
        cx: &mut Context<Self>,
    ) -> Div {
        let style = self.style;
        let kind = EntryKind::for_file(&selected);
        let title = if kind == EntryKind::LilyPond {
            "LilyPond".to_string()
        } else if kind == EntryKind::Midi {
            "MIDI".to_string()
        } else {
            let root = self.selected_root(&selected);
            let chosen = root.map_or((60, 0), |value| value.chosen);
            let name = elevate::musical::pitch::note_name(chosen.0);
            match root {
                Some(root) if root.detected == Some(chosen) => {
                    format!("Root ≈ {name} {:+} ¢", chosen.1)
                }
                Some(root) if root.detected.is_none() => format!("No stable pitch · {name}"),
                _ => format!("Root · {name}"),
            }
        };
        let open = self.inspector_open;
        let drawer = div()
            .flex_shrink_0()
            .border_t_1()
            .border_color(rgb(style.border))
            .bg(rgb(style.panel))
            .flex()
            .flex_col()
            .child(
                div()
                    .id("toggle-explorer-inspector")
                    .h(px(24.))
                    .px_2()
                    .py(px(4.0))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .cursor_pointer()
                    .hover(move |s| s.bg(rgb(style.hover)))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.inspector_open = !this.inspector_open;
                            this.reveal_selected();
                            cx.notify();
                            cx.stop_propagation();
                        }),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(11.0))
                            .text_color(rgb(style.text))
                            .child(title),
                    )
                    .when(kind == EntryKind::Audio, |row| {
                        let path = selected.clone();
                        row.child(
                            div()
                                .id("explorer-new-chop")
                                .drag_over::<super::ExplorerSampleDrag>(move |d, _, _, _| {
                                    d.bg(rgb(style.selected))
                                })
                                .on_drop(cx.listener(|_, d: &super::ExplorerSampleDrag, _, cx| {
                                    cx.emit(ExplorerEvent::NewChop(d.path.clone()));
                                    cx.stop_propagation();
                                }))
                                .flex_shrink_0()
                                .rounded(px(3.))
                                .px_1()
                                .text_size(px(11.))
                                .text_color(rgb(style.accent))
                                .hover(move |s| s.bg(rgb(style.border)))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |_, e: &gpui::MouseDownEvent, _, cx| {
                                        if e.click_count == 1 {
                                            cx.emit(ExplorerEvent::NewChop(path.clone()))
                                        }
                                        cx.stop_propagation();
                                    }),
                                )
                                .child("+ Hay Chop"),
                        )
                    })
                    .child(
                        div()
                            .flex_shrink_0()
                            .text_size(px(10.5))
                            .text_color(rgb(style.muted))
                            .child(if open { "▾" } else { "▸" }),
                    ),
            );
        if !open {
            return drawer;
        }
        drawer.child(
            div()
                .id("explorer-inspector-scroll")
                .h(px(158.0))
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .gap_1()
                .pb(px(4.0))
                .when(kind == EntryKind::Audio, |body| {
                    body.child(self.render_sample_profile())
                })
                .child(self.render_root_controls(cx)),
        )
    }

    fn render_sample_profile(&self) -> Div {
        let style = self.style;
        let Some(path) = self
            .selected_file()
            .filter(|p| EntryKind::for_file(p) == EntryKind::Audio)
        else {
            return div();
        };
        let card = div()
            .flex_shrink_0()
            .mx(px(6.0))
            .px(px(6.0))
            .py(px(4.0))
            .rounded(px(style.radius))
            .bg(rgb(style.hover))
            .flex()
            .flex_col()
            .gap(px(3.0));

        let Some(p) = self.selected_profile(&path) else {
            return if self.preview.profile_loading {
                card.child(
                    div()
                        .text_size(px(10.5))
                        .text_color(rgb(style.muted))
                        .child(tr(active_language(), "explorer.analyzing")),
                )
            } else {
                div()
            };
        };

        let chip = |label: String, color: u32| {
            div()
                .px(px(4.0))
                .py(px(1.0))
                .rounded(px(3.0))
                .bg(rgb(style.panel))
                .text_size(px(10.5))
                .text_color(rgb(color))
                .child(label)
        };

        let transient_color = if p.transient_strength < 0.35 {
            style.muted
        } else {
            style.accent
        };

        let band_bar = |label: &'static str, pct: f32| {
            let filled = (pct / 100.0).clamp(0.04, 1.0);
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(2.0))
                        .text_size(px(10.0))
                        .text_color(rgb(style.muted))
                        .child(div().whitespace_nowrap().child(label))
                        .child(div().whitespace_nowrap().child(format!("{pct:.0}%"))),
                )
                .child(
                    div()
                        .w_full()
                        .h(px(3.0))
                        .rounded(px(1.5))
                        .bg(rgb(style.panel))
                        .child(
                            div()
                                .h_full()
                                .w(gpui::relative(filled))
                                .rounded(px(1.5))
                                .bg(rgb(style.accent)),
                        ),
                )
        };

        let mut tags = div()
            .flex()
            .flex_wrap()
            .gap(px(3.0))
            .child(chip(
                format!("{} · {:.2}s", p.role_hint, p.duration_seconds),
                style.text,
            ))
            .child(chip(
                format!("Transient: {} ({:.0}ms)", p.transient_label, p.attack_ms),
                transient_color,
            ))
            .child(chip(
                format!("{} ({:.0} Hz)", p.brightness_label, p.spectral_centroid_hz),
                style.muted,
            ));

        if let Some(note) = &p.pitch_note {
            tags = tags.child(chip(format!("Pitch {note}"), style.accent));
        }

        card.child(tags)
            .child(
                div()
                    .flex()
                    .gap(px(4.0))
                    .pt(px(1.0))
                    .child(band_bar("Sub", p.bands.sub_pct))
                    .child(band_bar("Low", p.bands.low_pct))
                    .child(band_bar("Mid", p.bands.mid_pct))
                    .child(band_bar("High", p.bands.high_pct)),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_x(px(6.0))
                    .gap_y(px(1.0))
                    .text_size(px(10.0))
                    .text_color(rgb(style.muted))
                    .child(
                        div()
                            .whitespace_nowrap()
                            .child(format!("Decay {:.0} ms", p.decay_ms)),
                    )
                    .child(
                        div()
                            .whitespace_nowrap()
                            .child(format!("Crest {:.1} dB", p.crest_db)),
                    )
                    .child(
                        div()
                            .whitespace_nowrap()
                            .child(format!("Peak {:.1} dBFS", p.peak_dbfs)),
                    ),
            )
    }

    fn render_root_controls(&self, cx: &mut Context<Self>) -> Div {
        let container = div().flex_shrink_0().flex().flex_col().gap_1().px_2();
        let style = self.style;
        let button = |label: &'static str| {
            div()
                .px(px(5.0))
                .py(px(2.0))
                .rounded(px(style.radius))
                .bg(rgb(style.hover))
                .border_1()
                .border_color(rgb(style.border))
                .text_size(px(10.5))
                .cursor_pointer()
                .text_color(rgb(style.accent))
                .hover(move |s| s.bg(rgb(style.selected)))
                .whitespace_nowrap()
                .child(label)
        };
        let Some(selected) = self.selected_file() else {
            return container;
        };
        let kind = EntryKind::for_file(&selected);
        if kind == EntryKind::LilyPond {
            return container.child(
                button(tr(active_language(), "score.import"))
                    .id("insert-lilypond")
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.stop_preview();
                            cx.emit(ExplorerEvent::Insert(selected.clone()));
                            cx.stop_propagation();
                        }),
                    ),
            );
        }
        if kind == EntryKind::Midi {
            let send_midi_path = selected.clone();
            let insert_midi_path = selected;
            return container.child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_1()
                    .child(
                        button("Load → Drums & Arr")
                            .id("send-midi-to-drums")
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, _, cx| {
                                    this.stop_preview();
                                    cx.emit(ExplorerEvent::SendToDrums(send_midi_path.clone()));
                                    cx.stop_propagation();
                                }),
                            ),
                    )
                    .child(
                        button("Insert on track")
                            .id("insert-midi-track")
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, _, cx| {
                                    this.stop_preview();
                                    cx.emit(ExplorerEvent::Insert(insert_midi_path.clone()));
                                    cx.stop_propagation();
                                }),
                            ),
                    ),
            );
        }
        if kind != EntryKind::Audio {
            return container;
        }
        let path = selected;
        let root = self.selected_root(&path);
        let chosen = root.map_or((60, 0), |value| value.chosen);
        let detect_label = if self.preview.analysing.is_some() {
            "Analyzing…"
        } else {
            "Detect root"
        };
        let detect_path = path.clone();
        let lower_path = path.clone();
        let higher_path = path.clone();
        let load_path = path.clone();
        let drums_path = path.clone();
        let hilo_path = path.clone();
        let phrase_label = if self.preview.phrase && self.preview.path.as_ref() == Some(&path) {
            "Stop phrase"
        } else {
            "Preview with phrase"
        };
        container.child(
            div()
                .flex()
                .flex_wrap()
                .gap_1()
                .child(button(detect_label).id("detect-root").on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        this.detect_root(detect_path.clone(), cx);
                        cx.stop_propagation();
                    }),
                ))
                .child(button("−").id("root-down").on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        this.step_root(lower_path.clone(), -1, cx);
                        cx.stop_propagation();
                    }),
                ))
                .child(button("+").id("root-up").on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        this.step_root(higher_path.clone(), 1, cx);
                        cx.stop_propagation();
                    }),
                ))
                .child(button("+ Drums").id("send-sample-to-drums").on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        this.stop_preview();
                        cx.emit(ExplorerEvent::SendToDrums(drums_path.clone()));
                        cx.stop_propagation();
                    }),
                ))
                .child(button("Use as root").id("load-root").on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        this.stop_preview();
                        cx.emit(ExplorerEvent::LoadRoot(
                            load_path.clone(),
                            chosen.0,
                            chosen.1,
                        ));
                        cx.stop_propagation();
                    }),
                ))
                .when(self.has_phrase, |row| {
                    row.child(button("Add to Thread").id("add-sample-hilo").on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.stop_preview();
                            cx.emit(ExplorerEvent::AddToHilo(
                                hilo_path.clone(),
                                chosen.0,
                                chosen.1,
                            ));
                            cx.notify();
                            cx.stop_propagation();
                        }),
                    ))
                })
                .when(self.has_phrase || self.preview.phrase, |row| {
                    row.child(button(phrase_label).id("preview-phrase").on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            if this.preview.phrase && this.preview.path.as_ref() == Some(&path) {
                                this.stop_preview();
                                cx.notify();
                            } else {
                                cx.emit(ExplorerEvent::PreviewPhrase(
                                    path.clone(),
                                    chosen.0,
                                    chosen.1,
                                ));
                            }
                            cx.stop_propagation();
                        }),
                    ))
                }),
        )
    }
}
