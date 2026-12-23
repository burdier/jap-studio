//! Rack movement is visual until release. Hit zones use the measured card,
//! including any sidechain wing and the current horizontal scroll offset.
use super::*;
use gpui::{Bounds, Pixels, Stateful, canvas, fill, point, size};
use std::cell::Cell;

fn placement(id: FxId, container: bool, frac: f32) -> FxPlacement {
    if container && (0.23..=0.77).contains(&frac) {
        FxPlacement::Inside(Some(id))
    } else if frac < 0.5 {
        FxPlacement::Before(id)
    } else {
        FxPlacement::After(id)
    }
}
fn position(bounds: Bounds<Pixels>, x: Pixels) -> f32 {
    f32::from(x - bounds.left()) / f32::from(bounds.size.width).max(1.)
}

fn unchanged(nodes: &[FxNode], source: FxId, place: FxPlacement) -> bool {
    let (a, b) = match place {
        FxPlacement::Before(id) => (source, id),
        FxPlacement::After(id) => (id, source),
        FxPlacement::Inside(_) => return false,
    };
    a == b
        || nodes
            .windows(2)
            .any(|pair| pair[0].id == a && pair[1].id == b)
        || nodes
            .iter()
            .any(|n| n.children().is_some_and(|c| unchanged(c, source, place)))
}

impl DawApp {
    fn drop_fx_at(
        &mut self,
        track: TrackId,
        drag: &FxDrag,
        place: FxPlacement,
        cx: &mut Context<Self>,
    ) {
        cx.stop_propagation();
        cx.notify();
        if drag.track != track {
            self.transfer_fx_node(drag.track, drag.node, track, self.alt_modifier, cx);
            return;
        }
        let target = match place {
            FxPlacement::Before(id) | FxPlacement::After(id) => Some(id),
            FxPlacement::Inside(id) => id,
        };
        if !self.fx_chain(track).is_some_and(|chain| {
            accepts_card_drop(chain, drag, track, target)
                && !unchanged(chain.nodes(), drag.node, place)
        }) {
            return;
        }
        self.commit_history_now("");
        match self.edit_fx(track, FxEdit::Move(drag.node, place)) {
            Ok(()) => self.commit_history_now("FX · Move"),
            Err(e) => self.status_message = e,
        }
    }
    pub(super) fn fx_drop_gap(
        &self,
        gap: Div,
        track: TrackId,
        place: FxPlacement,
        cx: &mut Context<Self>,
    ) -> Div {
        let accent = self.ds.accent;
        gap.drag_over::<FxDrag>(move |s, _, _, _| {
            s.text_color(rgb(accent)).bg(rgba((accent << 8) | 0x38))
        })
        .on_drop(cx.listener(move |this, d: &FxDrag, _, cx| this.drop_fx_at(track, d, place, cx)))
    }

    pub(super) fn fx_drop_card(
        &self,
        card: Div,
        track: TrackId,
        id: FxId,
        container: bool,
        cx: &mut Context<Self>,
    ) -> (Stateful<Div>, impl IntoElement + use<>) {
        let accent = self.ds.accent;
        let cyan = self.ds.cyan;
        let bounds = Rc::new(Cell::new(Bounds::<Pixels>::default()));
        let measured = bounds.clone();
        let over = Rc::new(Cell::new(false));
        let hover = over.clone();
        let card = card
            .id(("fx-device-card", id.0 as usize))
            .relative()
            .drag_over::<FxDrag>(move |s, d, _, _| {
                if d.track != track {
                    return s.border_color(rgb(accent));
                }
                hover.set(d.node != id);
                s
            })
            .on_drop(cx.listener(move |this, drag: &FxDrag, w, cx| {
                let at = position(bounds.get(), w.mouse_position().x);
                this.drop_fx_at(track, drag, placement(id, container, at), cx)
            }));
        let marker = canvas(
            move |b, _, _| measured.set(b),
            move |b, (), w, _| {
                if !over.take() {
                    return;
                }
                let place = placement(id, container, position(b, w.mouse_position().x));
                if matches!(place, FxPlacement::Inside(_)) {
                    w.paint_quad(fill(b, rgba((cyan << 8) | 0x2a)));
                    return;
                }
                let x = if matches!(place, FxPlacement::Before(_)) {
                    b.left() + px(2.)
                } else {
                    b.right() - px(5.)
                };
                let h = b.size.height;
                if h < px(12.) {
                    return;
                }
                w.paint_quad(fill(
                    Bounds::new(point(x, b.top() + px(3.)), size(px(3.), h - px(6.))),
                    rgb(accent),
                ));
                for y in [b.top() + px(3.), b.bottom() - px(6.)] {
                    w.paint_quad(fill(
                        Bounds::new(point(x - px(2.), y), size(px(7.), px(3.))),
                        rgb(accent),
                    ));
                }
            },
        )
        .absolute()
        .size_full();
        (card, marker)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rack_drop_uses_visible_card_edges_and_container_center() {
        let b = Bounds::new(point(px(-40.), px(80.)), size(px(300.), px(190.)));
        let id = FxId(7);
        assert!(matches!(
            placement(id, false, position(b, px(60.))),
            FxPlacement::Before(FxId(7))
        ));
        assert!(matches!(
            placement(id, false, position(b, px(120.))),
            FxPlacement::After(FxId(7))
        ));
        assert!(matches!(
            placement(id, true, 0.5),
            FxPlacement::Inside(Some(FxId(7)))
        ));
        assert!(matches!(placement(id, true, 0.1), FxPlacement::Before(_)));
        assert!(matches!(placement(id, true, 0.95), FxPlacement::After(_)));
    }
}
