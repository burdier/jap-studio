//! A Thread routes MIDI before the per-track audio chains.
use super::*;
use crate::ui::fx::ThreadDraft;
use elevate::musical::track::{HiloMode, Track};

impl DawApp {
    pub(super) fn render_rack_hilo_strip(
        &self,
        group_id: TrackId,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<Div> {
        let ds = &self.ds;
        let branches = self
            .tracks
            .iter()
            .enumerate()
            .filter(|(_, child)| child.parent == Some(group_id));
        div()
            .flex_shrink_0()
            .flex()
            .id(("thread-mix", group_id.0))
            .overflow_x_scroll()
            .items_center()
            .gap(px(5.0))
            .px(px(10.0))
            .py(px(4.0))
            .bg(rgb(ds.panel_dark))
            .border_b_1()
            .border_color(rgb(ds.frame_border()))
            .child(
                div()
                    .text_size(px(ds.caption()))
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(ds.focus_ink()))
                    .child("THREAD MIX"),
            )
            .children(branches.map(|(index, branch)| {
                let level = self.track_levels.get(index).copied().unwrap_or(75);
                let muted = branch.muted;
                div()
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .px(px(6.0))
                    .py(px(2.0))
                    .rounded(px(ds.radius_sm))
                    .bg(rgb(ds.panel))
                    .border_1()
                    .border_color(rgb(ds.frame_border()))
                    .text_size(px(ds.caption()))
                    .child(
                        div()
                            .cursor_pointer()
                            .text_color(rgb(ds.text))
                            .child(branch.name.to_string())
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, _, cx| {
                                    this.select_track(index, false, false);
                                    cx.stop_propagation();
                                    cx.notify();
                                }),
                            ),
                    )
                    .child(div().text_color(rgb(ds.muted)).child(format!("{level}%")))
                    .child(
                        div()
                            .cursor_pointer()
                            .text_color(rgb(ds.accent))
                            .child("−")
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, _, cx| {
                                    this.set_track_level(index, level - 5);
                                    cx.stop_propagation();
                                    cx.notify();
                                }),
                            ),
                    )
                    .child(
                        div()
                            .cursor_pointer()
                            .text_color(rgb(ds.accent))
                            .child("+")
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, _, cx| {
                                    this.set_track_level(index, level + 5);
                                    cx.stop_propagation();
                                    cx.notify();
                                }),
                            ),
                    )
                    .child(
                        div()
                            .cursor_pointer()
                            .text_color(rgb(if muted { ds.muted } else { ds.success }))
                            .child(if muted { "OFF" } else { "ON" })
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, _, cx| {
                                    this.toggle_track_mute(index);
                                    cx.stop_propagation();
                                    cx.notify();
                                }),
                            ),
                    )
            }))
    }

    pub(super) fn thread_button(&self, track: &Track, cx: &mut Context<Self>) -> Div {
        let ds = &self.ds;
        let mode = self.thread_bus(track).and_then(|bus| bus.hilo);
        let open = self.fx.thread.as_ref().is_some_and(|d| d.owner == track.id);
        flat_control(ds, mode.is_some() || open, ds.focus_ink())
            .h(px(22.))
            .px(px(8.))
            .text_size(px(ds.caption()))
            .text_color(rgb(ds.text))
            .child(match mode {
                None => "+ Thread",
                Some(HiloMode::Layer) => "Thread · Together",
                Some(HiloMode::RoundRobin) => "Thread · Alternate",
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.toggle_thread_editor();
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
    }

    pub(super) fn thread_card(&self, draft: &ThreadDraft, cx: &mut Context<Self>) -> Div {
        let ds = &self.ds;
        let owner = draft.owner;
        let count = draft.members.len();
        let button = |active, label: &'static str| {
            flat_control(ds, active, ds.focus_ink())
                .h(px(22.))
                .px(px(8.))
                .child(label)
        };
        let bus = self.tracks.iter().find(|t| Some(t.id) == draft.group);
        let candidates: Vec<_> = self
            .tracks
            .iter()
            .enumerate()
            .filter(|(_, t)| ThreadDraft::eligible(t, draft.group))
            .collect();
        device_card(ds, true, true)
            .w(px(310.))
            .p(px(8.))
            .gap(px(5.))
            .text_size(px(11.))
            .text_color(rgb(ds.text))
            .child(
                div()
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(ds.focus_ink()))
                    .flex()
                    .items_center()
                    .justify_between()
                    .child("MIDI THREAD")
                    .child(format!("{count} selected")),
            )
            .child(
                div().flex().gap(px(4.)).children(
                    [
                        (HiloMode::RoundRobin, "Alternate notes"),
                        (HiloMode::Layer, "Play together"),
                    ]
                    .into_iter()
                    .map(|(mode, label)| {
                        button(draft.mode == mode, label).on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                if let Some(draft) = &mut this.fx.thread {
                                    draft.mode = mode;
                                }
                                cx.notify();
                            }),
                        )
                    }),
                ),
            )
            .child(
                div()
                    .text_color(rgb(ds.muted))
                    .text_size(px(ds.caption()))
                    .truncate()
                    .child(match bus {
                        Some(bus) => format!("Shared bus · {}", bus.name),
                        None => "Choose instruments to share MIDI input".into(),
                    }),
            )
            .child(
                div()
                    .id(("thread-members", owner.0))
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .when(candidates.len() < 2, |list| {
                        list.child(
                            div()
                                .text_color(rgb(ds.muted))
                                .child("Add another ungrouped instrument track to link it here."),
                        )
                    })
                    .children(candidates.into_iter().map(|(i, t)| {
                        let id = t.id;
                        let checked = draft.members.contains(&id);
                        let fixed = id == owner;
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .h(px(24.))
                            .when(checked, |row| {
                                row.bg(rgb(blend_color(ds.panel_dark, ds.focus_ink(), 12)))
                            })
                            .px(px(5.))
                            .rounded(px(ds.radius_sm))
                            .text_color(rgb(if checked { ds.focus_ink() } else { ds.text }))
                            .child(if checked { "✓" } else { "○" })
                            .child(div().flex_1().truncate().child(format!(
                                "{} · {}",
                                i + 1,
                                t.name
                            )))
                            .when(fixed, |row| row.child("Current track"))
                            .when(!fixed, |row| {
                                row.cursor_pointer()
                                    .hover(|s| s.bg(rgb(ds.panel_hover)))
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, _, _, cx| {
                                            if let Some(draft) = &mut this.fx.thread {
                                                if draft.members.contains(&id) {
                                                    draft.members.retain(|m| *m != id);
                                                } else {
                                                    draft.members.push(id);
                                                }
                                            }
                                            cx.notify();
                                        }),
                                    )
                            })
                    })),
            )
            .child(
                div()
                    .flex()
                    .gap(px(4.))
                    .flex_wrap()
                    .child(
                        button(count >= 2, if count < 2 { "Choose 2+" } else { "Apply" })
                            .when(count < 2, |b| b.opacity(0.55).cursor_default())
                            .when(count >= 2, |b| {
                                b.on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, _, cx| {
                                        this.apply_thread_editor();
                                        cx.notify();
                                    }),
                                )
                            }),
                    )
                    .child(button(false, "Cancel").on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.fx.thread = None;
                            cx.notify();
                        }),
                    ))
                    .when_some(bus.filter(|t| t.hilo.is_some()), |row, bus| {
                        let id = bus.id;
                        if id != owner {
                            return row.child(button(false, "Bus FX").on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, _, cx| {
                                    if let Some(index) = this.tracks.iter().position(|t| t.id == id)
                                    {
                                        this.select_track(index, false, false);
                                    }
                                    cx.notify();
                                }),
                            ));
                        }
                        row.when(bus.hilo == Some(HiloMode::RoundRobin), |row| {
                            row.child(button(false, "Order…").on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _, window, cx| {
                                    if let Some(entry) =
                                        elevate::catalog::find("action.track.hilo.rule")
                                    {
                                        this.activate_catalog_entry(entry, window, cx);
                                    }
                                }),
                            ))
                        })
                        .child(button(false, "To folder").on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                this.fx.thread = None;
                                this.set_hilo_mode(None);
                                cx.notify();
                            }),
                        ))
                    }),
            )
    }
}
