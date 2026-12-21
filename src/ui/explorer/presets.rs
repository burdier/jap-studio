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

#[derive(Default)]
pub(super) struct Bank {
    entries: Vec<Preset>,
    visible: Vec<usize>,
    current: usize,
    scroll: UniformListScrollHandle,
    task: Option<Task<()>>,
}
impl Explorer {
    pub(in crate::ui) fn refresh_presets(&mut self, cx: &mut Context<Self>) {
        if self.filter != ExplorerFilter::Presets {
            return;
        }
        let work = cx.background_spawn(async { library::scan() });
        self.presets.task = Some(cx.spawn(async move |this, cx| {
            let entries = work.await;
            let _ = this.update(cx, |this, cx| {
                this.presets.entries = entries;
                this.presets.task = None;
                this.filter_presets(cx);
            });
        }));
    }
    pub(super) fn filter_presets(&mut self, cx: &mut Context<Self>) {
        let b = &mut self.presets;
        b.visible = b
            .entries
            .iter()
            .enumerate()
            .filter_map(|(i, p)| {
                let name = format!(
                    "{} {} {}",
                    p.name,
                    p.category,
                    if p.category.starts_with("Grain") {
                        "granular"
                    } else {
                        ""
                    }
                )
                .to_lowercase();
                self.search
                    .query
                    .split_whitespace()
                    .all(|q| name.contains(q))
                    .then_some(i)
            })
            .collect();
        b.current = 0;
        b.scroll.scroll_to_item(0, ScrollStrategy::Top);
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
            .child(div().px_2().py_1().text_color(rgb(s.muted)).child(format!(
                "{} · {}",
                tr(lang, "explorer.fx_bank"),
                b.visible.len()
            )))
            .child(tree::list(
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
                            Some(
                                div()
                                    .id(("preset", idx))
                                    .h(px(43.))
                                    .w_full()
                                    .flex()
                                    .flex_col()
                                    .justify_center()
                                    .px_2()
                                    .bg(rgb(if active { s.selected } else { s.panel }))
                                    .hover(move |v| v.bg(rgb(s.hover)))
                                    .cursor_pointer()
                                    .child(
                                        div()
                                            .text_color(rgb(if active { s.accent } else { s.text }))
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
            ))
            .when(!b.visible.is_empty(), |d| {
                d.child(
                    tree::footer(s)
                        .child(
                            div().flex().flex_wrap().gap_1().children(
                                [(false, tr(lang, "explorer.load_fx")), (true, "+ Synth")]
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
                        .child(
                            div()
                                .text_size(px(10.5))
                                .text_color(rgb(s.muted))
                                .child(tr(lang, "explorer.preset_tip")),
                        ),
                )
            })
    }
}
