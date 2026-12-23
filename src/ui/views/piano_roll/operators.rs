//! A compact horizontal signal path. The piano roll always edits the dry notes.
use crate::ui::{DawApp, components::button::pill_button, scripting::operators::Edit};
use elevate::musical::clip::MidiClip;
use gpui::{
    Context, Div, MouseButton, MouseDownEvent, component::tooltip::Tooltip, div, prelude::*, px,
    rgb,
};

impl DawApp {
    pub(super) fn open_midi_fx_button(&self, cx: &mut Context<Self>) -> Div {
        let active = self
            .timeline
            .midi_clip
            .as_ref()
            .is_some_and(|c| !c.operators.steps().is_empty());
        pill_button(
            &self.ds,
            if active { "+ FX" } else { "+ MIDI FX" },
            false,
            self.ds.accent,
        )
        .h(px(22.))
        .px_2()
        .flex_shrink_0()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|app, e: &MouseDownEvent, _, cx| {
                if e.click_count == 1 {
                    if !app.explorer_visible() {
                        app.toggle_explorer();
                    }
                    app.explorer
                        .view
                        .update(cx, |view, cx| view.open_midi_bank(cx));
                }
                cx.stop_propagation();
                cx.notify();
            }),
        )
    }
    pub(super) fn midi_fx_strip(&self, clip: &MidiClip, cx: &mut Context<Self>) -> Div {
        let ds = &self.ds;
        let id = clip.id;
        let rack = &clip.operators;
        let button = |s: String, active: bool, edit: Edit, tip: String, cx: &mut Context<Self>| {
            pill_button(ds, s, active, ds.accent)
                .h(px(22.))
                .py_0()
                .px(px(6.))
                .flex_shrink_0()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |app, e: &MouseDownEvent, _, cx| {
                        if e.click_count == 1 {
                            app.edit_midi_fx(id, edit, cx);
                            app.sync_windows(cx);
                        }
                        cx.stop_propagation();
                        cx.notify();
                    }),
                )
                .id(gpui::SharedString::from(format!("mfx-{edit:?}")))
                .tooltip(move |w, cx| Tooltip::new(tip.clone()).build(w, cx))
        };
        let bar = div()
            .flex()
            .items_center()
            .gap_1()
            .h(px(32.))
            .px_1()
            .flex_shrink_0()
            .w_full()
            .min_w_0()
            .bg(rgb(ds.panel_dark))
            .border_b_1()
            .border_color(rgb(ds.border))
            .text_size(px(ds.font_size_xs));
        let pending = rack.pending(clip, self.lua_tools.registry.generation());
        let ready = !pending && rack.result(clip).is_some() && !clip.props.locked;
        if self.lua_tools.fx.print == Some(id) && ready {
            return bar.child(
                div()
                    .id("mfx-print")
                    .flex()
                    .items_center()
                    .gap_1()
                    .overflow_x_scroll()
                    .child(
                        div()
                            .flex_shrink_0()
                            .text_color(rgb(ds.text))
                            .child(self.tr("mfx.where")),
                    )
                    .child(button(
                        self.tr("mfx.copy").into(),
                        true,
                        Edit::Copy,
                        self.tr("mfx.copy_hint").into(),
                        cx,
                    ))
                    .child(
                        button(
                            self.tr("mfx.replace").into(),
                            false,
                            Edit::Replace,
                            self.tr("mfx.replace").into(),
                            cx,
                        )
                        .text_color(rgb(ds.warning)),
                    )
                    .child(button(
                        self.tr("panel.cancel").into(),
                        false,
                        Edit::Cancel,
                        self.tr("panel.cancel").into(),
                        cx,
                    )),
            );
        }
        let count = match rack.result(clip) {
            Some((p, _)) if !pending => format!("{} → {}", clip.notes().len(), p.notes().len()),
            _ if pending => "…".into(),
            _ if rack.error(clip).is_some() => self.tr("mfx.failed").to_string(),
            _ => self.tr("mfx.dry").to_string(),
        };
        let mut list = div()
            .id("midi-fx-chain")
            .flex()
            .items_center()
            .flex_1()
            .min_w_0()
            .gap_1()
            .overflow_x_scroll();
        for (i, s) in rack.steps().iter().enumerate() {
            let active = s.enabled && !rack.bypassed();
            let name = format!("{} {}", if s.enabled { "●" } else { "○" }, s.title);
            let scope = if s.roots.is_empty() {
                self.tr("explorer.scope_clip").to_owned()
            } else {
                format!("{} · {}", self.tr("explorer.scope_notes"), s.roots.len())
            };
            let tip = format!("{} · {scope} · {}", s.title, self.tr("mfx.toggle"));
            list = list.child(
                div()
                    .id(("mfx-step", i))
                    .flex()
                    .items_center()
                    .flex_shrink_0()
                    .rounded(px(4.))
                    .border_1()
                    .border_color(rgb(if active { ds.accent } else { ds.border }))
                    .child(
                        button(name, active, Edit::Toggle(i), tip, cx)
                            .max_w(px(190.))
                            .truncate(),
                    )
                    .when(i > 0, |v| {
                        v.child(button(
                            "‹".into(),
                            false,
                            Edit::Move(i, i - 1),
                            self.tr("mfx.left").into(),
                            cx,
                        ))
                    })
                    .when(i + 1 < rack.steps().len(), |v| {
                        v.child(button(
                            "›".into(),
                            false,
                            Edit::Move(i, i + 1),
                            self.tr("mfx.right").into(),
                            cx,
                        ))
                    })
                    .child(button(
                        "×".into(),
                        false,
                        Edit::Remove(i),
                        self.tr("mfx.remove").into(),
                        cx,
                    )),
            );
        }
        bar.child(button(
            "Bypass".into(),
            rack.bypassed(),
            Edit::Bypass,
            self.tr("mfx.dry").into(),
            cx,
        ))
        .child(list)
        .child(self.open_midi_fx_button(cx))
        .child(
            div()
                .id("mfx-count")
                .flex_shrink_0()
                .text_color(rgb(if rack.error(clip).is_some() {
                    ds.warning
                } else {
                    ds.muted
                }))
                .child(count)
                .tooltip({
                    let message = rack.error(clip).unwrap_or(self.tr("mfx.source")).to_owned();
                    move |w, cx| Tooltip::new(message.clone()).build(w, cx)
                }),
        )
        .when(ready, |v| {
            v.child(button(
                self.tr("mfx.print").into(),
                true,
                Edit::ChoosePrint,
                self.tr("mfx.where").into(),
                cx,
            ))
        })
    }
}
