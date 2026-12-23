//! Hit-test the same Béziers we paint. One overlay handles both MIDI and audio.
use super::*;
use crate::ui::fx::wires::gesture::{Grab, Pair};
use gpui::{
    CursorStyle, DispatchPhase, HitboxBehavior, MouseMoveEvent, MouseUpEvent, Pixels, Point, canvas,
};

pub(super) type Lead = (XY, XY, u32, bool, u8);
#[derive(Default)]
pub(super) struct Board {
    pub sockets: Vec<(Port, XY, f32)>,
    pub leads: Vec<(Pair, Lead)>,
    pub height: f32,
    pub extra: f32,
}

fn distance((x, y): XY, (u, v): XY) -> f32 {
    (x - u).hypot(y - v)
}
fn segment(p: XY, a: XY, b: XY) -> f32 {
    let (x, y) = (b.0 - a.0, b.1 - a.1);
    let t = (((p.0 - a.0) * x + (p.1 - a.1) * y) / (x * x + y * y).max(0.0001)).clamp(0., 1.);
    distance(p, (a.0 + t * x, a.1 + t * y))
}
impl Board {
    pub fn new(height: f32, extra: f32) -> Self {
        Self {
            height,
            extra,
            ..Default::default()
        }
    }
    fn socket(&self, (x, y): XY, slack: f32) -> Option<Port> {
        self.sockets.iter().find_map(|&(port, (u, v), w)| {
            let d = if port.sends() { u - x } else { x - u };
            ((-slack..w).contains(&d) && (v - y).abs() < ROW / 2.).then_some(port)
        })
    }
    fn cable(&self, p: XY) -> Option<Pair> {
        let mut nearest = 7.;
        let mut hit = None;
        for &(pair, (a, b, _, _, lane)) in &self.leads {
            if p.0 < a.0.min(b.0) - 120. || p.0 > a.0.max(b.0) + 120. {
                continue;
            }
            let mut d = segment(p, a, (a.0 + 17., a.1)).min(segment(p, b, (b.0 - 17., b.1)));
            let mut start = a;
            paint::trace(a, b, lane, self.height, self.extra, |end, c1, c2| {
                let mut prev = start;
                for i in 1..=16 {
                    let t = i as f32 / 16.;
                    let s = 1. - t;
                    let at = |a, b, c, d| {
                        s * s * s * a + 3. * s * s * t * b + 3. * s * t * t * c + t * t * t * d
                    };
                    let next = (
                        at(start.0, c1.0, c2.0, end.0),
                        at(start.1, c1.1, c2.1, end.1),
                    );
                    d = d.min(segment(p, prev, next));
                    prev = next;
                }
                start = end;
            });
            if d <= nearest {
                nearest = d;
                hit = Some(pair);
            }
        }
        hit
    }
    fn pos(&self, port: Port) -> Option<XY> {
        self.sockets.iter().find(|s| s.0 == port).map(|s| s.1)
    }
    fn grab(&self, p: XY) -> Option<Grab> {
        let socket = self.socket(p, 0.);
        let (end, original) = if let Some(port) = socket {
            let old = self
                .leads
                .iter()
                .rev()
                .find(|((_, b), _)| *b == port)
                .map(|v| v.0);
            (port, old)
        } else {
            let (a, b) = self.cable(p)?;
            let end = if distance(p, self.pos(a)?) < distance(p, self.pos(b)?) {
                a
            } else {
                b
            };
            (end, Some((a, b)))
        };
        Some(Grab {
            end,
            original,
            start: p,
            cursor: p,
            moved: false,
            socket: socket.is_some(),
        })
    }
    pub(super) fn loose(&self, g: Grab) -> Option<Lead> {
        let over = self.socket(g.cursor, 17.);
        let (anchor, moving_source) = g.endpoint(over);
        let base = self.pos(anchor)?;
        let tip = over
            .filter(|p| p.sends() == moving_source)
            .and_then(|p| self.pos(p))
            .unwrap_or(g.cursor);
        let color = self
            .leads
            .iter()
            .find(|v| Some(v.0) == g.original)
            .map(|v| v.1.2)
            .unwrap_or_else(|| match g.end {
                Port::Control(src) => midi::ink(src),
                Port::Out(pin) => paint_color(pin, None),
                _ => 0x00bdce,
            });
        let (a, b) = if moving_source {
            (tip, base)
        } else {
            (base, tip)
        };
        Some((a, b, color, true, 0))
    }
    pub fn surface(
        self,
        app: &DawApp,
        e: &Editor,
        surface: gpui::Stateful<Div>,
        cards: Vec<Div>,
        cx: &mut Context<DawApp>,
    ) -> gpui::Stateful<Div> {
        let frame = self.frame(e);
        let visible = self
            .leads
            .iter()
            .filter(|v| Some(v.0) != frame.as_ref().and_then(|f| f.hidden))
            .map(|v| v.1)
            .collect();
        let plain = app.fx.backdrop.surface == crate::ui::fx::backdrop::Surface::Plain;
        let mut view = surface
            .child(paint::draw(
                &app.ds,
                visible,
                self.height,
                self.extra,
                plain,
                None,
            ))
            .children(cards);
        if let Some(frame) = frame {
            view = view.child(paint::draw(
                &app.ds,
                vec![frame.lead],
                self.height,
                self.extra,
                plain,
                Some((frame.points, frame.animate)),
            ));
        }
        view.child(self.events(e, cx))
    }
    fn events(self, e: &Editor, cx: &Context<DawApp>) -> impl IntoElement + use<> {
        let track = e.track;
        let dragging = e.drag.is_some();
        let handle = cx.processor(move |app, change: Change, _, cx| {
            let Some(e) = app.fx.ports.as_mut().filter(|e| e.track == track) else {
                return false;
            };
            match change {
                Change::Start(grab) => {
                    e.cord.take();
                    e.drag = Some(grab);
                }
                Change::Move(pos) => {
                    let Some(g) = &mut e.drag else {
                        return false;
                    };
                    g.update(pos);
                }
                Change::Release(pos, target) => {
                    let Some(mut g) = e.drag.take() else {
                        return false;
                    };
                    g.update(pos);
                    if g.moved {
                        if let Some(port) = target {
                            if let Some(cord) = e.cord.get_mut() {
                                cord.landing = g
                                    .connection(port)
                                    .map(|pair| (pair, std::time::Instant::now()));
                            }
                            app.drop_wire(track, g, port);
                        }
                    } else if g.socket && Some(g.end) == target {
                        app.click_port(track, g.end);
                    }
                }
                Change::Cancel => {
                    if e.drag.take().is_none() {
                        return false;
                    }
                }
            }
            cx.notify();
            true
        });
        let handle = Rc::new(handle);
        let board = Rc::new(self);
        canvas(
            |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
            move |bounds, hit, window, _| {
                let local = move |p: Point<Pixels>| {
                    let d = p - bounds.origin;
                    (f32::from(d.x), f32::from(d.y))
                };
                let hovered = board.grab(local(window.mouse_position())).is_some();
                if dragging {
                    window.set_window_cursor_style(CursorStyle::ClosedHand);
                } else if hovered {
                    window.set_cursor_style(CursorStyle::OpenHand, &hit);
                }
                let down = handle.clone();
                let b = board.clone();
                let area = hit.clone();
                window.on_mouse_event(move |ev: &MouseDownEvent, phase, w, cx| {
                    if phase == DispatchPhase::Bubble
                        && ev.button == MouseButton::Left
                        && area.is_hovered(w)
                        && let Some(g) = b.grab(local(ev.position))
                        && down(Change::Start(g), w, cx)
                    {
                        cx.stop_propagation();
                    }
                });
                let motion = handle.clone();
                let b = board.clone();
                let area = hit.clone();
                window.on_mouse_event(move |ev: &MouseMoveEvent, phase, w, cx| {
                    if phase != DispatchPhase::Capture {
                        return;
                    }
                    let p = local(ev.position);
                    if ev.dragging() {
                        if motion(Change::Move(p), w, cx) {
                            cx.stop_propagation();
                        }
                    } else if dragging {
                        motion(Change::Cancel, w, cx);
                    } else if area.is_hovered(w) && b.grab(p).is_some() != hovered {
                        w.refresh();
                    }
                });
                window.on_mouse_event(move |ev: &MouseUpEvent, phase, w, cx| {
                    if phase != DispatchPhase::Capture || ev.button != MouseButton::Left {
                        return;
                    }
                    let p = local(ev.position);
                    let target = if hit.is_hovered_at(ev.position, w) {
                        board.socket(p, 17.)
                    } else {
                        None
                    };
                    if handle(Change::Release(p, target), w, cx) {
                        cx.stop_propagation();
                    }
                });
            },
        )
        .absolute()
        .inset_0()
    }
}
enum Change {
    Start(Grab),
    Move(XY),
    Release(XY, Option<Port>),
    Cancel,
}
impl DawApp {
    fn click_port(&mut self, track: TrackId, p: Port) {
        match p {
            Port::Out(pin) => self.port_action(track, Action::Pick(pin)),
            Port::In(pin) => self.port_action(track, Action::Connect(None, pin)),
            Port::Control(src) => {
                if let Some(e) = &mut self.fx.ports {
                    e.midi.pick = (e.midi.pick != Some(src)).then_some(src);
                }
            }
            Port::Param(target) => {
                if let Some(source) = self.fx.ports.as_ref().and_then(|e| e.midi.pick) {
                    self.map_controller(Some(source), target);
                } else if self.midi_mapper.armed_target() == Some(target) {
                    self.midi_mapper.set_learn_mode(false);
                } else {
                    self.arm_midi_learn(target);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn jack_creates_but_sleeve_or_curved_jacket_moves_the_visible_wire() {
        let mut board = Board::new(320., 10.);
        let a = Port::Out(Pin(0, 0, 0));
        let b = Port::In(Pin(1, 0, 0));
        let c = Port::In(Pin(OUTPUT, 0, 0));
        let start = (214., 100.);
        let end = (330., 100.);
        let last = (954., 100.);
        board.sockets = vec![(a, start, 96.), (b, end, 96.), (c, last, 96.)];
        board.leads = vec![
            ((a, b), (start, end, 0, false, 0)),
            ((a, c), (start, last, 1, false, 1)),
        ];
        assert_eq!(board.grab((200., 100.)).unwrap().original, None);
        assert_eq!(board.grab((323., 100.)).unwrap().original, Some((a, b)));
        assert_eq!(board.grab((272., 117.)).unwrap().original, Some((a, b)));
        assert_eq!(board.grab((585., 294.)).unwrap().original, Some((a, c)));
        assert!(board.grab((272., 97.)).is_none());
        assert!(board.grab((595., 220.)).is_none());
    }
}
