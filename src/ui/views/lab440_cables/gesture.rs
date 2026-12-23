//! Capture a loose cord without interrupting playback. Commit only on a valid drop.
use super::*;
use gpui::{
    CursorStyle, DispatchPhase, HitboxBehavior, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    Pixels, Point, canvas,
};

#[derive(Clone, Copy)]
pub(super) struct Drag {
    pub anchor: Jack,
    pub old: Option<Link>,
    start: XY,
    pub pos: XY,
}
impl Drag {
    pub fn moved(self) -> bool {
        cords::dist(self.start, self.pos) >= 3.
    }
    fn begin(hit: Hit, pos: XY) -> Option<Self> {
        let (anchor, old) = match hit {
            Hit::Jack(p) => (p, None),
            Hit::Jacket(pair) => {
                let (a, b) = cords::ends(pair);
                let fixed = if cords::dist(a, pos) < cords::dist(b, pos) {
                    Jack::Receive(pair.1)
                } else {
                    Jack::Send(pair.0)
                };
                (fixed, Some(pair))
            }
            _ => return None,
        };
        Some(Self {
            anchor,
            old,
            start: pos,
            pos,
        })
    }
}
#[derive(Clone, Copy)]
enum Hit {
    Jack(Jack),
    Jacket(Link),
    Module(Node),
    Space,
}
fn pick(wires: &[Wire], p: XY) -> Hit {
    if let Some(j) = board::jack_at(p, 0.) {
        return Hit::Jack(j);
    }
    if let Some(n) = board::node_at(p) {
        return Hit::Module(n);
    }
    cords::hit(wires, p).map_or(Hit::Space, Hit::Jacket)
}
enum Event {
    Press(Hit, XY, bool),
    Move(XY),
    Drop(XY, Option<Jack>),
    Cancel,
}
impl DawApp {
    fn lab_gesture(&mut self, event: Event) -> bool {
        let ui = &mut self.synth_ui.lab_patchbay;
        match event {
            Event::Press(hit, p, right) => {
                ui.error = None;
                ui.adjusting = None;
                ui.cord.take();
                if right {
                    ui.pick = None;
                    ui.drag = None;
                    let to_remove = match hit {
                        Hit::Jacket(id) => Some(id),
                        Hit::Jack(j) => {
                            let graph = LabPatch::from_params(&self.synth.params).graph;
                            let matches =
                                |&(a, b): &Link| Jack::Send(a) == j || Jack::Receive(b) == j;
                            let mut connected = graph.iter().map(link).filter(matches);
                            let candidate = connected.next();
                            if connected.next().is_some() {
                                let focus = ui.focus.filter(matches);
                                if focus.is_none() {
                                    ui.error = Some(
                                        "Several cables here · Right-click the cable you want to remove",
                                    );
                                }
                                focus
                            } else {
                                candidate
                            }
                        }
                        _ => None,
                    };
                    if let Some(id) = to_remove {
                        self.lab_edit(Edit::Remove(id));
                    }
                    return true;
                }
                ui.drag = Drag::begin(hit, p);
                match hit {
                    Hit::Module(node) => {
                        ui.selected = Some(node);
                        ui.pick = None;
                        ui.focus = None;
                    }
                    Hit::Space => {
                        ui.pick = None;
                        ui.focus = None;
                    }
                    Hit::Jack(j) => ui.selected = Some(j.node()),
                    Hit::Jacket(_) => ui.pick = None,
                }
            }
            Event::Move(p) => {
                let Some(d) = &mut ui.drag else {
                    return false;
                };
                d.pos = p;
            }
            Event::Cancel => {
                if ui.drag.take().is_none() {
                    return false;
                }
                ui.cord.take();
            }
            Event::Drop(p, target) => {
                // The shared amount slider sends one update per movement. One drag is one undo.
                ui.adjusting = None;
                let Some(mut d) = ui.drag.take() else {
                    return false;
                };
                d.pos = p;
                ui.cord.take();
                if d.moved() && (d.old.is_some() || target != Some(d.anchor)) {
                    ui.pick = None;
                    if let Some(j) = target {
                        if let Some(pair) = d.anchor.pair(j) {
                            self.lab_edit(Edit::Connect(pair, d.old));
                        } else {
                            ui.error =
                                Some("Connect an output on the right to an input on the left");
                        }
                    }
                } else if let Some(pair) = d.old {
                    ui.focus = Some(pair);
                    ui.selected = Some(pair.0);
                } else if target == Some(d.anchor) {
                    ui.focus = None;
                    if let Some(pair) = ui.pick.and_then(|p| p.pair(d.anchor)) {
                        self.lab_edit(Edit::Connect(pair, None));
                    } else {
                        ui.pick = (ui.pick != Some(d.anchor)).then_some(d.anchor);
                    }
                }
            }
        }
        true
    }
}
pub(super) fn overlay(
    wires: Vec<Wire>,
    dragging: bool,
    cx: &Context<DawApp>,
) -> impl IntoElement + use<> {
    let handle = Rc::new(cx.processor(move |app, input: Event, _, cx| {
        if !app.lab_gesture(input) {
            return false;
        }
        cx.notify();
        true
    }));
    let wires = Rc::new(wires);
    canvas(
        |bounds, w, _| w.insert_hitbox(bounds, HitboxBehavior::Normal),
        move |bounds, hit, window, _| {
            let local = move |p: Point<Pixels>| {
                let d = p - bounds.origin;
                (f32::from(d.x), f32::from(d.y))
            };
            let cursor = |h: Hit| match h {
                Hit::Jack(_) | Hit::Jacket(_) => CursorStyle::OpenHand,
                Hit::Module(_) => CursorStyle::PointingHand,
                Hit::Space => CursorStyle::Arrow,
            };
            let over = cursor(pick(&wires, local(window.mouse_position())));
            if dragging {
                window.set_window_cursor_style(CursorStyle::ClosedHand);
            } else {
                window.set_cursor_style(over, &hit);
            }
            let area = hit.clone();
            let lines = wires.clone();
            let down = handle.clone();
            window.on_mouse_event(move |e: &MouseDownEvent, phase, w, cx| {
                if phase != DispatchPhase::Bubble
                    || !area.is_hovered(w)
                    || !matches!(e.button, MouseButton::Left | MouseButton::Right)
                {
                    return;
                }
                let p = local(e.position);
                if down(
                    Event::Press(pick(&lines, p), p, e.button == MouseButton::Right),
                    w,
                    cx,
                ) {
                    cx.stop_propagation();
                }
            });
            let motion = handle.clone();
            let area = hit.clone();
            window.on_mouse_event(move |e: &MouseMoveEvent, phase, w, cx| {
                if phase != DispatchPhase::Capture {
                    return;
                }
                let p = local(e.position);
                if e.dragging() {
                    if motion(Event::Move(p), w, cx) {
                        cx.stop_propagation();
                    }
                } else if dragging {
                    motion(Event::Cancel, w, cx);
                } else if area.is_hovered(w) && cursor(pick(&wires, p)) != over {
                    w.refresh();
                }
            });
            window.on_mouse_event(move |e: &MouseUpEvent, phase, w, cx| {
                if phase != DispatchPhase::Capture || e.button != MouseButton::Left {
                    return;
                }
                let p = local(e.position);
                let target = if hit.is_hovered_at(e.position, w) {
                    board::jack_at(p, 13.)
                } else {
                    None
                };
                if handle(Event::Drop(p, target), w, cx) {
                    cx.stop_propagation();
                }
            });
        },
    )
    .absolute()
    .inset_0()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lab440_dragging_a_jacket_keeps_the_other_end_and_dragging_a_jack_splits() {
        let pair = (Node::Vco1, Input::Mix);
        let (a, b) = cords::ends(pair);
        let patch = Drag::begin(Hit::Jacket(pair), a).unwrap();
        assert_eq!(
            patch.anchor.pair(Jack::Send(Node::Vco2)),
            Some((Node::Vco2, Input::Mix))
        );
        assert_eq!(patch.old, Some(pair));
        let patch = Drag::begin(Hit::Jacket(pair), b).unwrap();
        assert_eq!(
            patch.anchor.pair(Jack::Receive(Input::Filter)),
            Some((Node::Vco1, Input::Filter))
        );
        let split = Drag::begin(Hit::Jack(Jack::Send(Node::Vco1)), a).unwrap();
        assert_eq!(split.old, None);
        assert_eq!(split.anchor.pair(Jack::Send(Node::Noise)), None);
    }
}
