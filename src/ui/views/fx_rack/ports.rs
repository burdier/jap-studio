//! Root rack patch bay. Cables run behind the sockets, in the same scrolling coordinate space.
mod backdrop;
mod midi;
mod paint;
use super::*;
use crate::{
    audio::vst3::Bus,
    ui::{
        components::meter::format_peak_db,
        fx::wires::{Action, Editor},
    },
};
use elevate::musical::{
    fx::wiring::{INPUT, OUTPUT, Pin},
    track::TrackDevice,
};
use gpui::{DragMoveEvent, Render, Window};
use std::collections::BTreeMap;

const CARD: f32 = 196.;
const GAP: f32 = 116.;
const TOP: f32 = 39.;
const FIRST: f32 = 60.;
const ROW: f32 = 24.;

fn x(i: usize) -> f32 {
    18. + i as f32 * (CARD + GAP)
}
// Paired jackets stay stable across themes and cable edits. A mult gets a
// distinct pair on each branch so it can be followed back to its socket.
fn paint_color(from: Pin, to: Option<Pin>) -> u32 {
    const PAIRS: [[u32; 2]; 6] = [
        [0xff5032, 0x227ef4],
        [0x00b785, 0x9b59f5],
        [0xffaf13, 0x00bdce],
        [0xf74394, 0x555dfa],
        [0x73bd21, 0xe34b42],
        [0xff7319, 0x188bbd],
    ];
    let pair = match to {
        Some(Pin(OUTPUT, _, _)) if from.0 == INPUT => 3,
        Some(Pin(_, bus, _)) if bus != 0 => 1,
        Some(Pin(dest, _, _)) if dest != OUTPUT && dest > from.0.saturating_add(1) => 2,
        _ => usize::from(from.0) * 2 + usize::from(from.1),
    };
    PAIRS[(pair + usize::from(from.2 / 2)) % PAIRS.len()][usize::from(from.2 % 2)]
}
#[derive(Clone)]
struct Plug(TrackId, Pin, u32);
impl Render for Plug {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size(px(12.))
            .rounded_full()
            .bg(rgb(self.2))
            .border_2()
            .border_color(rgb(0xffffff))
    }
}
struct Socket {
    pin: Pin,
    label: String,
    tip: String,
}
fn sockets(id: u8, buses: &[Bus]) -> Vec<Socket> {
    let mut rows = vec![];
    for bus in buses {
        for channel in 0..bus.channels {
            let ch = match bus.channels {
                1 => "M".to_owned(),
                2 => {
                    if channel == 0 {
                        "L".into()
                    } else {
                        "R".into()
                    }
                }
                _ => format!("{}", channel + 1),
            };
            let short = if bus.index == 0 {
                "Main".to_owned()
            } else if bus.name.to_lowercase().contains("side") {
                "SC".into()
            } else {
                let name = bus
                    .name
                    .trim_start_matches("stereo_")
                    .trim_start_matches("mono_");
                if !name.is_empty() && name.chars().count() <= 7 {
                    name.to_owned()
                } else {
                    format!("Aux {}", bus.index)
                }
            };
            rows.push(Socket {
                pin: Pin(id, bus.index, channel),
                label: format!("{short} · {ch}"),
                tip: format!("{} · {} · {}", bus.name, bus.index + 1, ch),
            });
        }
    }
    rows
}
impl DawApp {
    fn socket(
        &self,
        e: &Editor,
        s: Socket,
        output: bool,
        row: usize,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let ds = &self.ds;
        let pin = s.pin;
        let track = e.track;
        let wire = e
            .draft
            .0
            .iter()
            .find(|c| if output { c.0 == pin } else { c.1 == pin });
        let linked = wire.is_some();
        let active = output && e.pick == Some(pin);
        let color = wire.map_or_else(|| paint_color(pin, None), |c| paint_color(c.0, Some(c.1)));
        let jack = div()
            .flex()
            .items_center()
            .justify_center()
            .size(px(14.))
            .rounded_full()
            .bg(rgb(if active { ds.text } else { ds.panel_dark }))
            .border_2()
            .border_color(rgb(color))
            .child(
                div()
                    .size(px(if linked || active { 7. } else { 4. }))
                    .rounded_full()
                    .bg(rgb(if linked || active { color } else { ds.muted })),
            );
        let tip = s.tip;
        let hover = blend_color(ds.panel, color, 15);
        let label = div()
            .text_size(px(11.))
            .text_color(rgb(if linked { ds.text } else { ds.muted }))
            .child(s.label);
        let r = div()
            .id(gpui::SharedString::from(format!(
                "pin-{}-{}-{row}",
                pin.0, output
            )))
            .absolute()
            .top(px(FIRST + row as f32 * ROW - ROW / 2.))
            .w(px(CARD / 2. - 2.))
            .h(px(ROW))
            .flex()
            .items_center()
            .gap(px(6.))
            .px(px(6.))
            .rounded(px(5.))
            .cursor_pointer()
            .when(linked, |r| {
                r.child(
                    div()
                        .absolute()
                        .top(px(ROW / 2. - 2.5))
                        .w(px(10.))
                        .h(px(5.))
                        .when(output, |v| v.right(px(-2.)))
                        .when(!output, |v| v.left(px(-2.)))
                        .bg(rgb(color)),
                )
            })
            .hover(move |v| v.bg(rgb(hover)))
            .tooltip(move |w, cx| Tooltip::new(tip.clone()).build(w, cx));
        if output {
            r.right_0()
                .justify_end()
                .child(label)
                .child(jack)
                .on_drag(Plug(track, pin, color), |plug, _, _, cx| {
                    cx.stop_propagation();
                    cx.new(|_| plug.clone())
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.port_action(track, Action::Pick(pin));
                    cx.stop_propagation();
                    cx.notify();
                }))
                .into_any_element()
        } else {
            r.left_0()
                .child(jack)
                .child(label)
                .drag_over::<Plug>(move |v, _, _, _| v.bg(rgb(color)))
                .on_drop(cx.listener(move |this, plug: &Plug, _, cx| {
                    if plug.0 == track {
                        this.port_action(track, Action::Connect(Some(plug.1), pin));
                    }
                    cx.stop_propagation();
                    cx.notify();
                }))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        this.port_action(track, Action::Connect(None, pin));
                        cx.stop_propagation();
                        cx.notify();
                    }),
                )
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |this, _, _, cx| {
                        this.port_action(track, Action::Unplug(pin));
                        cx.stop_propagation();
                        cx.notify();
                    }),
                )
                .into_any_element()
        }
    }
    pub(super) fn port_view(&self, e: &Editor, chain: &FxChain, cx: &mut Context<Self>) -> Div {
        let ds = &self.ds;
        let track = e.track;
        if e.midi.open {
            return self.midi_ports(e, chain, cx);
        }
        let mut coords = BTreeMap::new();
        let mut cards = vec![];
        let mut height = 210_f32;
        let count = chain.nodes().len();
        let outer = [Bus {
            index: 0,
            channels: 2,
            name: "Rack".into(),
        }];
        for i in 0..count + 2 {
            let (id, title, kind, ins, outs) = if i == 0 {
                (
                    INPUT,
                    self.tr("ports.in"),
                    "IN",
                    vec![],
                    sockets(INPUT, &outer),
                )
            } else if i == count + 1 {
                (
                    OUTPUT,
                    self.tr("ports.out"),
                    "OUT",
                    sockets(OUTPUT, &outer),
                    vec![],
                )
            } else {
                let node = &chain.nodes()[i - 1];
                let kind = if !node.enabled {
                    "Bypass"
                } else {
                    match &node.kind {
                        FxKind::Effect {
                            plugin_id: TrackDevice::Vst3 { .. },
                            ..
                        } => "VST3",
                        FxKind::Effect { .. } => "Jap",
                        _ => "Rack",
                    }
                };
                let [inputs, outputs] = &e.layout.0[i - 1];
                (
                    i as u8,
                    node.name.as_str(),
                    kind,
                    sockets(i as u8, inputs),
                    sockets(i as u8, outputs),
                )
            };
            let w = x(i);
            let h = FIRST + ROW * ins.len().max(outs.len()) as f32 + 14.;
            height = height.max(TOP + h + 48.);
            let ink = if kind == "VST3" {
                ds.orange
            } else if kind == "Jap" {
                ds.accent
            } else {
                ds.cyan
            };
            let mut card = div()
                .absolute()
                .shadow(panel_shadow(ds))
                .left(px(w))
                .top(px(TOP))
                .w(px(CARD))
                .h(px(h))
                .rounded(px(7.))
                .border_1()
                .border_color(rgb(ds.frame_border()))
                .bg(rgb(ds.panel))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .px(px(8.))
                        .h(px(30.))
                        .rounded_t(px(6.))
                        .bg(rgb(blend_color(ds.panel, ink, 10)))
                        .border_b_1()
                        .border_color(rgb(ds.frame_border()))
                        .child(led_dot(ink, 6., true))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(title.to_owned()),
                        )
                        .child(div().text_size(px(10.)).text_color(rgb(ink)).child(kind)),
                );
            for (output, rows) in [(false, ins), (true, outs)] {
                for (idx, s) in rows.into_iter().enumerate() {
                    coords.insert(
                        (s.pin, output),
                        (
                            w + if output { CARD } else { 0. },
                            TOP + FIRST + 1. + idx as f32 * ROW,
                        ),
                    );
                    card = card.child(self.socket(e, s, output, idx, cx));
                }
            }
            if let Some(bank) = self.fx.levels.get(&track) {
                let level = match id {
                    INPUT => Some(bank.rack.read().0),
                    OUTPUT => Some(bank.rack.read().1),
                    _ => bank
                        .devices
                        .get(&chain.nodes()[i - 1].id)
                        .map(|m| m.read().1),
                };
                if let Some(level) = level {
                    let peak = level.peak[0].max(level.peak[1]);
                    let bar = if peak >= 1. { ds.danger } else { ds.success };
                    card = card.child(
                        div()
                            .absolute()
                            .bottom(px(6.))
                            .left(px(10.))
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .h(px(4.))
                                    .w(px(112.))
                                    .rounded_full()
                                    .bg(rgb(ds.panel_dark))
                                    .child(
                                        div()
                                            .h_full()
                                            .w(px(112.
                                                * ((peak.max(0.001).log10() + 3.) / 3.)
                                                    .clamp(0., 1.)))
                                            .rounded_full()
                                            .bg(rgb(bar)),
                                    ),
                            )
                            .child(
                                div()
                                    .text_size(px(10.))
                                    .text_color(rgb(ds.muted))
                                    .child(format!("{} dB", format_peak_db(peak))),
                            ),
                    );
                }
            }
            cards.push(card);
        }
        let valid = e.layout.check(&e.draft).is_ok();
        let dirty = e.draft != e.applied;
        let msg = e.error.clone().unwrap_or_else(|| {
            self.tr(if e.pick.is_some() {
                "dsp.destination"
            } else if !valid {
                "ports.invalid"
            } else {
                "ports.hint"
            })
            .to_owned()
        });
        let action = |op: Action, key: &'static str, on: bool| {
            choice_button(ds, self.tr(key), on, ds.accent)
                .id(key)
                .h(px(22.))
                .px(px(7.))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        this.port_action(track, op);
                        cx.stop_propagation();
                        cx.notify();
                    }),
                )
        };
        let tools = div()
            .flex()
            .items_center()
            .flex_wrap()
            .gap(px(6.))
            .p(px(7.))
            .bg(rgb(ds.panel))
            .child(badge_tag(
                ds,
                self.tr(if dirty { "dsp.draft" } else { "dsp.playing" }),
                if dirty { ds.orange } else { ds.success },
            ))
            .child(self.midi_switch(e, cx))
            .child(action(Action::Mix, "ports.mix", e.mix))
            .child(action(Action::Serial, "ports.serial", false))
            .child(action(Action::Clear, "dsp.clear", false))
            .child(action(Action::Undo, "dsp.undo", false))
            .child(
                div()
                    .flex_1()
                    .min_w(px(160.))
                    .text_size(px(11.))
                    .text_color(rgb(if valid && e.error.is_none() {
                        ds.muted
                    } else {
                        ds.danger
                    }))
                    .child(msg),
            )
            .child(self.backdrop_tools(cx))
            .child(action(Action::Revert, "dsp.revert", false))
            .child(action(Action::Apply, "dsp.apply", dirty && valid));
        height += paint::extra_height(e);
        let preview = if cx.has_active_drag() { e.drag } else { None };
        let surface = div()
            .id("wire-surface")
            .relative()
            .w(px(x(count + 1) + CARD + 18.))
            .h(px(height))
            .flex_shrink_0()
            .on_drag_move(
                cx.listener(move |this, event: &DragMoveEvent<Plug>, _, cx| {
                    let plug = event.drag(cx);
                    if let Some(editor) = this.fx.ports.as_mut().filter(|e| e.track == plug.0) {
                        let p = event.event.position - event.bounds.origin;
                        editor.drag = Some((plug.1, p.x.into(), p.y.into()));
                        cx.notify();
                    }
                }),
            )
            .child(paint::cables(
                ds,
                coords,
                e,
                preview,
                height,
                self.fx.backdrop.surface == crate::ui::fx::backdrop::Surface::Plain,
            ))
            .children(cards);
        self.port_surface(tools, surface, cx)
    }
    fn port_surface(
        &self,
        tools: Div,
        surface: gpui::Stateful<Div>,
        cx: &mut Context<Self>,
    ) -> Div {
        let ds = &self.ds;
        let viewport = div()
            .id("ports-scroll")
            .flex_1()
            .min_w_0()
            .min_h_0()
            .overflow_scroll()
            .track_scroll(&self.fx.rack_scroll)
            .on_scroll(cx.listener(|this, event: &gpui::ScrollEvent, _, cx| {
                this.scroll_fx_rack(event);
                cx.stop_propagation();
                cx.notify();
            }))
            .child(surface)
            .into_any_element();
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .text_size(px(ds.caption()))
            .text_color(rgb(ds.text))
            .child(tools)
            .child(self.rack_backdrop(self.wrap_fx_rack_scrollbars(viewport, cx)))
    }
}
