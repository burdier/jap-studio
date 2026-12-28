use super::{Explorer, ExplorerEvent, ExplorerFilter};
use crate::ui::{
    components::tree,
    fx::library::{self, Preset},
    i18n::{active_language, tr},
};
use gpui::{
    AppContext, Context, IntoElement, MouseButton, MouseDownEvent, ScrollStrategy, Task,
    UniformListScrollHandle, div, prelude::*, px, rgb,
};

#[derive(Clone)]
pub(in crate::ui) struct PresetDrag(pub Preset, tree::TreeStyle);
impl gpui::Render for PresetDrag {
    fn render(&mut self, _: &mut gpui::Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .gap_2()
            .px_3()
            .py_1()
            .bg(rgb(self.1.panel))
            .rounded(px(4.))
            .border_1()
            .border_color(rgb(self.1.accent))
            .child(div().text_color(rgb(self.1.accent)).child("FX"))
            .child(
                div()
                    .text_color(rgb(self.1.text))
                    .child(self.0.name.clone()),
            )
    }
}
#[derive(Default)]
pub(super) struct Bank {
    pub(super) language: Option<crate::ui::i18n::Language>,
    entries: Vec<Preset>,
    visible: Vec<usize>,
    current: usize,
    scroll: UniformListScrollHandle,
    task: Option<Task<()>>,
}
impl Bank {
    fn selected_key(&self) -> Option<(String, String)> {
        let preset = self.entries.get(*self.visible.get(self.current)?)?;
        Some((preset.category.clone(), preset.name.clone()))
    }
}
impl Explorer {
    pub(in crate::ui) fn refresh_presets(&mut self, cx: &mut Context<Self>) {
        if self.filter != ExplorerFilter::Presets {
            return;
        }
        self.presets.language = Some(active_language());
        let work = cx.background_spawn(async { library::scan() });
        self.presets.task = Some(cx.spawn(async move |this, cx| {
            let entries = work.await;
            let _ = this.update(cx, |this, cx| {
                let selected = this.presets.selected_key();
                this.presets.entries = entries;
                this.presets.task = None;
                if this.filter == ExplorerFilter::Presets {
                    this.filter_presets_keep(selected, cx);
                }
            });
        }));
    }
    pub(super) fn filter_presets(&mut self, cx: &mut Context<Self>) {
        if self.midi_tab {
            return self.filter_actions(cx);
        }
        self.filter_presets_keep(self.presets.selected_key(), cx);
    }
    fn filter_presets_keep(&mut self, selected: Option<(String, String)>, cx: &mut Context<Self>) {
        let query = super::actions::normalized(&self.search.query);
        let b = &mut self.presets;
        b.visible = b
            .entries
            .iter()
            .enumerate()
            .filter_map(|(i, p)| {
                if !self.sound_group.is_empty() && p.collection() != self.sound_group {
                    return None;
                }
                let name = super::actions::normalized(&format!(
                    "{} {} {} {}",
                    p.name,
                    p.category,
                    p.aliases().join(" "),
                    if p.category.starts_with("Grain") {
                        "granular"
                    } else {
                        ""
                    }
                ));
                query
                    .split_whitespace()
                    .all(|q| name.contains(q))
                    .then_some(i)
            })
            .collect();
        b.current = selected
            .and_then(|(category, name)| {
                b.visible.iter().position(|&i| {
                    let entry = &b.entries[i];
                    entry.category == category
                        && (entry.name == name || entry.aliases().contains(&name.as_str()))
                })
            })
            .unwrap_or(0);
        b.scroll.scroll_to_item(b.current, ScrollStrategy::Nearest);
        cx.notify();
    }
    fn choose_preset(&self, synth: bool, cx: &mut Context<Self>) {
        if let Some(&i) = self.presets.visible.get(self.presets.current) {
            cx.emit(ExplorerEvent::Preset(
                self.presets.entries[i].clone(),
                synth,
            ));
        }
    }
    pub(super) fn preset_key(&mut self, key: &str, held: bool, cx: &mut Context<Self>) {
        if self.midi_tab {
            return self.action_key(key, held, cx);
        }
        let b = &mut self.presets;
        match key {
            "enter" if !held => return self.choose_preset(false, cx),
            "up" => b.current = b.current.saturating_sub(1),
            "down" => b.current = (b.current + 1).min(b.visible.len().saturating_sub(1)),
            _ => return,
        }
        b.scroll.scroll_to_item(b.current, ScrollStrategy::Nearest);
        cx.notify();
    }
    pub(super) fn preset_list(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let s = self.style;
        let lang = active_language();
        let b = &self.presets;
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .when(!self.compact_bank.1, |d| {
                d.child(div().px_2().py_1().text_color(rgb(s.muted)).child(format!(
                    "{} · {}",
                    tr(lang, "explorer.fx_bank"),
                    b.visible.len()
                )))
            })
            .when(b.visible.is_empty(), |v| {
                v.child(
                    div()
                        .px_2()
                        .text_color(rgb(s.muted))
                        .child(tr(lang, "explorer.no_match")),
                )
            })
            .child(
                tree::list(
                    "fx-preset-bank",
                    b.visible.len(),
                    &b.scroll,
                    cx.processor(|this, range: std::ops::Range<usize>, _, cx| {
                        range
                            .filter_map(|idx| {
                                let b = &this.presets;
                                let p = b.entries.get(*b.visible.get(idx)?)?;
                                let s = this.style;
                                let active = idx == b.current;
                                let hint = format!(
                                    "{} · {}\n{}",
                                    p.name,
                                    p.category,
                                    tr(active_language(), "explorer.preset_tip")
                                );
                                Some(
                                    div()
                                        .id(("preset", idx))
                                        .on_drag(PresetDrag(p.clone(), s), |d, _, _, cx| {
                                            cx.new(|_| d.clone())
                                        })
                                        .tooltip(move |w, cx| {
                                            gpui::component::tooltip::Tooltip::new(hint.clone())
                                                .build(w, cx)
                                        })
                                        .h(px(43.))
                                        .w_full()
                                        .flex()
                                        .flex_col()
                                        .justify_center()
                                        .px_2()
                                        .bg(rgb(if active { s.selected } else { s.panel }))
                                        .hover(move |v| {
                                            v.bg(rgb(if active { s.selected } else { s.hover }))
                                        })
                                        .cursor_pointer()
                                        .child(
                                            div()
                                                .text_color(rgb(if active {
                                                    s.accent
                                                } else {
                                                    s.text
                                                }))
                                                .truncate()
                                                .child(p.name.clone()),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(10.5))
                                                .text_color(rgb(s.muted))
                                                .truncate()
                                                .child(p.category.clone()),
                                        )
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(move |this, e: &MouseDownEvent, w, cx| {
                                                w.focus(&this.focus, cx);
                                                this.presets.current = idx;
                                                if e.click_count == 2 {
                                                    this.choose_preset(false, cx);
                                                }
                                                cx.notify();
                                            }),
                                        ),
                                )
                            })
                            .collect()
                    }),
                )
                .min_h_0(),
            )
            .when(!b.visible.is_empty(), |d| {
                d.child(
                    tree::footer(s)
                        .child(
                            div().flex().flex_wrap().gap_1().children(
                                [(false, tr(lang, "explorer.load_fx")), (true, "+ Vitalis")]
                                    .into_iter()
                                    .map(|(synth, title)| {
                                        div()
                                            .id(("preset-apply", synth as usize))
                                            .rounded(px(s.radius))
                                            .px_2()
                                            .py_1()
                                            .bg(rgb(s.selected))
                                            .text_color(rgb(s.accent))
                                            .hover(move |d| d.text_color(rgb(s.text)))
                                            .cursor_pointer()
                                            .child(title)
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(
                                                    move |this, e: &MouseDownEvent, _, cx| {
                                                        if e.click_count == 1 {
                                                            this.choose_preset(synth, cx);
                                                        }
                                                        cx.stop_propagation();
                                                    },
                                                ),
                                            )
                                    }),
                            ),
                        )
                        .when(!self.compact_bank.1, |d| {
                            d.child(
                                div()
                                    .text_size(px(10.5))
                                    .text_color(rgb(s.muted))
                                    .child(tr(lang, "explorer.preset_tip")),
                            )
                        }),
                )
            })
    }
}
