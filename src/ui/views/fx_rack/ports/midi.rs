//! Physical MIDI control assignments share the project's existing MIDI Learn map.
use super::*;
use crate::ui::automation_picker::{VstParamCacheEntry, VstParamCacheKey};
use elevate::musical::midi_map::{MidiBindTarget as Target, MidiSource as Source};
use gpui::Stateful;

const PAGE: usize = 8;
const LEFT: f32 = 204.;
const RIGHT: f32 = 460.;
const START: f32 = 58.;

#[derive(Clone)]
struct Controller(TrackId, Source);
impl Render for Controller {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size(px(12.))
            .rounded_full()
            .bg(rgb(ink(self.1)))
            .border_2()
            .border_color(rgb(0xffffff))
    }
}
fn number(source: Source) -> u8 {
    match source {
        Source::Cc(n) | Source::Note(n) => n,
    }
}
fn ink(source: Source) -> u32 {
    paint_color(Pin(0, 0, number(source) % 12), None)
}
fn y(row: usize) -> f32 {
    START + ROW * row as f32
}

impl DawApp {
    pub(super) fn midi_switch(&self, e: &Editor, cx: &Context<Self>) -> Stateful<Div> {
        let active = e.midi.open;
        choice_button(
            &self.ds,
            if active { "← Audio" } else { "MIDI" },
            active,
            self.ds.cyan,
        )
        .id("midi-ports")
        .h(px(22.))
        .px(px(7.))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, _, _, cx| {
                if let Some(e) = &mut this.fx.ports {
                    e.midi.open = !active;
                    e.midi.pick = None;
                    e.midi.drag = None;
                    this.fx.rack_scroll.set_offset(Default::default());
                    if !active {
                        let track = e.track;
                        let index = e.midi.device;
                        let id = this
                            .fx_chain(track)
                            .and_then(|c| c.nodes().get(index))
                            .map(|n| n.id);
                        if let Some(id) =
                            id.filter(|id| this.vst_effects.instances.contains_key(id))
                        {
                            this.ensure_vst_params_loaded(VstParamCacheKey::Fx(id), cx);
                        }
                    } else if this.midi_mapper.armed_target().is_some() {
                        this.midi_mapper.set_learn_mode(false);
                    }
                }
                cx.stop_propagation();
                cx.notify();
            }),
        )
    }
    fn map_controller(&mut self, source: Option<Source>, target: Target) {
        self.midi_mapper.set_learn_mode(false);
        if let Some(source) = source {
            self.midi_mapper.bind(source, target);
        } else {
            self.midi_mapper.unbind(target);
        }
        if let Some(e) = &mut self.fx.ports {
            e.midi.pick = None;
            e.midi.drag = None;
        }
        self.refresh_project_dirty();
    }
    pub(super) fn midi_ports(&self, e: &Editor, chain: &FxChain, cx: &mut Context<Self>) -> Div {
        let ds = &self.ds;
        let track = e.track;
        let m = &e.midi;
        let devices = chain.nodes();
        let count = devices.len();
        let current = m.device.min(count.saturating_sub(1));
        let node = devices.get(current);
        let mut dest = Vec::new();
        let mut pages = 1;
        let track_id = track;
        let mut collect = |id: FxId, n: usize, params: &mut dyn Iterator<Item = (u32, String)>| {
            pages = n.div_ceil(PAGE).max(1);
            for (param, label) in params.skip(m.page.min(pages - 1) * PAGE).take(PAGE) {
                dest.push((
                    Target::FxParam {
                        track: track_id,
                        fx: id,
                        param,
                    },
                    label,
                ));
            }
        };
        if let Some(node) = node {
            let id = node.id;
            if let Some(fx) = self.lua_components.instances.get(&id) {
                let controls = &fx.descriptor().controls;
                collect(
                    id,
                    controls.len(),
                    &mut controls.iter().map(|c| (c.id, c.label.clone())),
                );
            } else if let Some(VstParamCacheEntry::Loaded(params)) =
                self.vst_param_cache.get(&VstParamCacheKey::Fx(id))
            {
                collect(
                    id,
                    params.len(),
                    &mut params.iter().map(|p| (p.id, p.title.clone())),
                );
            }
        }
        let step = |key: &'static str, title: &str, active: bool| {
            choice_button(ds, title.to_owned(), active, ds.cyan)
                .id(key)
                .h(px(22.))
                .px(px(6.))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        if let Some(e) = this.fx.ports.as_mut() {
                            let m = &mut e.midi;
                            match key {
                                "cc" => {
                                    m.bank = 2;
                                    m.notes = false;
                                }
                                "note" => {
                                    m.bank = 7;
                                    m.notes = true;
                                }
                                "bank-prev" => m.bank = (m.bank + 15) % 16,
                                "bank-next" => m.bank = (m.bank + 1) % 16,
                                "param-prev" => m.page = (m.page + pages - 1) % pages,
                                "param-next" => m.page = (m.page + 1) % pages,
                                "device-prev" | "device-next" if count > 0 => {
                                    m.page = 0;
                                    m.device = (current
                                        + if key == "device-prev" { count - 1 } else { 1 })
                                        % count;
                                    let idx = m.device;
                                    if let Some(id) = this
                                        .fx_chain(track)
                                        .and_then(|c| c.nodes().get(idx))
                                        .map(|n| n.id)
                                        .filter(|id| this.vst_effects.instances.contains_key(id))
                                    {
                                        this.ensure_vst_params_loaded(VstParamCacheKey::Fx(id), cx);
                                    }
                                }
                                _ => {}
                            }
                            if let Some(e) = &mut this.fx.ports {
                                e.midi.pick = None;
                            }
                        }
                        cx.stop_propagation();
                        cx.notify();
                    }),
                )
        };
        let mut tools = div()
            .flex()
            .flex_wrap()
            .items_center()
            .p(px(7.))
            .gap(px(5.))
            .bg(rgb(ds.panel))
            .child(self.midi_switch(e, cx));
        if self
            .tracks
            .iter()
            .any(|t| t.id == track && t.instrument.is_some())
        {
            tools = tools.child(
                choice_button(
                    ds,
                    "MIDI → Inst",
                    self.midi_armed_tracks.contains(&track),
                    ds.accent,
                )
                .id("ports-inst")
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        if let Some(i) = this.tracks.iter().position(|t| t.id == track) {
                            this.toggle_track_midi(i);
                        }
                        cx.stop_propagation();
                        cx.notify();
                    }),
                ),
            );
        }
        tools = tools
            .child(step("cc", "CC", !m.notes))
            .child(step("note", "Note", m.notes))
            .child(step("bank-prev", "‹", false))
            .child(format!("{}–{}", m.bank * 8, m.bank * 8 + 7))
            .child(step("bank-next", "›", false))
            .child(step("device-prev", "‹ FX", false))
            .child(format!("{}/{}", count.min(current + 1), count))
            .child(step("device-next", "FX ›", false))
            .child(
                div()
                    .flex_1()
                    .min_w(px(140.))
                    .text_size(px(11.))
                    .child(self.tr("ports.learn_hint")),
            )
            .child(self.backdrop_tools(cx));
        let mut source_card = div()
            .absolute()
            .left(px(20.))
            .top(px(16.))
            .w(px(LEFT - 20.))
            .rounded(px(7.))
            .bg(rgb(ds.panel))
            .shadow(panel_shadow(ds))
            .child(
                div()
                    .h(px(30.))
                    .px_2()
                    .flex()
                    .items_center()
                    .text_color(rgb(ds.muted))
                    .child("MIDI IN"),
            );
        let mut target_card =
            div()
                .absolute()
                .left(px(RIGHT))
                .top(px(16.))
                .w(px(288.))
                .rounded(px(7.))
                .bg(rgb(ds.panel))
                .shadow(panel_shadow(ds))
                .child(
                    div()
                        .h(px(30.))
                        .px_2()
                        .flex()
                        .items_center()
                        .gap_1()
                        .child(div().flex_1().min_w_0().truncate().child(
                            node.map_or_else(|| "FX".into(), |n| n.name.as_str().to_owned()),
                        ))
                        .when(pages > 1, |v| {
                            v.child(step("param-prev", "‹", false))
                                .child(format!("{}/{}", m.page.min(pages - 1) + 1, pages))
                                .child(step("param-next", "›", false))
                        }),
                );
        let jack = |color| {
            div()
                .size(px(12.))
                .rounded_full()
                .bg(rgb(color))
                .border_2()
                .border_color(rgb(ds.frame_border()))
        };
        let hover = ds.panel_hover;
        let row = || {
            div()
                .h(px(ROW))
                .px_1()
                .flex()
                .items_center()
                .gap_2()
                .cursor_pointer()
                .hover(move |v| v.bg(rgb(hover)))
        };
        let sources: [Source; PAGE] = std::array::from_fn(|i| {
            let n = m.bank * 8 + i as u8;
            if m.notes {
                Source::Note(n)
            } else {
                Source::Cc(n)
            }
        });
        for (i, &src) in sources.iter().enumerate() {
            source_card = source_card.child(
                row()
                    .id(("midi-src", i))
                    .justify_end()
                    .when(m.pick == Some(src), |r| {
                        r.bg(rgb(ds.selection_background()))
                    })
                    .child(src.label())
                    .child(jack(ink(src)))
                    .on_drag(Controller(track, src), |plug, _, _, cx| {
                        cx.stop_propagation();
                        cx.new(|_| plug.clone())
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(e) = &mut this.fx.ports {
                            e.midi.pick = (e.midi.pick != Some(src)).then_some(src);
                        }
                        cx.stop_propagation();
                        cx.notify();
                    })),
            );
        }
        let mut leads = vec![];
        if dest.is_empty() {
            target_card = target_card.child(div().p_2().child(self.tr("ports.no_params")));
        }
        for (i, (target, label)) in dest.into_iter().enumerate() {
            let bound = self.midi_mapper.source_for(target);
            if let Some(source) = bound
                && let Some(j) = sources.iter().position(|&s| s == source)
            {
                leads.push((
                    (LEFT, y(j)),
                    (RIGHT, y(i)),
                    ink(source),
                    m.pick == Some(source),
                    j as u8 % 3,
                ));
            }
            let armed = self.midi_mapper.armed_target() == Some(target);
            let color = bound.map_or(ds.muted, ink);
            target_card = target_card.child(
                row()
                    .id(("midi-param", i))
                    .child(jack(color))
                    .child(div().flex_1().min_w_0().truncate().child(label))
                    .child(
                        div()
                            .text_color(rgb(if armed { ds.accent } else { ds.muted }))
                            .child(if armed {
                                "…".into()
                            } else {
                                bound.map_or_else(|| "Learn".into(), |s| s.label())
                            }),
                    )
                    .drag_over::<Controller>(move |v, _, _, _| v.bg(rgb(color)))
                    .on_drop(cx.listener(move |this, plug: &Controller, _, cx| {
                        if plug.0 == track {
                            this.map_controller(Some(plug.1), target);
                        }
                        cx.stop_propagation();
                        cx.notify();
                    }))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            if let Some(source) = this.fx.ports.as_ref().and_then(|e| e.midi.pick) {
                                this.map_controller(Some(source), target);
                            } else if armed {
                                this.midi_mapper.set_learn_mode(false);
                            } else {
                                this.arm_midi_learn(target);
                            }
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    )
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |this, _, _, cx| {
                            this.map_controller(None, target);
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            );
        }
        if cx.has_active_drag()
            && let Some((src, x, y1)) = m.drag
            && let Some(j) = sources.iter().position(|&s| s == src)
        {
            leads.push(((LEFT, y(j)), (x, y1), ink(src), true, 0));
        }
        let surface = div()
            .id("control-leads")
            .relative()
            .w(px(770.))
            .h(px(258.))
            .flex_shrink_0()
            .on_drag_move(
                cx.listener(move |this, event: &DragMoveEvent<Controller>, _, cx| {
                    let p = event.event.position - event.bounds.origin;
                    if let Some(e) = &mut this.fx.ports {
                        e.midi.drag = Some((event.drag(cx).1, p.x.into(), p.y.into()));
                    }
                    cx.notify();
                }),
            )
            .child(paint::draw(
                ds,
                leads,
                258.,
                0.,
                self.fx.backdrop.surface == crate::ui::fx::backdrop::Surface::Plain,
            ))
            .child(source_card)
            .child(target_card);
        self.port_surface(tools, surface, cx)
    }
}
