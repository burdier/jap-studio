//! Fixed details use the GPUI SVG atlas. Each mask is rasterized once per
//! device size instead of sending the same strokes through MSAA every frame.
use gpui::{IntoElement, Styled, canvas, rgba};
use std::{fmt::Write, sync::LazyLock};

struct Mask {
    key: &'static str,
    svg: String,
    color: u32,
}

fn layers(masks: &'static [Mask; 2]) -> impl IntoElement + Styled {
    canvas(
        |_, _, _| (),
        move |bounds, (), window, cx| {
            for mask in masks {
                let _ = window.paint_svg(
                    bounds,
                    mask.key.into(),
                    Some(mask.svg.as_bytes()),
                    Default::default(),
                    rgba(mask.color).into(),
                    cx,
                );
            }
        },
    )
}

pub(super) fn grain(right: bool) -> impl IntoElement + Styled {
    static LEFT: LazyLock<[Mask; 2]> = LazyLock::new(|| walnut(false));
    static RIGHT: LazyLock<[Mask; 2]> = LazyLock::new(|| walnut(true));
    layers(if right { &RIGHT } else { &LEFT })
}

fn walnut(right: bool) -> [Mask; 2] {
    let keys = if right {
        ["lab440/wood-right-shadow", "lab440/wood-right-light"]
    } else {
        ["lab440/wood-left-shadow", "lab440/wood-left-light"]
    };
    [false, true].map(|light| {
        let mut svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="{}" fill="none" stroke="black">"#,
            super::HEIGHT
        );
        for i in 0..28 {
            if (i % 3 == 0) != light {
                continue;
            }
            let k = i as f32 + if right { 3. } else { 0. };
            let width = if i % 4 == 0 { 1.25 } else { 0.54 };
            let _ = write!(svg, r#"<polyline stroke-width="{width}" points=""#);
            for j in 0..=14 {
                let t = j as f32 / 14.;
                let x = i as f32 * 0.9 + 1.4 * (t * 6. + k * 0.18).sin() + 0.5 * (t * 14. + k).sin();
                let _ = write!(svg, "{x:.3},{:.3} ", t * super::HEIGHT);
            }
            svg.push_str("\"/>");
        }
        svg.push_str("</svg>");
        Mask {
            key: keys[usize::from(light)],
            svg,
            color: if light { 0xf4be8731 } else { 0x270e053a },
        }
    })
}

pub(super) fn diameter(orange: bool) -> f32 {
    if orange { 52. } else { 44. }
}

// The kit still paints the live arc and needle above these two masks.
pub(super) fn bezel(orange: bool) -> impl IntoElement + Styled {
    static BLACK: LazyLock<[Mask; 2]> = LazyLock::new(|| graduations(false));
    static ORANGE: LazyLock<[Mask; 2]> = LazyLock::new(|| graduations(true));
    layers(if orange { &ORANGE } else { &BLACK })
}

fn graduations(orange: bool) -> [Mask; 2] {
    let r = diameter(orange) * 0.5;
    let mut ticks = String::new();
    for i in 0..=20 {
        let angle = (135. + i as f32 * 13.5).to_radians();
        for (cmd, len) in [('M', r + 1.4), ('L', r + if i % 5 == 0 { 6. } else { 3.8 })] {
            let _ = write!(
                ticks,
                "{cmd}{:.3},{:.3}",
                33. + angle.cos() * len,
                33. + angle.sin() * len
            );
        }
    }
    let mut teeth = String::new();
    for i in -10..=10 {
        let dx = (r - 3.) * i as f32 / 10.;
        let edge = ((r - 1.).powi(2) - dx * dx).sqrt();
        let _ = write!(teeth, "M{:.3},{:.3}v4", 33. + dx, 32. + edge);
    }
    let svg = |d: String, width: f32| {
        format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="66" height="66"><path d="{d}" stroke="black" stroke-width="{width}" fill="none"/></svg>"#
        )
    };
    [
        Mask {
            key: if orange {
                "lab440/ticks-52"
            } else {
                "lab440/ticks-44"
            },
            svg: svg(ticks, 1.),
            color: 0x70695eff,
        },
        Mask {
            key: if orange {
                "lab440/teeth-52"
            } else {
                "lab440/teeth-44"
            },
            svg: svg(teeth, 0.8),
            color: if orange { 0x611a0aa0 } else { 0x090909af },
        },
    ]
}
