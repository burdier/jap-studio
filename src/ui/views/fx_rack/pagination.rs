//! Page the actual strip, including expanded sidechains and the trailing insert card.
use super::*;

pub(super) const PADDING: f32 = 6.;
pub(super) const SEPARATOR: f32 = 14.;
const EPS: f32 = 0.5;

fn page_offsets(width: f32, max: f32, cards: impl Iterator<Item = (f32, f32)>) -> Vec<f32> {
    let usable = width - 2. * PADDING;
    if max <= EPS || usable < 40. {
        return Vec::new();
    }
    let mut pages = vec![0.];
    let mut start = 0.;
    for (left, right) in cards {
        if right <= start + usable + EPS {
            continue;
        }
        // Move a partially visible device to the front of the next page.
        // On narrow screens a single expanded editor can span several pages.
        if left > start + EPS {
            start = left.min(max);
            pages.push(start);
        }
        while right > start + usable + EPS && start + EPS < max {
            start = (start + usable).min(max);
            pages.push(start);
        }
        if start + EPS >= max {
            break;
        }
    }
    if start + EPS < max {
        pages.push(max);
    }
    pages
}

fn current_page(pages: &[f32], at: f32) -> usize {
    pages
        .windows(2)
        .take_while(|p| at >= (p[0] + p[1]) * 0.5)
        .count()
}

impl DawApp {
    pub(super) fn paged_strip(&self, strip: Div, cx: &mut Context<Self>) -> Div {
        let handle = self.fx.rack_scroll.clone();
        let entity = cx.weak_entity();
        let previous = self.fx.rack_pages.clone();
        let measured = strip.on_children_prepainted(move |items, window, _| {
            let Some(first) = items.first() else { return };
            let origin = first.left();
            let pages = page_offsets(
                f32::from(handle.bounds().size.width),
                f32::from(handle.max_offset().x),
                items
                    .iter()
                    .filter(|b| f32::from(b.size.width) > SEPARATOR + EPS)
                    .map(|b| (f32::from(b.left() - origin), f32::from(b.right() - origin))),
            );
            if previous.as_ref() != pages.as_slice() {
                let entity = entity.clone();
                window.on_next_frame(move |_, cx| {
                    let _ = entity.update(cx, |app, cx| {
                        app.fx.rack_pages = pages.into();
                        cx.notify();
                    });
                });
            }
        });
        // A block wrapper can report its own clamped width as the scroll extent.
        // A non-shrinking flex child lets GPUI measure the entire chain instead.
        let viewport = div()
            .id("fx-rack-horizontal")
            .flex()
            .items_start()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .overflow_scroll()
            .track_scroll(&self.fx.rack_scroll)
            .on_scroll(cx.listener(|this, event: &gpui::ScrollEvent, _, cx| {
                this.scroll_fx_rack(event);
                cx.stop_propagation();
                cx.notify();
            }))
            .child(measured)
            .into_any_element();
        self.wrap_fx_rack_scrollbars(viewport, cx)
            .when(self.fx.rack_pages.len() > 1, |rack| {
                rack.child(self.rack_pager(cx))
            })
    }

    fn rack_pager(&self, cx: &mut Context<Self>) -> Div {
        let ds = &self.ds;
        let pages = &self.fx.rack_pages;
        let handle = &self.fx.rack_scroll;
        let x = -f32::from(handle.offset().x);
        let current = current_page(pages, x);
        let count = pages.len();
        let button =
            |id: usize, label: String, to: Option<f32>, selected: bool, hint: &'static str| {
                choice_button(ds, label, selected, ds.accent)
                    .id(("fx-rack-page", id))
                    .min_w(px(26.))
                    .h(px(20.))
                    .justify_center()
                    .when(to.is_none(), |b| b.opacity(0.35).cursor_default())
                    .when_some(to, |b, target| {
                        b.tooltip(move |w, cx| Tooltip::new(hint).build(w, cx))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |app, _, _, cx| {
                                    let scroll = &app.fx.rack_scroll;
                                    let mut offset = scroll.offset();
                                    offset.x = -px(target).min(scroll.max_offset().x);
                                    scroll.set_offset(offset);
                                    cx.stop_propagation();
                                    cx.notify();
                                }),
                            )
                    })
            };
        let before = pages.iter().rev().copied().find(|&p| p < x - EPS);
        let after = pages.iter().copied().find(|&p| p > x + EPS);
        let mut row = div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_center()
            .h(px(26.))
            .gap(px(4.))
            .overflow_hidden()
            .bg(rgb(ds.panel_dark))
            .text_size(px(ds.caption()))
            .text_color(rgb(ds.muted))
            .child(button(
                0,
                "◀".into(),
                before,
                false,
                self.tr("rack.previous_page"),
            ));
        let compact = handle.bounds().size.width < px(350.);
        if !compact {
            let first = current.saturating_sub(2).min(count.saturating_sub(5));
            for (i, &stop) in pages.iter().enumerate().skip(first).take(5) {
                row = row.child(button(
                    i + 1,
                    (i + 1).to_string(),
                    Some(stop),
                    i == current,
                    self.tr("rack.go_page"),
                ));
            }
        }
        row.when(compact || count > 5, |r| {
            r.child(format!("{} / {}", current + 1, count))
        })
        .child(button(
            count + 1,
            "▶".into(),
            after,
            false,
            self.tr("rack.next_page"),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mixed_cards_keep_the_last_insert_and_wide_controls_reachable() {
        let cards = [(0., 184.), (208., 544.), (568., 1076.), (1100., 1298.)];
        for usable in [155., 350., 545., 860., 1000., 1298., 1500.] {
            let max = 1298. - usable;
            let pages = page_offsets(usable + 2. * PADDING, max, cards.into_iter());
            if max <= 0. {
                assert!(pages.is_empty());
                continue;
            }
            assert_eq!(pages.first(), Some(&0.));
            assert_eq!(pages.last(), Some(&max));
            for &(left, right) in &cards {
                if right - left <= usable {
                    assert!(pages.iter().any(|&p| p <= left && right <= p + usable));
                }
                for sample in left as usize..right as usize {
                    let x = sample as f32;
                    assert!(pages.iter().any(|&p| p <= x && x < p + usable));
                }
            }
            for (i, &p) in pages.iter().enumerate() {
                assert_eq!(current_page(&pages, p), i);
            }
        }
    }
}
