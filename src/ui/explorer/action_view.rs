use super::{
    Explorer, ExplorerEvent,
    actions::{Action, group_key},
};
use crate::ui::{
    components::tree,
    i18n::{active_language, tr},
    icons::render_svg_icon,
    scripting::MidiScope,
};
use gpui::{
    Context, Div, FontWeight, MouseButton, MouseDownEvent, component::tooltip::Tooltip, div,
    prelude::*, px, rgb,
};

impl Explorer {
    pub(super) fn preset_switch(&self, cx: &mut Context<Self>) -> Div {
        let s = self.style;
        let lang = active_language();
        let refresh = tr(lang, "explorer.refresh");
        div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap_1()
            .px_2()
            .pb_1()
            .children(
                [
                    (false, tree::EFFECT, "explorer.sound"),
                    (true, tree::INSTRUMENT, "explorer.midi_actions"),
                ]
                .into_iter()
                .map(|(midi, icon, key)| {
                    let active = midi == self.midi_tab;
                    let ink = if active { s.accent } else { s.muted };
                    div()
                        .id(("presets-section", midi as usize))
                        .flex_1()
                        .min_w_0()
                        .h(px(26.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .gap_1()
                        .rounded(px(s.radius))
                        .text_color(rgb(ink))
                        .font_weight(FontWeight::SEMIBOLD)
                        .bg(rgb(if active { s.selected } else { s.panel }))
                        .hover(move |d| d.bg(rgb(s.hover)))
                        .cursor_pointer()
                        .child(render_svg_icon(icon, 14., ink))
                        .child(div().min_w_0().truncate().child(if self.compact_bank.0 {
                            if midi { "MIDI FX" } else { "FX" }
                        } else {
                            tr(lang, key)
                        }))
                        .tooltip(move |w, cx| Tooltip::new(tr(lang, key)).build(w, cx))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, window, cx| {
                                window.focus(&this.focus, cx);
                                this.midi_tab = midi;
                                this.filter_presets(cx);
                                // The host owns the selection and the Lua tool registry.
                                cx.emit(ExplorerEvent::Focused);
                                cx.stop_propagation();
                            }),
                        )
                }),
            )
            .child(
                div()
                    .id("preset-refresh")
                    .px_1()
                    .cursor_pointer()
                    .text_color(rgb(s.muted))
                    .hover(move |v| v.text_color(rgb(s.text)))
                    .child("↻")
                    .tooltip(move |w, cx| Tooltip::new(refresh).build(w, cx))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, e: &MouseDownEvent, _, cx| {
                            if e.click_count == 1 {
                                if this.midi_tab {
                                    cx.emit(ExplorerEvent::ReloadTools);
                                } else {
                                    this.refresh_presets(cx);
                                }
                            }
                        }),
                    ),
            )
    }

    pub(super) fn collection_chips(&self, cx: &mut Context<Self>) -> Div {
        let s = self.style;
        let (groups, selected) = if self.midi_tab {
            (
                ["", "harmony", "rhythm", "expression", "tools"],
                self.actions.group,
            )
        } else {
            (
                ["", "saved", "creative", "racks", "devices"],
                self.sound_group,
            )
        };
        div()
            .flex()
            .flex_shrink_0()
            .flex_wrap()
            .px_2()
            .pb_1()
            .gap(px(2.))
            .children(groups.into_iter().enumerate().map(|(i, group)| {
                let active = group == selected;
                div()
                    .id(("preset-collection", i))
                    .px(px(5.))
                    .h(px(20.))
                    .rounded(px(s.radius))
                    .flex()
                    .items_center()
                    .text_size(px(10.5))
                    .cursor_pointer()
                    .text_color(rgb(if active { s.accent } else { s.muted }))
                    .bg(rgb(if active { s.selected } else { s.panel }))
                    .hover(move |v| v.bg(rgb(s.hover)))
                    .child(tr(active_language(), group_key(group)))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, w, cx| {
                            w.focus(&this.focus, cx);
                            if this.midi_tab {
                                this.actions.group = group;
                            } else {
                                this.sound_group = group;
                            }
                            this.filter_presets(cx);
                            cx.stop_propagation();
                        }),
                    )
            }))
    }

    pub(super) fn action_list(&self, cx: &mut Context<Self>) -> Div {
        let s = self.style;
        let lang = active_language();
        let b = &self.actions;
        let mut pane = div().flex().flex_col().flex_1().min_h_0();
        let Some(item) = b.selected() else {
            return pane.child(
                div()
                    .p_2()
                    .text_color(rgb(s.muted))
                    .child(tr(lang, "explorer.no_match")),
            );
        };
        let enabled = item.action.enabled(self.action_scope);
        let journey = item.action.journey().is_some();
        let scope = match self.action_scope {
            MidiScope::NewClip(_) if journey => tr(lang, "explorer.journey_new").to_string(),
            MidiScope::NewClip(_) => tr(lang, "explorer.need_clip").to_string(),
            MidiScope::Blank if journey => tr(lang, "explorer.scope_clip").to_string(),
            MidiScope::Blank => tr(lang, "explorer.need_notes").to_string(),
            MidiScope::Empty => tr(lang, "explorer.need_clip").to_string(),
            MidiScope::Locked => tr(lang, "explorer.locked").to_string(),
            MidiScope::Clip if journey => tr(lang, "explorer.journey_clip").to_string(),
            MidiScope::Selection(n) if journey => {
                format!("{} · {n}", tr(lang, "explorer.journey_rhythm"))
            }
            MidiScope::Clip if item.action.needs_notes() => {
                tr(lang, "explorer.need_notes").to_string()
            }
            MidiScope::Clip => tr(lang, "explorer.scope_clip").to_string(),
            MidiScope::Selection(n) => format!("{} · {n}", tr(lang, "explorer.scope_notes")),
        };
        let label = if journey {
            tr(lang, "explorer.insert_midi")
        } else if matches!(item.action, Action::Tool(_, true)) {
            tr(lang, "explorer.configure_action")
        } else {
            tr(lang, "mfx.add")
        };
        pane = pane
            .when(!self.compact_bank.1, |d| {
                d.child(div().px_2().py_1().text_color(rgb(s.muted)).child(format!(
                    "{} · {}",
                    tr(lang, "explorer.midi_actions"),
                    b.visible.len()
                )))
            })
            .child(
                tree::list(
                    "midi-actions",
                    b.visible.len(),
                    &b.scroll,
                    cx.processor(|this, range: std::ops::Range<usize>, _, cx| {
                        range
                            .filter_map(|idx| {
                                let b = &this.actions;
                                let row = b.entries.get(*b.visible.get(idx)?)?;
                                let s = this.style;
                                let selected = idx == b.current;
                                let ink = if selected { s.accent } else { s.text };
                                let hint = format!("{} · {}", row.name, row.detail);
                                Some(
                                    div()
                                        .id(("action-preset", idx))
                                        .h(px(42.))
                                        .w_full()
                                        .px_2()
                                        .flex()
                                        .flex_col()
                                        .justify_center()
                                        .border_l_2()
                                        .border_color(rgb(if selected {
                                            s.accent
                                        } else {
                                            s.panel
                                        }))
                                        .bg(rgb(if selected { s.selected } else { s.panel }))
                                        .hover(move |v| {
                                            v.bg(rgb(if selected { s.selected } else { s.hover }))
                                        })
                                        .cursor_pointer()
                                        .child(
                                            div()
                                                .truncate()
                                                .text_color(rgb(ink))
                                                .child(row.name.clone()),
                                        )
                                        .child(
                                            div()
                                                .truncate()
                                                .text_size(px(10.5))
                                                .text_color(rgb(s.muted))
                                                .child(row.detail.clone()),
                                        )
                                        .tooltip(move |w, cx| {
                                            Tooltip::new(hint.clone()).build(w, cx)
                                        })
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(move |this, e: &MouseDownEvent, w, cx| {
                                                w.focus(&this.focus, cx);
                                                let repeat = idx == this.actions.current
                                                    && e.click_count == 2;
                                                this.actions.current = idx;
                                                if repeat {
                                                    this.choose_action(cx);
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
            );
        pane.child(
            tree::footer(s)
                .gap(px(4.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .text_color(rgb(s.text))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(item.name.clone()),
                        )
                        .when(
                            journey
                                && matches!(
                                    self.action_scope,
                                    MidiScope::Clip | MidiScope::Selection(_)
                                ),
                            |row| {
                                row.child(
                                    div()
                                        .id("journey-as-fx")
                                        .flex_shrink_0()
                                        .cursor_pointer()
                                        .px_1()
                                        .text_color(rgb(s.muted))
                                        .hover(move |v| v.text_color(rgb(s.accent)))
                                        .child(tr(lang, "mfx.add"))
                                        .tooltip(move |w, cx| {
                                            Tooltip::new(tr(lang, "mfx.source")).build(w, cx)
                                        })
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(move |this, e: &MouseDownEvent, w, cx| {
                                                if e.click_count == 1 {
                                                    w.focus(&this.focus, cx);
                                                    this.choose_operator(cx);
                                                }
                                                cx.stop_propagation();
                                            }),
                                        ),
                                )
                            },
                        )
                        .child(
                            div()
                                .id("apply-midi-action")
                                .flex_shrink_0()
                                .px_2()
                                .h(px(23.))
                                .flex()
                                .items_center()
                                .rounded(px(s.radius))
                                .bg(rgb(s.selected))
                                .text_color(rgb(s.accent))
                                .child(label)
                                .when(enabled, |d| {
                                    d.cursor_pointer()
                                        .hover(move |v| v.text_color(rgb(s.text)))
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(|this, e: &MouseDownEvent, w, cx| {
                                                if e.click_count == 1 {
                                                    w.focus(&this.focus, cx);
                                                    this.choose_action(cx);
                                                }
                                                cx.stop_propagation();
                                            }),
                                        )
                                })
                                .when(!enabled, |d| d.opacity(0.5)),
                        ),
                )
                .when(!self.compact_bank.1, |d| {
                    d.child(
                        div()
                            .line_height(px(14.))
                            .h(px(28.))
                            .overflow_hidden()
                            .child(item.detail.clone()),
                    )
                })
                .child(
                    div()
                        .text_color(rgb(if enabled { s.accent } else { s.text }))
                        .child(scope),
                )
                .when(enabled && !self.compact_bank.1, |v| {
                    v.child(div().truncate().child(self.target_name.clone()))
                }),
        )
    }
}
