//! Keep the search line anchored as matches come and go.
use gpui::{Pixels, Size};

pub(super) const ROW: f32 = 32.;
pub(super) const SEARCH: f32 = 50.;
pub(super) const ACTIONS: f32 = 32.;
pub(super) const FOOTER: f32 = 36.;
pub(super) const LIST_PAD: f32 = 4.;
const FIXED: f32 = SEARCH + ACTIONS + FOOTER + 2. * LIST_PAD + 2.;
const PAGE: usize = 8;

#[derive(Clone, Copy)]
pub(super) struct BrowserLayout {
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
    pub drawer: f32,
}

impl BrowserLayout {
    pub(super) fn new(viewport: Size<Pixels>, results: usize, expanded: bool) -> Self {
        let w = f32::from(viewport.width);
        let h = f32::from(viewport.height);
        let width = (w - 16.).clamp(1., 648.);
        let full = FIXED + PAGE as f32 * ROW;
        let top = (h * 0.17).min(h - full - 12.).max(8.);
        let available = (h - top - 8.).max(1.);
        let drawer = if expanded {
            (available - FIXED - 3. * ROW).clamp(0., 96.)
        } else {
            0.
        };
        let normal = if results == 0 { 4 } else { results.min(PAGE) };
        let capacity = ((full.min(available) - FIXED - drawer) / ROW)
            .floor()
            .max(1.);
        let height = (FIXED + drawer + ROW * capacity.min(normal as f32)).min(available);
        Self {
            width,
            height,
            top,
            left: (w - width) / 2.,
            drawer,
        }
    }

    pub(super) fn show_format(self) -> bool {
        self.width >= 390.
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{px, size};

    #[test]
    fn device_browser_reserves_room_for_the_name_before_showing_details() {
        for (w, h) in [(320., 320.), (476., 416.), (859., 544.), (1600., 1000.)] {
            let viewport = size(px(w), px(h));
            let full = BrowserLayout::new(viewport, 420, false);
            let room = full.width - 94. - if full.show_format() { 68. } else { 0. };
            assert!(room >= 210.);
            assert!(full.width <= 648. && full.left >= 8.);
            if h >= 416. {
                assert_eq!(full.height, FIXED + 8. * ROW);
            }
            for matches in [0, 1, 8, 1024] {
                for expanded in [false, true] {
                    let layout = BrowserLayout::new(viewport, matches, expanded);
                    assert_eq!(
                        (layout.left, layout.top, layout.width),
                        (full.left, full.top, full.width)
                    );
                    assert!(layout.top + layout.height <= h - 8.);
                    let rows = (layout.height - FIXED - layout.drawer) / ROW;
                    assert!(rows >= 1. && rows <= 8. && rows.fract() == 0.);
                    if matches == 1 {
                        assert_eq!(rows, 1.);
                    }
                }
            }
        }
    }
}
