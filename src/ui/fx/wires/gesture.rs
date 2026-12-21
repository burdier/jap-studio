//! A patch is changed only on a completed drop. Until then the original still plays.
use super::*;
use elevate::musical::midi_map::{MidiBindTarget as Target, MidiSource as Source};
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::ui) enum Port {
    Out(Pin),
    In(Pin),
    Control(Source),
    Param(Target),
}
use Port::*;
impl Port {
    pub(in crate::ui) fn sends(self) -> bool {
        matches!(self, Out(_) | Control(_))
    }
}
pub(in crate::ui) type Pair = (Port, Port);
pub(in crate::ui) type XY = (f32, f32);
#[derive(Clone, Copy)]
pub(in crate::ui) struct Grab {
    pub end: Port,
    pub original: Option<Pair>,
    pub start: XY,
    pub cursor: XY,
    pub moved: bool,
    pub socket: bool,
}
impl Grab {
    pub(in crate::ui) fn endpoint(self, over: Option<Port>) -> (Port, bool) {
        if let Some((a, b)) = self.original {
            if over.unwrap_or(self.end).sends() {
                (b, true)
            } else {
                (a, false)
            }
        } else {
            (self.end, !self.end.sends())
        }
    }
    pub(in crate::ui) fn update(&mut self, pos: XY) {
        self.cursor = pos;
        self.moved |= (pos.0 - self.start.0).hypot(pos.1 - self.start.1) >= 3.;
    }
    pub(in crate::ui) fn connection(self, to: Port) -> Option<Pair> {
        let (fixed, moving_source) = self.endpoint(Some(to));
        if moving_source != to.sends() {
            return None;
        }
        let pair = if moving_source {
            (to, fixed)
        } else {
            (fixed, to)
        };
        (self.original != Some(pair)).then_some(pair)
    }
}
impl DawApp {
    pub(in crate::ui) fn drop_wire(&mut self, track: TrackId, grab: Grab, to: Port) {
        match grab.connection(to) {
            Some((Out(a), In(b))) => {
                let old = match grab.original {
                    Some((Out(x), In(y))) => Some(Cable(x, y)),
                    None => None,
                    _ => return,
                };
                self.port_action(track, Action::Drop(old, Cable(a, b)));
            }
            Some((Control(src), Param(target))) => {
                if let Some((Control(old), Param(prev))) = grab.original {
                    if !self.midi_mapper.move_binding(old, prev, src, target) {
                        return;
                    }
                } else if self.midi_mapper.source_for(target) != Some(src) {
                    self.midi_mapper.bind(src, target);
                }
                self.midi_mapper.set_learn_mode(false);
                if let Some(e) = &mut self.fx.ports {
                    e.midi.pick = None;
                }
                self.refresh_project_dirty();
            }
            _ => {}
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn either_end_can_be_moved_without_changing_the_other() {
        let a = Out(Pin(0, 0, 0));
        let b = In(Pin(1, 0, 0));
        let grab = Grab {
            end: b,
            original: Some((a, b)),
            start: (4., 0.),
            cursor: (4., 0.),
            moved: true,
            socket: false,
        };
        assert_eq!(grab.connection(a), None);
        assert_eq!(grab.connection(b), None);
        let other = Out(Pin(0, 0, 1));
        assert_eq!(grab.connection(other), Some((other, b)));
        let next = In(Pin(2, 0, 1));
        assert_eq!(grab.connection(next), Some((a, next)));
        let reverse = Grab {
            original: None,
            end: b,
            ..grab
        };
        assert_eq!(reverse.connection(other), Some((other, b)));
        assert_eq!(reverse.connection(next), None);
    }
}
