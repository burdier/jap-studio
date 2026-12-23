//! Lab 440's patch bay. Every edit changes the current voice graph, never a rack draft.
mod board;
mod cords;
mod gesture;

use crate::ui::{
    DawApp,
    components::{
        button::{badge_tag, choice_button},
        slider::slider_bar,
        tree::TreeStyle,
    },
    fx::wires::{gesture::XY, rope::Rope},
};
use elevate::devices::lab440::{
    self, LabPatch,
    graph::{CAPACITY, FilterRouting, Graph, Input, Node, Wire},
};
use gpui::{Context, Div, ElementId, IntoElement, MouseButton, div, prelude::*, px, rgb};
use std::{cell::RefCell, rc::Rc};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Jack {
    Send(Node),
    Receive(Input),
}
impl Jack {
    fn node(self) -> Node {
        match self {
            Self::Send(node) => node,
            Self::Receive(input) => input.node(),
        }
    }
    fn pair(self, other: Self) -> Option<Link> {
        match (self, other) {
            (Self::Send(a), Self::Receive(b)) | (Self::Receive(b), Self::Send(a)) => Some((a, b)),
            _ => None,
        }
    }
}
type Link = (Node, Input);
fn link(w: Wire) -> Link {
    (w.from, w.to)
}
fn layer_id(n: Node) -> Option<u16> {
    match n {
        Node::Vco2 => Some(lab440::SECOND_LEVEL),
        Node::Vco3 => Some(lab440::THIRD_LEVEL),
        Node::Vco4 => Some(lab440::FOURTH_LEVEL),
        _ => None,
    }
}
struct Undo {
    graph: Graph,
    enabled: Option<u16>,
}

#[derive(Default)]
pub(in crate::ui) struct Patchbay {
    selected: Option<Node>,
    pick: Option<Jack>,
    focus: Option<Link>,
    error: Option<&'static str>,
    history: Vec<Undo>,
    drag: Option<gesture::Drag>,
    cord: RefCell<Option<Rope>>,
    adjusting: Option<Link>,
}

#[derive(Clone, Copy)]
enum Edit {
    Connect(Link, Option<Link>),
    Remove(Link),
    Amount(Link, f32),
    Undo,
    Clear,
    Default,
    Inspect(Link),
    Filters(FilterRouting),
}

struct Commit {
    graph: Graph,
    level: Option<(u16, f32)>,
}

impl Patchbay {
    // Work on a copy. A failed rewire must leave the old connection and undo stack intact.
    fn apply(&mut self, graph: Graph, edit: Edit, read: impl Fn(u16) -> f32) -> Option<Commit> {
        let mut next = graph;
        let mut enable = None;
        self.pick = None;
        self.error = None;
        self.drag = None;
        self.cord.take();
        let adjusting = self.adjusting.take();
        let mut remember = true;
        match edit {
            Edit::Inspect(id) => {
                self.focus = Some(id);
                self.selected = Some(id.0);
                return None;
            }
            Edit::Connect((from, to), old) => {
                let mut amount = if from.is_cv() {
                    0.5
                } else if to.is_cv() {
                    0.12
                } else {
                    1.
                };
                if let Some((a, b)) = old {
                    amount = graph.amount(a, b);
                    if amount == 0. || (a, b) == (from, to) {
                        return None;
                    }
                    next.disconnect(a, b);
                }
                if graph.amount(from, to) != 0. {
                    self.focus = Some((from, to));
                    return None;
                }
                if let Err(message) = next.connect(from, to, amount) {
                    self.error = Some(message);
                    return None;
                }
                self.focus = Some((from, to));
                self.selected = Some(from);
                enable = layer_id(from).filter(|&id| read(id) == 0.5);
            }
            Edit::Remove((a, b)) => {
                next.disconnect(a, b);
                self.focus = None;
            }
            Edit::Amount(pair, value) => {
                let current = graph.amount(pair.0, pair.1);
                if current == 0. || current == (value * 1000.).round() / 1000. {
                    self.adjusting = adjusting;
                    return None;
                }
                if let Err(message) = next.connect(pair.0, pair.1, value) {
                    self.error = Some(message);
                    return None;
                }
                if next != graph {
                    remember = adjusting != Some(pair);
                    self.adjusting = Some(pair);
                }
            }
            Edit::Undo => {
                let Some(undo) = self.history.pop() else {
                    return None;
                };
                next = undo.graph;
                self.focus = None;
                return Some(Commit {
                    graph: next,
                    level: undo
                        .enabled
                        .filter(|&id| read(id) == 0.7)
                        .map(|id| (id, 0.5)),
                });
            }
            Edit::Filters(mode) => {
                let result = match mode {
                    FilterRouting::Single => graph.single(),
                    FilterRouting::Series => graph.series(),
                    FilterRouting::Parallel => graph.parallel(),
                };
                match result {
                    Ok(g) => next = g,
                    Err(message) => {
                        self.error = Some(message);
                        return None;
                    }
                }
                self.focus = None;
                self.selected = Some(if mode == FilterRouting::Single {
                    Node::Filter
                } else {
                    Node::FilterB
                });
            }
            Edit::Clear | Edit::Default => {
                next = if matches!(edit, Edit::Clear) {
                    Graph::empty()
                } else {
                    Graph::default()
                };
                self.focus = None;
            }
        }
        if next == graph {
            return None;
        }
        if remember {
            if self.history.len() >= 48 {
                self.history.remove(0);
            }
            self.history.push(Undo {
                graph,
                enabled: enable,
            });
        }
        Some(Commit {
            graph: next,
            level: enable.map(|id| (id, 0.7)),
        })
    }
}

impl DawApp {
    pub(super) fn open_filter_b(&mut self) {
        self.synth_ui.lab_tab = crate::ui::synth::LabTab::Cables;
        let ui = &mut self.synth_ui.lab_patchbay;
        ui.selected = Some(Node::FilterB);
        ui.pick = None;
        ui.focus = None;
        ui.error = None;
    }

    pub(super) fn lfo_cutoff_cable(&mut self) {
        let pair = (Node::Lfo, Input::Cutoff);
        let graph = LabPatch::from_params(&self.synth.params).graph;
        if graph.amount(pair.0, pair.1) != 0. {
            self.lab_edit(Edit::Remove(pair));
        } else {
            self.lab_edit(Edit::Connect(pair, None));
        }
        if let Some(err) = self.synth_ui.lab_patchbay.error {
            self.status_message = err.into();
        }
    }
    fn lab_edit(&mut self, edit: Edit) {
        let params = &self.synth.params;
        let graph = LabPatch::from_params(params).graph;
        if let Some(change) = self
            .synth_ui
            .lab_patchbay
            .apply(graph, edit, |id| params.get_param(id))
        {
            if let Some((id, level)) = change.level {
                self.set_synth_voice_param(id, level);
            }
            self.install_lab_graph(change.graph);
        }
    }

    fn lab_cable_tools(&self, graph: &Graph, cx: &mut Context<Self>) -> Div {
        let ds = &self.ds;
        let state = &self.synth_ui.lab_patchbay;
        let routing = graph.filter_routing();
        let action = |title: &'static str, cmd: Edit, color: u32| {
            let active = matches!(cmd, Edit::Filters(mode) if Some(mode) == routing);
            choice_button(ds, title, active, color)
                .id(ElementId::from(format!("lab-cable-{title}")))
                .h(px(22.))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        this.lab_edit(cmd);
                        cx.stop_propagation();
                        cx.notify();
                    }),
                )
        };
        let mut signal = *graph;
        for w in graph.iter().filter(|w| board::muted(self, w.from)) {
            signal.disconnect(w.from, w.to);
        }
        let live = signal.audible();
        let count = graph.iter().count();
        let mut tools = div()
            .flex()
            .items_center()
            .gap(px(6.))
            .h(px(32.))
            .px(px(7.))
            .bg(rgb(ds.panel))
            .flex_shrink_0()
            .child(badge_tag(
                ds,
                format!(
                    "{}  {count}/{CAPACITY}",
                    if live { "Live" } else { "Silent" }
                ),
                if live { ds.success } else { ds.orange },
            ))
            .child(
                div()
                    .flex()
                    .items_center()
                    .flex_shrink_0()
                    .gap(px(3.))
                    .child(div().text_color(rgb(ds.muted)).mr(px(2.)).child("VCF"))
                    .child(action(
                        "Single",
                        Edit::Filters(FilterRouting::Single),
                        ds.cyan,
                    ))
                    .child(action(
                        "Series",
                        Edit::Filters(FilterRouting::Series),
                        ds.cyan,
                    ))
                    .child(action(
                        "Parallel",
                        Edit::Filters(FilterRouting::Parallel),
                        ds.cyan,
                    )),
            )
            .child(div().w(px(1.)).h(px(15.)).bg(rgb(ds.border)))
            .child(action("Default", Edit::Default, ds.cyan))
            .child(action("Clear", Edit::Clear, ds.orange))
            .child(
                action("Undo", Edit::Undo, ds.accent)
                    .when(state.history.is_empty(), |b| b.opacity(0.45)),
            );
        let focus = state
            .focus
            .and_then(|id| graph.iter().find(|w| link(*w) == id));
        // Dense fan-outs can share a sleeve. This reaches every cable, even overlapping ones.
        if count > 0 {
            let next = graph
                .iter()
                .position(|w| Some(link(w)) == state.focus)
                .map_or(0, |i| (i + 1) % count);
            if let Some(w) = graph.iter().nth(next) {
                tools = tools.child(action("Cable ›", Edit::Inspect(link(w)), ds.cyan));
            }
        }
        if let Some(w) =
            focus.filter(|_| state.error.is_none() && state.pick.is_none() && state.drag.is_none())
        {
            let id = link(w);
            let color = board::ink(w.from);
            let set = Rc::new(cx.listener(move |this, f: &f32, _, cx| {
                let level = f.clamp(0.001, 1.) * w.amount.signum();
                this.lab_edit(Edit::Amount(id, level));
                cx.notify();
            }));
            let reset = Rc::new(cx.listener(move |this, _: &(), _, cx| {
                this.lab_edit(Edit::Amount(id, 1.));
                cx.notify();
            }));
            tools = tools
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_color(rgb(ds.text))
                        .child(format!(
                            "{} → {} · {}",
                            w.from.label(),
                            w.to.node().label(),
                            w.to.label()
                        )),
                )
                .child(div().w(px(124.)).child(slider_bar(
                    TreeStyle::from(ds),
                    color,
                    ElementId::from("lab-wire-level"),
                    w.amount.abs(),
                    set,
                    reset,
                )))
                .child(
                    div()
                        .w(px(56.))
                        .text_color(rgb(ds.text))
                        .child(format!("{:+.1}%", 100. * w.amount)),
                )
                .child(action("Invert", Edit::Amount(id, -w.amount), ds.cyan))
                .child(action("Remove", Edit::Remove(id), ds.orange));
        } else {
            let text = if let Some(error) = state.error {
                error.to_string()
            } else if let Some(p) = state.pick {
                format!(
                    "{} selected  ·  Click a matching {} to patch",
                    p.node().label(),
                    if matches!(p, Jack::Send(_)) {
                        "input"
                    } else {
                        "output"
                    }
                )
            } else if !live && graph.audible() {
                "Raise the level of a connected oscillator or noise source".into()
            } else if !live {
                "Connect a source to OUT  ·  Undo restores the previous wiring".into()
            } else if routing == Some(FilterRouting::Parallel) {
                "VCF A + B  ·  Click either output cable to set its level".into()
            } else if routing == Some(FilterRouting::Series) {
                "VCF A → B  ·  Click a filter header to edit it or drag a jack to repatch".into()
            } else {
                "Click a module to edit  ·  Drag jacks to patch  ·  Click a cable for level or right-click to unplug".into()
            };
            tools = tools.child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(rgb(if state.error.is_some() {
                        ds.danger
                    } else {
                        ds.muted
                    }))
                    .child(text),
            );
        }
        tools.child(self.backdrop_tools(cx))
    }

    pub(in crate::ui) fn render_lab440_cables(
        &self,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let graph = LabPatch::from_params(&self.synth.params).graph;
        let state = &self.synth_ui.lab_patchbay;
        let selected = state.selected.unwrap_or(Node::Out);
        let surface = board::surface(self, graph, selected, cx);
        let viewport = div().flex().flex_col().flex_1().min_w_0().min_h_0().child(
            div()
                .id("lab-board-pan")
                .size_full()
                .overflow_scroll()
                .child(surface),
        );
        let editor = div()
            .flex()
            .min_h_0()
            .flex_1()
            .min_w_0()
            .child(self.rack_backdrop(viewport))
            .child(
                div()
                    .id("lab-node-editor")
                    .w(px(224.))
                    .flex_shrink_0()
                    .h_full()
                    .overflow_y_scroll()
                    .child(self.render_lab_inspector(selected, cx)),
            );
        div()
            .flex()
            .flex_col()
            .w_full()
            .min_w_0()
            .h(px(352.))
            .flex_shrink_0()
            .text_size(px(11.))
            .text_color(rgb(self.ds.text))
            .child(
                div()
                    .id("lab-cable-toolbar")
                    .w_full()
                    .h(px(32.))
                    .flex_shrink_0()
                    .overflow_x_scroll()
                    .child(
                        div()
                            .min_w(px(1130.))
                            .w_full()
                            .child(self.lab_cable_tools(&graph, cx)),
                    ),
            )
            .child(editor)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn filter_shortcuts_select_the_filter_and_undo_as_one_edit() {
        let mut ui = Patchbay::default();
        let original = Graph::default();
        let serial = ui
            .apply(original, Edit::Filters(FilterRouting::Series), |_| 1.)
            .unwrap()
            .graph;
        assert_eq!(ui.selected, Some(Node::FilterB));
        assert_eq!(serial.filter_routing(), Some(FilterRouting::Series));
        let parallel = ui
            .apply(serial, Edit::Filters(FilterRouting::Parallel), |_| 1.)
            .unwrap()
            .graph;
        assert_eq!(parallel.filter_routing(), Some(FilterRouting::Parallel));
        assert_eq!(
            ui.apply(parallel, Edit::Undo, |_| 1.).unwrap().graph,
            serial
        );
        assert_eq!(
            ui.apply(serial, Edit::Undo, |_| 1.).unwrap().graph,
            original
        );
    }

    #[test]
    fn lab440_bad_rewire_preserves_sound_and_the_last_undo() {
        let mut ui = Patchbay::default();
        let default = Graph::default();
        let changed = ui
            .apply(
                default,
                Edit::Connect((Node::Vco3, Input::Pitch1), None),
                |_| 0.5,
            )
            .unwrap();
        assert_eq!(changed.level, Some((lab440::THIRD_LEVEL, 0.7)));
        let invalid = Edit::Connect(
            (Node::Vca, Input::Filter),
            Some((Node::Vco3, Input::Pitch1)),
        );
        assert!(ui.apply(changed.graph, invalid, |_| 0.7).is_none());
        assert!(ui.error.is_some());
        let back = ui.apply(changed.graph, Edit::Undo, |_| 0.7).unwrap();
        assert_eq!(back.graph, default);
        assert_eq!(back.level, Some((lab440::THIRD_LEVEL, 0.5)));
    }
    #[test]
    fn lab440_move_preserves_polarity_and_level_and_undo_groups_one_gesture() {
        let mut ui = Patchbay::default();
        let mut graph = Graph::default();
        let old = (Node::Vco1, Input::Mix);
        for amount in [0.6, 0.4, -0.25] {
            graph = ui
                .apply(graph, Edit::Amount(old, amount), |_| 1.)
                .unwrap()
                .graph;
        }
        let moved = ui
            .apply(
                graph,
                Edit::Connect((Node::Vco1, Input::Drive), Some(old)),
                |_| 1.,
            )
            .unwrap()
            .graph;
        assert_eq!(moved.amount(Node::Vco1, Input::Drive), -0.25);
        assert_eq!(moved.amount(old.0, old.1), 0.);
        let back = ui.apply(moved, Edit::Undo, |_| 1.).unwrap().graph;
        assert_eq!(back, graph);
        assert_eq!(
            ui.apply(back, Edit::Undo, |_| 1.).unwrap().graph,
            Graph::default()
        );
    }
}
