use super::*;
use gpui::{PathBuilder, canvas, point};

type XY = (f32, f32);
pub(super) fn cables(
    ds: &DesignSystem,
    coords: BTreeMap<(Pin, bool), XY>,
    e: &Editor,
    drag: Option<(Pin, f32, f32)>,
    height: f32,
) -> impl IntoElement + use<> {
    let mut cables = vec![];
    let focus = drag.map(|d| d.0).or(e.pick);
    for wire in &e.draft.0 {
        let Some(&a) = coords.get(&(wire.0, true)) else {
            continue;
        };
        let Some(&b) = coords.get(&(wire.1, false)) else {
            continue;
        };
        let color = paint_color(ds, wire.0);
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
            wire.0.2,
        ));
    }
    if let Some((pin, x, y)) = drag
        && let Some(&a) = coords.get(&(pin, true))
    {
        cables.push((a, (x, y), paint_color(ds, pin), true, pin.2));
    }
    let border = ds.panel_dark;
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
            for ((x, y), (u, v), color, lit, ch) in cables {
                let span = u - x;
                let lane = (ch % 4) as f32;
                let long = span > GAP + CARD || span < 0.;
                for (stroke, ink, dy) in [
                    (if lit { 7. } else { 5.5 }, border, 1.),
                    (if lit { 4.2 } else { 3.2 }, color, 0.),
                    (1., blend_color(color, 0xffffff, 35), -0.8),
                ] {
                    let mut path = PathBuilder::stroke(px(stroke));
                    path.move_to(at(x, y + dy));
                    if long {
                        let rail = if span < 0. {
                            TOP - 12. - lane * 6.
                        } else {
                            height - 34. + lane * 7.
                        };
                        let bend = if span < 0. { -1. } else { 1. };
                        let lead = if span < 0. {
                            23. + lane * 10.
                        } else {
                            28. + lane * 9.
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
                            18. + lane * 6.
                        };
                        let curl = (span * 0.4).clamp(12., 82.);
                        path.cubic_bezier_to(
                            at(u, v + dy),
                            at(x + curl, y + sag + dy),
                            at(u - curl, v + sag + dy),
                        );
                    }
                    if let Ok(path) = path.build() {
                        window.paint_path(path, rgb(ink));
                    }
                }
            }
        },
    )
    .absolute()
    .inset_0()
}
