use super::{
    gesture::{Board, Lead},
    *,
};
use crate::ui::fx::wires::{
    gesture::Pair,
    rope::{N, Rope, Shape, lerp},
};
use std::time::Instant;

pub(super) struct Frame {
    pub lead: Lead,
    pub hidden: Option<Pair>,
    pub points: Shape,
    pub animate: bool,
}
impl Board {
    pub(super) fn frame(&self, e: &Editor) -> Option<Frame> {
        let now = Instant::now();
        let mut state = e.cord.borrow_mut();
        if let Some(grab) = e.drag.filter(|g| g.moved) {
            let lead = self.loose(grab)?;
            let (a, b, _, _, _) = lead;
            let rope = state.get_or_insert_with(|| Rope::new(a, b, now));
            let animate = rope.move_ends(a, b, now);
            return Some(Frame {
                lead,
                hidden: grab.original,
                points: rope.points,
                animate,
            });
        }
        let rope = state.as_mut()?;
        let Some((pair, then)) = rope.landing else {
            *state = None;
            return None;
        };
        let t = now.duration_since(then).as_secs_f32() / 0.38;
        if t >= 1. {
            *state = None;
            return None;
        }
        let Some(&(_, lead)) = self.leads.iter().find(|v| v.0 == pair) else {
            *state = None;
            return None;
        };
        rope.move_ends(lead.0, lead.1, now);
        let rest = resting_shape(lead, self.height, self.extra);
        let points = std::array::from_fn(|i| lerp(rope.points[i], rest[i], t * t * (3. - 2. * t)));
        Some(Frame {
            lead,
            hidden: Some(pair),
            points,
            animate: true,
        })
    }
}
// Ease back onto the precise lane used for painting and picking after patching.
fn resting_shape((a, b, _, _, lane): Lead, height: f32, extra: f32) -> Shape {
    let mut points = [a; N + 1];
    let mut start = a;
    let mut index = 0;
    let long = b.0 - a.0 > GAP + CARD || b.0 < a.0;
    paint::trace(a, b, lane, height, extra, |end, c1, c2| {
        let samples = if !long {
            N
        } else if index == 6 {
            N - 12
        } else {
            3
        };
        for i in 1..=samples {
            let t = i as f32 / samples as f32;
            let m = lerp(c1, c2, t);
            index += 1;
            points[index] = lerp(
                lerp(lerp(start, c1, t), m, t),
                lerp(m, lerp(c2, end, t), t),
                t,
            );
        }
        start = end;
    });
    points
}
pub(super) fn smooth(points: &Shape, mut curve: impl FnMut(XY, XY, XY)) {
    for i in 0..N {
        let p = points[i];
        let q = points[i + 1];
        let prev = points[i.saturating_sub(1)];
        let next = points[(i + 2).min(N)];
        curve(
            q,
            (p.0 + (q.0 - prev.0) / 6., p.1 + (q.1 - prev.1) / 6.),
            (q.0 - (next.0 - p.0) / 6., q.1 - (next.1 - p.1) / 6.),
        );
    }
}
