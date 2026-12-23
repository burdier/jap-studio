use super::{Explorer, ExplorerEvent, ExplorerFilter, ExplorerStyle};
use crate::ui::{
    components::tree::{self, ADD as ADD_FOLDER, AUDIO, CLOSE, FILE, FOLDER, TreeRow},
    i18n::{active_language, tr},
    icons::render_svg_icon,
};
use elevate::explorer::EntryKind;
use gpui::{
    Context, Div, IntoElement, MouseButton, MouseDownEvent, Render, Stateful, Window,
    component::input::Input, div, prelude::*, px, rgb,
};

use std::path::PathBuf;

const PREVIEW_PLAY: &[u8] =
    include_bytes!("../../../assets/icons/toolbar/media-playback-start.svg");
const PREVIEW_STOP: &[u8] = include_bytes!("../../../assets/icons/toolbar/media-playback-stop.svg");
const MIDI: &[u8] = include_bytes!("../../../assets/icons/toolbar/piano.svg");

#[derive(Clone)]
pub(in crate::ui) struct ExplorerSampleDrag {
    pub path: PathBuf,
    style: ExplorerStyle,
}

impl Render for ExplorerSampleDrag {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let icon = match EntryKind::for_file(&self.path) {
            EntryKind::Hydrogen => FILE,
            EntryKind::Midi | EntryKind::LilyPond => MIDI,
            _ => AUDIO,
        };
        div()
            .flex()
            .items_center()
            .gap_2()
            .max_w(px(260.0))
            .px_2()
            .py_1()
            .text_xs()
            .rounded(px(3.0))
            .bg(rgb(self.style.selected))
            .text_color(rgb(self.style.text))
            .child(render_svg_icon(icon, 13.0, self.style.accent))
            .child(
                div().truncate().child(
                    self.path
                        .file_name()
                        .unwrap_or(self.path.as_os_str())
                        .to_string_lossy()
                        .into_owned(),
                ),
            )
    }
}

impl Render for Explorer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.init_search_input(window, cx);
        let lang = active_language();
        let style = self.style;
        let presets = self.filter == ExplorerFilter::Presets;
        if presets && self.presets.language != Some(lang) {
            self.refresh_presets(cx);
        }
        let empty = self.tree.roots().is_empty() && !presets;
        let message = self.save_error.as_ref().or(self.status.as_ref()).cloned();
        let selected = self.selected_index().map(|i| &self.visible_rows()[i]);
        let status = message
            .or_else(|| self.saving.then(|| tr(lang, "explorer.saving").to_string()))
            .or_else(|| self.search_message().map(str::to_string))
            .or_else(|| selected.and_then(|r| r.status.clone()));
        tree::panel("library-explorer", style)
            .track_focus(&self.focus)
            .when(presets, |d| {
                let view = cx.weak_entity();
                let current = self.compact_bank;
                d.child(
                    gpui::canvas(
                        move |bounds, window, _| {
                            let next =
                                (bounds.size.width < px(260.), bounds.size.height < px(430.));
                            if next != current {
                                window.on_next_frame(move |_, cx| {
                                    let _ = view.update(cx, |this, cx| {
                                        if this.compact_bank != next {
                                            this.compact_bank = next;
                                            cx.notify();
                                        }
                                    });
                                });
                            }
                        },
                        |_, _, _, _| {},
                    )
                    .absolute()
                    .size_full(),
                )
            })
            .on_key_down(cx.listener(|this, event, window, cx| this.handle_key(event, window, cx)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    if !this.focus.is_focused(window) {
                        cx.emit(ExplorerEvent::Focused);
                    }
                    window.focus(&this.focus, cx);
                    cx.stop_propagation();
                }),
            )
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
            .child(
                tree::header()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_color(rgb(style.muted))
                            .child(tr(lang, "explorer.header")),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_shrink_0()
                            .items_center()
                            .gap(px(4.0))
                            .child(
                                div()
                                    .id("detach-explorer")
                                    .h(px(20.0))
                                    .min_w(px(22.0))
                                    .px(px(5.0))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded(px(4.0))
                                    .border_1()
                                    .border_color(rgb(style.border))
                                    .cursor_pointer()
                                    .text_size(px(10.5))
                                    .text_color(rgb(style.muted))
                                    .hover(move |s| {
                                        s.bg(rgb(style.selected)).text_color(rgb(style.accent))
                                    })
                                    .child("↗")
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|_, _, _, cx| {
                                            cx.emit(ExplorerEvent::Detach);
                                            cx.stop_propagation();
                                        }),
                                    ),
                            )
                            .child(
                                div()
                                    .id("maximize-explorer")
                                    .h(px(20.0))
                                    .min_w(px(22.0))
                                    .px(px(5.0))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded(px(4.0))
                                    .border_1()
                                    .border_color(rgb(style.border))
                                    .cursor_pointer()
                                    .text_size(px(10.5))
                                    .text_color(rgb(style.muted))
                                    .hover(move |s| {
                                        s.bg(rgb(style.selected)).text_color(rgb(style.accent))
                                    })
                                    .child("⤢")
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|_, _, _, cx| {
                                            cx.emit(ExplorerEvent::Maximize);
                                            cx.stop_propagation();
                                        }),
                                    ),
                            )
                            .child(
                                div()
                                    .id("close-explorer")
                                    .h(px(20.0))
                                    .min_w(px(22.0))
                                    .px(px(5.0))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded(px(4.0))
                                    .border_1()
                                    .border_color(rgb(style.border))
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(rgb(style.selected)))
                                    .child(render_svg_icon(CLOSE, 12.0, style.muted))
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|_, _, _, cx| {
                                            cx.emit(ExplorerEvent::Close);
                                            cx.stop_propagation();
                                        }),
                                    ),
                            ),
                    ),
            )
            .child(self.render_filter_chips(cx))
            .when(!presets, |panel| {
                panel.child(
                    div()
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .gap_2()
                        .px_2()
                        .pb_2()
                        .child(
                            div()
                                .id("add-library")
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .items_center()
                                .gap_1()
                                .py_1()
                                .cursor_pointer()
                                .text_color(rgb(if self.ready && !self.picking {
                                    style.accent
                                } else {
                                    style.muted
                                }))
                                .child(render_svg_icon(ADD_FOLDER, 16.0, style.accent))
                                .child(div().truncate().child(tr(lang, "explorer.add_library")))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, _, cx| this.add_library(cx)),
                                ),
                        )
                        .child(
                            div()
                                .id("refresh-libraries")
                                .py_1()
                                .cursor_pointer()
                                .text_color(rgb(style.muted))
                                .hover(move |s| s.text_color(rgb(style.text)))
                                .child(tr(lang, "explorer.refresh"))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, _, cx| this.refresh(cx)),
                                ),
                        ),
                )
            })
            .when(presets, |panel| panel.child(self.preset_switch(cx)))
            .when(empty, |panel| {
                panel.child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .p_4()
                        .flex()
                        .flex_col()
                        .justify_center()
                        .gap_3()
                        .child(render_svg_icon(ADD_FOLDER, 28.0, style.accent))
                        .child(tr(lang, "explorer.empty.title"))
                        .child(
                            div()
                                .text_color(rgb(style.muted))
                                .child(tr(lang, "explorer.empty.body")),
                        )
                        .child(
                            div()
                                .text_color(rgb(style.muted))
                                .child(tr(lang, "explorer.empty.note")),
                        ),
                )
            })
            .when(!empty, |panel| {
                panel.when_some(self.search.input.as_ref(), |panel, input| {
                    panel.child(
                        div()
                            .px_2()
                            .pb_2()
                            .flex_shrink_0()
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .child(Input::new(input).w_full().cleanable(true)),
                    )
                })
            })
            .when(presets, |panel| panel.child(self.collection_chips(cx)))
            .when(presets && !self.midi_tab, |panel| {
                panel.child(self.preset_list(cx))
            })
            .when(presets && self.midi_tab, |panel| {
                panel.child(self.action_list(cx))
            })
            .when(!empty && !presets, |panel| {
                panel
                    .child(self.render_preview_controls(cx))
                    .child(
                        div()
                            .h(px(23.))
                            .flex_shrink_0()
                            .when_some(self.preview_progress(), |bar, frac| {
                                bar.child(self.render_preview_scrub_bar(frac, cx))
                            }),
                    )
                    .child(tree::list(
                        "library-tree",
                        self.visible_rows().len(),
                        &self.scroll,
                        cx.processor(|this, range: std::ops::Range<usize>, _, cx| {
                            range.map(|index| this.render_row(index, cx)).collect()
                        }),
                    ))
                    .child(if let Some(path) = self.selected_file() {
                        self.render_selected_inspector(path, cx)
                    } else {
                        div()
                            .h(px(if self.inspector_open { 183. } else { 25. }))
                            .flex_shrink_0()
                    })
            })
            .when(!presets, |panel| {
                panel.child(
                    tree::footer(style)
                        .child(self.render_selection_link(selected, status, cx))
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .gap_x(px(6.0))
                                .gap_y(px(1.0))
                                .text_size(px(10.0))
                                .child(
                                    div()
                                        .whitespace_nowrap()
                                        .child(tr(lang, "explorer.hint_drag")),
                                )
                                .child("·")
                                .child(tr(lang, "explorer.hint_insert"))
                                .child("·")
                                .child(tr(lang, "explorer.hint_preview"))
                                .child("·")
                                .child(
                                    div()
                                        .whitespace_nowrap()
                                        .child(tr(lang, "explorer.hint_close")),
                                ),
                        ),
                )
            })
    }
}

impl Explorer {
    fn render_row(&self, index: usize, cx: &mut Context<Self>) -> Stateful<Div> {
        let row = &self.visible_rows()[index];
        let style = self.style;
        let selected = self.selected.as_ref() == Some(&row.entry.path);
        let color = if selected { style.accent } else { style.text };
        let icon = match row.entry.kind {
            EntryKind::Directory => FOLDER,
            EntryKind::Midi | EntryKind::LilyPond => MIDI,
            EntryKind::Audio => AUDIO,
            EntryKind::Other | EntryKind::Hydrogen => FILE,
        };
        let remove_path = row.entry.path.clone();
        tree::row(
            row.entry.path.to_string_lossy().into_owned(),
            style,
            TreeRow {
                depth: row.depth,
                name: &row.entry.name,
                expanded: (row.entry.kind == EntryKind::Directory).then_some(row.expanded),
                selected,
                icon,
                color,
                icon_color: if matches!(row.entry.kind, EntryKind::Midi | EntryKind::LilyPond) {
                    style.accent
                } else {
                    color
                },
                status: row.status.as_deref(),
            },
        )
        .when(selected, |line| {
            line.border_l_2().border_color(rgb(style.accent)).pl(px(6.))
        })
        .when(row.entry.kind.importable(), |line| {
            let drag = ExplorerSampleDrag {
                path: row.entry.path.clone(),
                style,
            };
            line.on_drag(drag, |drag, _, _, cx| cx.new(|_| drag.clone()))
        })
        .when(row.entry.kind.importable(), |line| {
            line.child(self.render_favorite_button(index, row.entry.path.clone(), cx))
        })
        .when(row.entry.kind == EntryKind::Audio, |line| {
            let path = row.entry.path.clone();
            let active = self.preview.path.as_ref() == Some(&path);
            line.child(
                div()
                    .id(("library-preview-sample", index))
                    .ml_1()
                    .size(px(22.0))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(style.radius))
                    .bg(rgb(if active { style.selected } else { style.panel }))
                    .hover(move |s| s.bg(rgb(style.hover)))
                    .cursor_pointer()
                    .child(render_svg_icon(
                        if active { PREVIEW_STOP } else { PREVIEW_PLAY },
                        12.0,
                        style.accent,
                    ))
                    .tooltip(move |window, cx| {
                        gpui::component::tooltip::Tooltip::new(if active {
                            "Stop preview"
                        } else {
                            "Preview sample"
                        })
                        .build(window, cx)
                    })
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            if !this.focus.is_focused(window) {
                                cx.emit(ExplorerEvent::Focused);
                            }
                            window.focus(&this.focus, cx);
                            this.selected = Some(path.clone());
                            this.schedule_profile_analysis(Some(path.clone()), cx);
                            this.toggle_sample_preview(path.clone(), cx);
                            cx.stop_propagation();
                        }),
                    ),
            )
        })
        .when(row.root, |line| {
            line.child(
                div()
                    .id(("forget-library", index))
                    .ml_2()
                    .text_color(rgb(style.muted))
                    .hover(move |s| s.text_color(rgb(style.accent)))
                    .child("Remove")
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            window.focus(&this.focus, cx);
                            this.remove_library(&remove_path, cx);
                            cx.stop_propagation();
                        }),
                    ),
            )
        })
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                if event.click_count <= 2 {
                    this.activate_row(index, event.click_count == 2, cx);
                }
            }),
        )
    }

    fn render_filter_chips(&self, cx: &mut Context<Self>) -> Div {
        let style = self.style;
        let chips = [
            (tr(active_language(), "explorer.all"), ExplorerFilter::All),
            ("Audio", ExplorerFilter::Audio),
            ("MIDI", ExplorerFilter::Midi),
            ("Presets", ExplorerFilter::Presets),
            ("★ Favs", ExplorerFilter::Favorites),
        ];
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(3.0))
            .px_2()
            .pb_1()
            .flex_shrink_0()
            .children(chips.into_iter().map(|(label, filter)| {
                let active = self.filter == filter;
                let id_index = filter as usize;
                div()
                    .id(("explorer-filter", id_index))
                    .h(px(20.0))
                    .px(px(4.0))
                    .flex()
                    .items_center()
                    .rounded(px(style.radius))
                    .cursor_pointer()
                    .text_size(px(11.))
                    .bg(rgb(if active { style.selected } else { style.panel }))
                    .text_color(rgb(if active { style.accent } else { style.muted }))
                    .border_1()
                    .border_color(rgb(if active { style.accent } else { style.border }))
                    .hover(move |s| s.bg(rgb(style.hover)))
                    .child(label)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            window.focus(&this.focus, cx);
                            this.set_filter(filter, cx);
                            cx.stop_propagation();
                        }),
                    )
            }))
    }

    fn render_favorite_button(
        &self,
        index: usize,
        path: PathBuf,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let style = self.style;
        let starred = self.is_favorite(&path);
        div()
            .id(("library-favorite-item", index))
            .ml_1()
            .size(px(20.0))
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(style.radius))
            .cursor_pointer()
            .text_xs()
            .text_color(rgb(if starred { style.accent } else { style.muted }))
            .hover(move |s| s.bg(rgb(style.hover)))
            .child(if starred { "★" } else { "☆" })
            .tooltip(move |window, cx| {
                gpui::component::tooltip::Tooltip::new(if starred {
                    "Remove from favorites"
                } else {
                    "Add to favorites"
                })
                .build(window, cx)
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, window, cx| {
                    if !this.focus.is_focused(window) {
                        cx.emit(ExplorerEvent::Focused);
                    }
                    window.focus(&this.focus, cx);
                    this.toggle_favorite(path.clone(), cx);
                    cx.stop_propagation();
                }),
            )
    }
}
