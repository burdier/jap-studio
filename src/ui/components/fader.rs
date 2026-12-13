//! Shared rail geometry for native sliders and channel controls.
//! Values and marks are fractions. Callers own their dB or parameter scales.
use super::tree::TreeStyle;
use crate::ui::{DesignSystem, design::blend_color};
use gpui::{
    Bounds, IntoElement, Pixels, Point, Window, canvas, fill, point, prelude::*, px, rgb, size,
};

#[derive(Clone, Copy)]
pub(in crate::ui) enum Scale {
    Linear,
    Level(f32),
    Pan,
}

#[derive(Clone, Copy)]
pub(in crate::ui) enum Rail {
    Horizontal,
    Vertical,
}

impl Rail {
    fn inset(self) -> f32 {
        match self {
            Self::Horizontal => 0.,
            Self::Vertical => 9.,
        }
    }
    pub fn travel(self, bounds: Bounds<Pixels>) -> f32 {
        let length = match self {
            Self::Horizontal => bounds.size.width,
            Self::Vertical => bounds.size.height,
        };
        (f32::from(length) - 2. * self.inset()).max(1.)
    }
    pub fn pick(self, bounds: Bounds<Pixels>, position: Point<Pixels>) -> f32 {
        let offset = match self {
            Self::Horizontal => position.x - bounds.left(),
            Self::Vertical => bounds.bottom() - position.y,
        };
        ((f32::from(offset) - self.inset()) / self.travel(bounds)).clamp(0., 1.)
    }
    fn at(self, bounds: Bounds<Pixels>, fraction: f32) -> Pixels {
        let offset = px(self.inset() + self.travel(bounds) * fraction.clamp(0., 1.));
        match self {
            Self::Horizontal => bounds.left() + offset,
            Self::Vertical => bounds.bottom() - offset,
        }
    }
    pub fn paint(
        self,
        bounds: Bounds<Pixels>,
        style: TreeStyle,
        scale: Scale,
        value: f32,
        color: u32,
        window: &mut Window,
    ) {
        let w = f32::from(bounds.size.width);
        let h = f32::from(bounds.size.height);
        let vertical = matches!(self, Self::Vertical);
        if w < 3. || h < 3. || (vertical && h < 20.) {
            return;
        }
        let start = if matches!(scale, Scale::Pan) { 0.5 } else { 0. };
        let marker = match scale {
            Scale::Linear => None,
            Scale::Level(unity) => Some(unity),
            Scale::Pan => Some(0.5),
        };
        let at = |f| self.at(bounds, f);
        let x = bounds.left() + bounds.size.width * 0.5;
        let y = bounds.top() + bounds.size.height * 0.5;
        let mut rect = |left, top, width: f32, height: f32, r: f32, ink| {
            if width > 0. && height > 0. {
                window.paint_quad(
                    fill(
                        Bounds::new(point(left, top), size(px(width), px(height))),
                        rgb(ink),
                    )
                    .corner_radii(px(r)),
                );
            }
        };
        let active = blend_color(color, style.text, 14);
        let rail = blend_color(style.panel, style.text, 13);
        let low = at(start).min(at(value));
        let length = f32::from(at(start) - at(value)).abs();
        if vertical {
            rect(x - px(2.), at(1.), 4., self.travel(bounds), 2., rail);
            rect(x - px(1.5), low, 3., length, 1.5, active);
            for tick in [0., 0.25, 0.5, 0.75, 1.] {
                rect(x - px(11.), at(tick), 3., 1., 0., style.muted);
            }
            if let Some(mark) = marker {
                rect(x - px(11.), at(mark), 6., 1.5, 0., style.text);
            }
            let cap = w.min(24.);
            rect(
                x - px(cap * 0.5),
                at(value) - px(7.),
                cap,
                14.,
                3.,
                style.muted,
            );
            rect(
                x - px(cap * 0.5 - 1.),
                at(value) - px(6.),
                cap - 2.,
                12.,
                2.,
                style.hover,
            );
            rect(
                x - px(cap * 0.5 - 3.),
                at(value) - px(1.),
                cap - 6.,
                2.,
                1.,
                active,
            );
        } else {
            let height = (h - 2.).clamp(2., 5.);
            rect(bounds.left(), y - px(height * 0.5), w, height, 2., rail);
            rect(low, y - px(height * 0.5), length, height, 2., active);
            if let Some(mark) = marker {
                rect(at(mark) - px(0.5), bounds.top(), 1., h, 0., style.muted);
            }
            let thumb = at(value).clamp(bounds.left() + px(1.5), bounds.right() - px(1.5));
            rect(thumb - px(1.5), bounds.top(), 3., h, 1., style.text);
        }
    }
}

pub(in crate::ui) fn track_bar(
    ds: &DesignSystem,
    width: f32,
    scale: Scale,
    value: f32,
    color: u32,
) -> impl IntoElement + use<> {
    let style = TreeStyle::from(ds);
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            Rail::Horizontal.paint(bounds, style, scale, value, color, window)
        },
    )
    .w(px(width))
    .h(px(ds.control_bar_height.clamp(4., 7.) + 2.))
    .flex_shrink_0()
}

/// Compact sends share space with their label and percentage.
pub(in crate::ui) fn send_fill(value: f32, color: u32) -> gpui::Div {
    gpui::div()
        .absolute()
        .left_0()
        .top_0()
        .bottom_0()
        .w(gpui::relative(value.clamp(0., 1.)))
        .bg(gpui::rgba((color << 8) | 0x44))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pointer_matches_mark_at_nonzero_panel_origin() {
        let bounds = Bounds::new(point(px(100.), px(12.)), size(px(160.), px(118.)));
        for (axis, position) in [
            (Rail::Horizontal, point(px(220.), px(30.))),
            (Rail::Vertical, point(px(130.), px(46.))),
        ] {
            assert_eq!(axis.pick(bounds, position), 0.75);
            let coord = axis.at(bounds, 0.75);
            assert_eq!(
                coord,
                match axis {
                    Rail::Horizontal => position.x,
                    Rail::Vertical => position.y,
                }
            );
        }
        assert_eq!(Rail::Vertical.pick(bounds, bounds.origin), 1.);
        assert_eq!(Rail::Horizontal.pick(bounds, point(px(75.), px(45.))), 0.);
    }
}
