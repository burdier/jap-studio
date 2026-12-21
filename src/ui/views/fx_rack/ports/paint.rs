use super::*;
use elevate::musical::fx::wiring::Cable;
use gpui::{Bounds, PathBuilder, canvas, fill, point, size};

fn long_routes(e: &Editor) -> Vec<Cable> {
    let mut routes = e
        .draft
        .0
        .iter()
        .copied()
        .filter(|Cable(a, b)| {
            let end = if b.0 == OUTPUT {
                e.layout.0.len() + 1
            } else {
                b.0 as usize
            };
            end > a.0 as usize + 1
        })
        .collect::<Vec<_>>();
    routes.sort_by_key(|Cable(a, b)| (b.0, a.0, a.1, a.2, b.1, b.2));
    routes
}
pub(super) fn extra_height(e: &Editor) -> f32 {
    long_routes(e).len().min(10).saturating_sub(1) as f32 * 10.
}

type XY = (f32, f32);
type Lead = (XY, XY, u32, bool, u8);
pub(super) fn cables(
    ds: &DesignSystem,
    coords: BTreeMap<(Pin, bool), XY>,
    e: &Editor,
    drag: Option<(Pin, f32, f32)>,
    height: f32,
    plain: bool,
) -> impl IntoElement + use<> {
    let mut cables = vec![];
    let routes = long_routes(e);
    let focus = drag.map(|d| d.0).or(e.pick);
    for wire in &e.draft.0 {
        let Some(&a) = coords.get(&(wire.0, true)) else {
            continue;
        };
        let Some(&b) = coords.get(&(wire.1, false)) else {
            continue;
        };
        let color = paint_color(wire.0, Some(wire.1));
        let lit = focus == Some(wire.0);
        cables.push((
            a,
            b,
            if focus.is_some() && !lit {
                blend_color(ds.bg, color, 40)
            } else {
                color
            },
            lit,
            routes
                .binary_search_by_key(
                    &(wire.1.0, wire.0.0, wire.0.1, wire.0.2, wire.1.1, wire.1.2),
                    |Cable(a, b)| (b.0, a.0, a.1, a.2, b.1, b.2),
                )
                .map_or(wire.0.2 % 4, |i| (i % 10) as u8),
        ));
    }
    if let Some((pin, x, y)) = drag
        && let Some(&a) = coords.get(&(pin, true))
    {
        cables.push((a, (x, y), paint_color(pin, None), true, pin.2 % 2));
    }
    draw(ds, cables, height, extra_height(e), plain)
}
pub(super) fn draw(
    ds: &DesignSystem,
    mut cables: Vec<Lead>,
    height: f32,
    extra: f32,
    plain: bool,
) -> impl IntoElement + use<> {
    cables.sort_by_key(|c| c.3);
    let shadow = if plain {
        blend_color(ds.bg, 0x161422, 19)
    } else {
        0x161422
    };
    let grid = blend_color(ds.bg, ds.muted, 17);
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let at = |x: f32, y: f32| point(bounds.left() + px(x), bounds.top() + px(y));
            let visible = window.content_mask().bounds;
            let left = f32::from((visible.left() - bounds.left()).max(px(0.)));
            let right = f32::from((visible.right() - bounds.left()).min(bounds.size.width));
            let top = f32::from((visible.top() - bounds.top()).max(px(0.)));
            let bottom = f32::from((visible.bottom() - bounds.top()).min(bounds.size.height));
            if plain {
                let mut gridpath = PathBuilder::stroke(px(1.4));
                for x in (left / 20.) as usize..=(right.max(0.) / 20.) as usize {
                    for y in (top / 20.) as usize..=(bottom.max(0.) / 20.) as usize {
                        let (x, y) = (x as f32 * 20. + 10., y as f32 * 20. + 10.);
                        gridpath.move_to(at(x, y));
                        gridpath.line_to(at(x + 1.5, y));
                    }
                }
                if let Ok(path) = gridpath.build() {
                    window.paint_path(path, rgb(grid));
                }
            }
            for ((x, y), (u, v), color, lit, ch) in cables {
                let span = u - x;
                let lane = ch as f32;
                if x.min(u) > right + 120. || x.max(u) < left - 120. {
                    continue;
                }
                let long = span > GAP + CARD || span < 0.;
                let edge = blend_color(color, 0x13121b, 52);
                let diameter = if lit { 8. } else { 6.4 };
                for (stroke, ink, dy) in [
                    (diameter + 1.8, shadow, 2.5),
                    (diameter + 0.8, edge, 0.4),
                    (diameter - 0.6, color, -0.15),
                    (1.25, blend_color(color, 0xffffff, 56), -1.5),
                ] {
                    let mut path = PathBuilder::stroke(px(stroke));
                    path.move_to(at(x, y + dy));
                    if long {
                        let rail = if span < 0. {
                            TOP - 12. - lane * 6.
                        } else {
                            height - 30. - extra + (lane * 10.).min(extra)
                        };
                        let bend = if span < 0. { -1. } else { 1. };
                        let lead = if span < 0. {
                            23. + lane * 10.
                        } else {
                            29. + lane.min(5.) * 8.
                        };
                        let ax = x + lead;
                        let bx = u - lead;
                        let bend_x = if span < 0. { 22. } else { 36. };
                        let ay = rail + dy;
                        path.cubic_bezier_to(
                            at(ax, y + dy + 30. * bend),
                            at(ax - 4., y + dy),
                            at(ax, y + dy + 6. * bend),
                        );
                        path.cubic_bezier_to(
                            at(ax + bend * bend_x, ay),
                            at(ax, ay - 12. * bend),
                            at(ax, ay),
                        );
                        path.cubic_bezier_to(
                            at(bx - bend * bend_x, ay),
                            at(ax + span * 0.3, ay + bend * 6.),
                            at(bx - span * 0.3, ay + bend * 6.),
                        );
                        path.cubic_bezier_to(
                            at(bx, v + dy + 30. * bend),
                            at(bx, ay),
                            at(bx, ay - 12. * bend),
                        );
                        path.cubic_bezier_to(
                            at(u, v + dy),
                            at(bx, v + dy + 6. * bend),
                            at(bx + 4., v + dy),
                        );
                    } else {
                        let sag = if (v - y).abs() > 18. {
                            5.
                        } else {
                            23. + lane * 5.
                        };
                        let curl = (span * 0.4).clamp(12., 82.);
                        path.cubic_bezier_to(
                            at(u, v + dy),
                            at(x + curl, y + sag + dy),
                            at(u - curl, v + sag + dy),
                        );
                    }
                    if let Ok(path) = path.build() {
                        window.paint_path(
                            path,
                            rgba((ink << 8) | if ink == shadow { 0x60 } else { 0xff }),
                        );
                    }
                }
                // Small metal sleeves and ribbed strain reliefs at the panel edge.
                for (sx, sy, dir) in [(x, y, 1.), (u, v, -1.)] {
                    let mut sleeve = |offset: f32, w: f32, h: f32, dy: f32, ink: u32| {
                        let l = if dir > 0. {
                            sx + offset
                        } else {
                            sx - offset - w
                        };
                        window.paint_quad(
                            fill(
                                Bounds::new(at(l, sy - h * 0.5 + dy), size(px(w), px(h))),
                                rgb(ink),
                            )
                            .corner_radii(px(1.4)),
                        );
                    };
                    sleeve(0., 17., 10., 0., 0x28242f);
                    sleeve(1., 5., 11., 0., 0x545464);
                    sleeve(1., 5., 2.5, -2.6, 0xe4e2d9);
                    sleeve(6., 9., 8., 0., edge);
                    sleeve(6., 9., 5.5, -0.7, color);
                    for dx in [8., 11., 14.] {
                        sleeve(dx, 1., 8., 0., edge);
                    }
                }
            }
        },
    )
    .absolute()
    .inset_0()
}
