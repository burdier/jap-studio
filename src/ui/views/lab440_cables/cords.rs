//! Use a single curve for cable shadows, jackets, highlights and pointer picking.
use super::*;
use crate::ui::{
    design::blend_color,
    fx::wires::rope::{N, Shape, lerp},
};
use gpui::{Bounds, PathBuilder, Window, canvas, fill, point, rgba, size};
use std::time::Instant;

fn trace((from, to): Link, mut bezier: impl FnMut(XY, XY, XY)) {
    let (x, y) = board::endpoint(Jack::Send(from));
    let (u, v) = board::endpoint(Jack::Receive(to));
    let span = u - x;
    let lane = ((from as u8 * 3 + to as u8) % 6) as f32;
    if (0.0..=100.).contains(&span) {
        let sag = if (y - v).abs() < 18. {
            15. + lane * 2.
        } else {
            2.
        };
        bezier(
            (u, v),
            (x + span * 0.43, y + sag),
            (u - span * 0.43, v + sag),
        );
        return;
    }
    // Let a series patch turn through the gap between the two cards.
    // Both ends stay outside their jacks, even when wired B to A.
    if matches!(
        (from, to.node()),
        (Node::Filter, Node::FilterB) | (Node::FilterB, Node::Filter)
    ) && !to.is_cv()
    {
        let rail = board::filter_gap();
        let right = x + 28.;
        let left = u - 28.;
        let dir = (v - y).signum();
        bezier((right, y + dir * 15.), (x + 18., y), (right, y));
        bezier((x, rail), (right, rail - dir * 8.), (right, rail));
        bezier((u, rail), (x - 34., rail + 4.), (u + 34., rail + 4.));
        bezier((left, v - dir * 15.), (left, rail), (left, rail + dir * 8.));
        bezier((u, v), (left, v), (u - 18., v));
        return;
    }
    // A cable skipping over another card runs along an outside rail.
    let back = span < 0.;
    let dir = if back { -1. } else { 1. };
    let rail = if back {
        8. + lane * 3.
    } else {
        board::HEIGHT - 26. + lane * 3.
    };
    let a = x + 22. + lane * 2.5;
    let b = u - 22. - lane * 2.5;
    let r = 14.;
    bezier((a, y + r * dir), (x + 18., y), (a, y));
    bezier((a + r * dir, rail), (a, rail - r * dir), (a, rail));
    bezier(
        (b - r * dir, rail),
        (a + span * 0.28, rail + 4.),
        (b - span * 0.28, rail + 4.),
    );
    bezier((b, v + r * dir), (b, rail), (b, rail - r * dir));
    bezier((u, v), (b, v), (u - 18., v));
}

pub(super) fn ends((from, to): Link) -> (XY, XY) {
    (
        board::endpoint(Jack::Send(from)),
        board::endpoint(Jack::Receive(to)),
    )
}
pub(super) fn dist(a: XY, b: XY) -> f32 {
    (a.0 - b.0).hypot(a.1 - b.1)
}
fn segment(p: XY, a: XY, b: XY) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let t = ((p.0 - a.0) * dx + (p.1 - a.1) * dy) / (dx * dx + dy * dy).max(1e-5);
    dist(p, lerp(a, b, t.clamp(0., 1.)))
}
pub(super) fn hit(wires: &[Wire], p: XY) -> Option<Link> {
    let mut near = 6.5;
    let mut best = None;
    for &wire in wires {
        let id = link(wire);
        let (mut start, end) = ends(id);
        if p.0 < start.0.min(end.0) - 40. || p.0 > start.0.max(end.0) + 40. {
            continue;
        }
        let mut d =
            segment(p, start, (start.0 + 14., start.1)).min(segment(p, end, (end.0 - 14., end.1)));
        trace(id, |to, c1, c2| {
            let mut prev = start;
            for i in 1..=20 {
                let t = i as f32 / 20.;
                let mid = lerp(c1, c2, t);
                let q = lerp(
                    lerp(lerp(start, c1, t), mid, t),
                    lerp(mid, lerp(c2, to, t), t),
                    t,
                );
                d = d.min(segment(p, prev, q));
                prev = q;
            }
            start = to;
        });
        if d <= near {
            best = Some(id);
            near = d;
        }
    }
    best
}

struct Lead {
    a: XY,
    b: XY,
    color: u32,
    lit: bool,
}
fn draw(
    window: &mut Window,
    bounds: Bounds<gpui::Pixels>,
    lead: Lead,
    shape: Result<Link, &Shape>,
) {
    let Lead { a, b, color, lit } = lead;
    let at = |x: f32, y: f32| point(bounds.left() + px(x), bounds.top() + px(y));
    let edge = blend_color(color, 0x0e1021, 50);
    let diameter = if lit { 8. } else { 6. };
    for (stroke, ink, dy) in [
        (diameter + 1.8, 0x0d061274, 2.5),
        (diameter + 0.8, (edge << 8) | 255, 0.4),
        (diameter - 0.65, (color << 8) | 255, -0.15),
        (1.2, (blend_color(color, 0xffffff, 56) << 8) | 255, -1.5),
    ] {
        let mut path = PathBuilder::stroke(px(stroke));
        path.move_to(at(a.0, a.1 + dy));
        let mut curve = |to: XY, c1: XY, c2: XY| {
            let p = |(x, y)| at(x, y + dy);
            path.cubic_bezier_to(p(to), p(c1), p(c2));
        };
        match shape {
            Ok(pair) => trace(pair, curve),
            Err(points) => {
                for i in 0..N {
                    let (p, q) = (points[i], points[i + 1]);
                    let (prev, next) = (points[i.saturating_sub(1)], points[(i + 2).min(N)]);
                    curve(
                        q,
                        (p.0 + (q.0 - prev.0) / 6., p.1 + (q.1 - prev.1) / 6.),
                        (q.0 - (next.0 - p.0) / 6., q.1 - (next.1 - p.1) / 6.),
                    );
                }
            }
        }
        if let Ok(path) = path.build() {
            window.paint_path(path, rgba(ink));
        }
    }
    for ((x, y), dir) in [(a, 1.), (b, -1.)] {
        let mut rect = |dx: f32, w: f32, h: f32, dy: f32, ink: u32| {
            let l = if dir > 0. { x + dx } else { x - dx - w };
            window.paint_quad(
                fill(
                    Bounds::new(at(l, y + dy - h * 0.5), size(px(w), px(h))),
                    rgb(ink),
                )
                .corner_radii(px(1.2)),
            );
        };
        rect(0., 15., 10., 0., 0x272432);
        rect(0., 5., 10., 0., 0x827e88);
        rect(0., 5., 2., -2.5, 0xe1e4ed);
        rect(5., 10., 8., 0., edge);
        rect(5., 10., 5.5, -0.6, color);
        for dx in [7., 10., 13.] {
            rect(dx, 1., 8., 0., edge);
        }
    }
}
pub(super) fn fixed(app: &DawApp, wires: &[Wire]) -> impl IntoElement + use<> {
    let ui = &app.synth_ui.lab_patchbay;
    let leads = wires
        .iter()
        .map(|&w| {
            let id = link(w);
            let lit = Some(id) == ui.focus;
            let (a, b) = ends(id);
            let mut color = board::ink(w.from);
            if !lit && (board::muted(app, w.from) || ui.focus.is_some()) {
                color = blend_color(color, app.ds.bg, 58);
            }
            (id, Lead { a, b, color, lit })
        })
        .collect::<Vec<_>>();
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            for (id, lead) in leads {
                draw(window, bounds, lead, Ok(id));
            }
        },
    )
    .absolute()
    .inset_0()
}
pub(super) fn moving(ui: &Patchbay, d: gesture::Drag) -> impl IntoElement + use<> {
    let anchor = board::endpoint(d.anchor);
    let target = board::jack_at(d.pos, 13.).filter(|p| d.anchor.pair(*p).is_some());
    let tip = target.map(board::endpoint).unwrap_or(d.pos);
    let (a, b, color) = match d.anchor {
        Jack::Send(n) => (anchor, tip, board::ink(n)),
        Jack::Receive(_) => (
            tip,
            anchor,
            target.map(|p| board::ink(p.node())).unwrap_or(0x38cbd4),
        ),
    };
    let now = Instant::now();
    let mut cord = ui.cord.borrow_mut();
    let rope = cord.get_or_insert_with(|| Rope::new(a, b, now));
    let moving = rope.move_ends(a, b, now);
    let points = rope.points;
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            if moving {
                window.request_animation_frame();
            }
            draw(
                window,
                bounds,
                Lead {
                    a,
                    b,
                    color,
                    lit: true,
                },
                Err(&points),
            );
        },
    )
    .absolute()
    .inset_0()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lab440_can_pick_jackets_in_both_directions() {
        for pair in [
            (Node::Mix, Input::Filter),
            (Node::Filter, Input::FilterB),
            (Node::FilterB, Input::Filter),
            (Node::Filter, Input::FilterBHP12),
            (Node::FilterB, Input::FilterLP12),
            (Node::Mix, Input::FilterB),
            (Node::FilterB, Input::Vca),
            (Node::Mix, Input::Body),
            (Node::Drive, Input::Presence),
            (Node::Mix, Input::BodyLow),
            (Node::Filter, Input::PresenceLow),
            (Node::Vco2, Input::Out),
            (Node::Pressure, Input::Pitch1),
        ] {
            let mut start = ends(pair).0;
            let wires = [Wire {
                from: pair.0,
                to: pair.1,
                amount: 1.,
            }];
            trace(pair, |end, a, b| {
                let middle = lerp(a, b, 0.5);
                let p = lerp(
                    lerp(lerp(start, a, 0.5), middle, 0.5),
                    lerp(middle, lerp(b, end, 0.5), 0.5),
                    0.5,
                );
                assert_eq!(hit(&wires, p), Some(pair));
                start = end;
            });
        }
    }
}
