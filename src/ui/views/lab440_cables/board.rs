//! Audio chain across the top, envelope and performance sources below.
//! Every jack shares its coordinates with the cable painter and hit testing.
use super::*;
use crate::ui::{
    components::button::{led_dot, panel_shadow},
    design::blend_color,
};
use gpui::{FontWeight, Stateful};

pub(super) const WIDTH: f32 = 1072.;
pub(super) const HEIGHT: f32 = 354.;
pub(super) const CARD: f32 = 142.;
const PITCH: f32 = 210.;
const HEAD: f32 = 21.;
fn row_height(node: Node) -> f32 {
    match node {
        Node::Filter | Node::FilterB => 15.,
        Node::Vca | Node::Drive | Node::Ring | Node::Noise => 17.,
        _ => 21.,
    }
}

pub(super) fn ink(node: Node) -> u32 {
    use Node::*;
    match node {
        Vco1 => 0xff603e,
        Vco2 => 0x319bff,
        Vco3 => 0xf4b82c,
        Vco4 => 0x29d5ab,
        Noise => 0x93bbe3,
        Mix => 0xffa22c,
        Filter => 0x29c3df,
        FilterB => 0xf98aaf,
        Vca | Out => 0x43d590,
        Drive => 0xff667d,
        Ring => 0x5ad3ff,
        Env => 0xcb90fe,
        FilterEnv => 0xf373be,
        Lfo => 0x97ce3f,
        ModEnv | Pulse => 0xe1ae51,
        Pressure => 0x9187ff,
        Slide => 0xe97cfd,
        Velocity => 0x64c1ff,
        Wheel => 0x47d0cb,
    }
}
fn origin(node: Node) -> XY {
    use Node::*;
    let (col, y) = match node {
        Vco1 => (0, 32.),
        Vco2 => (0, 99.),
        Vco3 => (0, 166.),
        Vco4 => (0, 233.),
        Mix => (1, 32.),
        FilterEnv => (1, 85.),
        Lfo => (1, 138.),
        ModEnv => (1, 191.),
        Pulse => (1, 244.),
        Filter => (2, 32.),
        FilterB => (2, 141.),
        Env => (2, 244.),
        Vca => (3, 32.),
        Drive => (3, 162.),
        Ring => (3, 224.),
        Noise => (3, 286.),
        Out => (4, 32.),
        Pressure => (4, 85.),
        Slide => (4, 138.),
        Velocity => (4, 191.),
        Wheel => (4, 244.),
    };
    (45. + col as f32 * PITCH, y)
}
fn inputs(node: Node) -> impl Iterator<Item = Input> {
    Input::ALL
        .into_iter()
        .filter(move |input| input.node() == node)
}
fn height(node: Node) -> f32 {
    HEAD + row_height(node) * inputs(node).count().max(1) as f32 + 3.
}
pub(super) fn filter_gap() -> f32 {
    (origin(Node::Filter).1 + height(Node::Filter) + origin(Node::FilterB).1) * 0.5
}
fn contains(node: Node, (x, y): XY) -> bool {
    let (u, v) = origin(node);
    (u..u + CARD).contains(&x) && (v..v + height(node)).contains(&y)
}
pub(super) fn node_at(p: XY) -> Option<Node> {
    Node::ALL.into_iter().find(|&node| contains(node, p))
}
fn jacks(node: Node) -> impl Iterator<Item = Jack> {
    inputs(node)
        .map(Jack::Receive)
        .chain((node != Node::Out).then_some(Jack::Send(node)))
}
pub(super) fn endpoint(jack: Jack) -> XY {
    let (x, y) = origin(jack.node());
    let (side, row) = match jack {
        Jack::Send(_) => (CARD, 0),
        Jack::Receive(i) => (0., inputs(i.node()).position(|p| p == i).unwrap_or(0)),
    };
    (
        x + side,
        y + HEAD + row_height(jack.node()) * (row as f32 + 0.5),
    )
}
fn jack_width(jack: Jack) -> f32 {
    match jack {
        Jack::Receive(Input::Body | Input::Presence | Input::BodyLow | Input::PresenceLow) => CARD,
        _ => CARD / 2.,
    }
}
pub(super) fn jack_at((x, y): XY, slack: f32) -> Option<Jack> {
    Node::ALL.into_iter().flat_map(jacks).find(|&jack| {
        let (u, v) = endpoint(jack);
        let d = if matches!(jack, Jack::Send(_)) {
            u - x
        } else {
            x - u
        };
        (-slack..jack_width(jack)).contains(&d) && (y - v).abs() < row_height(jack.node()) / 2.
    })
}
pub(super) fn muted(app: &DawApp, node: Node) -> bool {
    match node {
        Node::Vco1 => app.synth.params.get_param(lab440::FIRST_LEVEL) == 0.,
        Node::Noise => app.synth.params.get_param(lab440::NOISE_LEVEL) == 0.,
        _ => layer_id(node).is_some_and(|id| app.synth.params.get_param(id) == 0.5),
    }
}
fn detail(app: &DawApp, graph: &Graph, node: Node) -> String {
    use Node::*;
    let p = &app.synth.params;
    match node {
        _ if muted(app, node) => "Off".into(),
        Vco1 => format!("{:.0}%", 100. * p.get_param(lab440::FIRST_LEVEL)),
        Vco2 | Vco3 | Vco4 => format!(
            "{:+.0}%",
            (p.get_param(layer_id(node).unwrap()) - 0.5) * 200.
        ),
        Noise => format!("{:.0}%", 100. * p.get_param(lab440::NOISE_LEVEL)),
        Mix => "Σ".into(),
        Filter | FilterB => {
            let second = node == FilterB;
            let model = p.get_param(if second {
                lab440::B_FILTER_MODEL
            } else {
                lab440::FILTER_MODEL
            });
            if model < 0.25 {
                match graph.filter_input(second) {
                    Input::FilterLP12 | Input::FilterBLP12 => "LP12",
                    Input::FilterHP12 | Input::FilterBHP12 => "HP12",
                    _ => "LP24",
                }
                .into()
            } else {
                lab440::filter_name(model).into()
            }
        }
        Env => "ADSR".into(),
        FilterEnv => "Sweep".into(),
        ModEnv => "CV".into(),
        Pulse => "Once".into(),
        Lfo => "Rate".into(),
        Drive => "Sat".into(),
        Ring => "A × B".into(),
        Vca => "Gain".into(),
        Out => "Stereo".into(),
        Pressure | Slide => "MPE".into(),
        Velocity | Wheel => "MIDI".into(),
    }
}
fn card(app: &DawApp, graph: &Graph, node: Node, selected: bool, active: Option<Jack>) -> Div {
    let ds = &app.ds;
    let (x, y) = origin(node);
    let tint = ink(node);
    let accent = if ds.is_dark() {
        tint
    } else {
        blend_color(tint, ds.text, 55)
    };
    let on = graph.iter().any(|w| w.from == node || w.to.node() == node) && !muted(app, node);
    let mut card = div()
        .absolute()
        .left(px(x))
        .top(px(y))
        .w(px(CARD))
        .h(px(height(node)))
        .shadow(panel_shadow(ds))
        .rounded(px(6.))
        .border_1()
        .border_color(rgb(if selected { tint } else { ds.frame_border() }))
        .bg(rgb(ds.panel))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(5.))
                .px(px(7.))
                .h(px(HEAD - 1.))
                .rounded_t(px(5.))
                .bg(rgb(blend_color(
                    ds.panel,
                    tint,
                    if selected { 24 } else { 10 },
                )))
                .child(led_dot(
                    if on {
                        tint
                    } else {
                        blend_color(ds.panel, ds.muted, 50)
                    },
                    6.,
                    on,
                ))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(node.label()),
                )
                .child(
                    div()
                        .text_size(px(9.5))
                        .text_color(rgb(if on || selected { accent } else { ds.muted }))
                        .child(detail(app, graph, node)),
                ),
        );
    for jack in jacks(node) {
        let (out, label, connected, cv) = match jack {
            Jack::Send(n) => (
                true,
                if n.is_cv() { "CV" } else { "Out" },
                !muted(app, n) && graph.iter().any(|w| w.from == n),
                n.is_cv(),
            ),
            Jack::Receive(p) => (false, p.label(), graph.connected(p), p.is_cv()),
        };
        let color = if out {
            tint
        } else if cv {
            0xd3a5fe
        } else {
            0x69c7ee
        };
        let color = if ds.is_dark() {
            color
        } else {
            blend_color(color, ds.text, 35)
        };
        let available = active
            .and_then(|a| a.pair(jack))
            .is_some_and(|(a, b)| graph.allows(a, b));
        let highlighted = available || active == Some(jack);
        let socket = div()
            .flex()
            .items_center()
            .justify_center()
            .size(px(13.))
            .bg(rgb(0x11161d))
            .rounded_full()
            .border_2()
            .border_color(rgb(color))
            .child(led_dot(
                if connected || highlighted {
                    color
                } else {
                    0x070b0d
                },
                6.,
                highlighted,
            ));
        let label = div()
            .text_size(px(10.))
            .text_color(rgb(if connected || highlighted {
                ds.text
            } else {
                ds.muted
            }))
            .child(label);
        let row = div()
            .absolute()
            .top(px(endpoint(jack).1 - y - row_height(node) * 0.5 - 1.))
            .flex()
            .items_center()
            .gap(px(4.))
            .px(px(4.))
            .w(px(jack_width(jack) - 1.))
            .h(px(row_height(node)))
            .rounded(px(5.))
            .when(highlighted, |r| r.bg(rgb(blend_color(ds.panel, color, 25))));
        card = card.child(if out {
            row.right_0().justify_end().child(label).child(socket)
        } else {
            row.left_0().child(socket).child(label)
        });
    }
    card
}

pub(super) fn surface(
    app: &DawApp,
    graph: Graph,
    selected: Node,
    cx: &mut Context<DawApp>,
) -> Stateful<Div> {
    let state = &app.synth_ui.lab_patchbay;
    let drag = state.drag.filter(|d| d.moved());
    let mut preview = graph;
    if let Some((a, b)) = drag.and_then(|d| d.old) {
        preview.disconnect(a, b);
    }
    let active = drag.map(|d| d.anchor).or(state.pick);
    let mut wires = preview.iter().collect::<Vec<_>>();
    wires.sort_by_key(|&w| Some(link(w)) == state.focus);
    let mut view = div()
        .id("lab-patch-surface")
        .relative()
        .w(px(WIDTH))
        .h(px(HEIGHT))
        .flex_shrink_0()
        .child(cords::fixed(app, &wires))
        .children(Node::ALL.map(|node| card(app, &preview, node, node == selected, active)));
    if let Some(d) = drag {
        view = view.child(cords::moving(state, d));
    }
    view.child(gesture::overlay(wires, state.drag.is_some(), cx))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lab440_all_jacks_are_pickable_and_cards_stay_disjoint() {
        for node in Node::ALL {
            let (x, y) = origin(node);
            assert!(x >= 0. && y >= 0. && x + CARD <= WIDTH && y + height(node) <= HEIGHT);
            for other in Node::ALL {
                if node == other {
                    continue;
                }
                let (u, v) = origin(other);
                assert!(
                    x >= u + CARD
                        || u >= x + CARD
                        || y >= v + height(other)
                        || v >= y + height(node)
                );
            }
            for jack in jacks(node) {
                let (u, v) = endpoint(jack);
                let x = u + if matches!(jack, Jack::Send(_)) {
                    -13.
                } else {
                    13.
                };
                assert_eq!(jack_at((x, v), 0.), Some(jack));
                if jack_width(jack) == CARD {
                    assert_eq!(jack_at((u + 0.75 * CARD, v), 0.), Some(jack));
                }
            }
        }
    }
}
