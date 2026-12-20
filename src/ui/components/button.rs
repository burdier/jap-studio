//! Machined anodized studio controls (Ableton + REAPER tactile bevels and crisp gradients).
use crate::ui::{DesignSystem, design::blend_color};
use gpui::{
    Background, BoxShadow, Div, FontWeight, SharedString, Svg, checkerboard, div,
    linear_color_stop, linear_gradient, prelude::*, px, rgb, rgba, svg,
};

pub(in crate::ui) const MAMEY_LOGO_COLOR: u32 = 0xff6b35;
const HAY_LOGO_SVG: &[u8] = include_bytes!("../../../assets/icons/hay-logo.svg");

/// Official Hay vector logo in Mamey (`#ff6b35`).
pub(in crate::ui) fn brand_logo(size_px: f32) -> Svg {
    svg()
        .data(HAY_LOGO_SVG)
        .size(px(size_px))
        .text_color(rgb(MAMEY_LOGO_COLOR))
}

/// Vertical anodized slope (lit top -> shaded bottom) avoiding flat plastic fills.
pub(in crate::ui) fn machined_fill(ds: &DesignSystem, base: u32) -> Background {
    linear_gradient(
        180.0,
        linear_color_stop(rgb(ds.surface_top(base)), 0.0),
        linear_color_stop(rgb(ds.surface_bottom(base)), 1.0),
    )
}

/// Inverted pocket gradient (darker upper shadow -> lighter lower floor).
pub(in crate::ui) fn recessed_fill(ds: &DesignSystem, base: u32) -> Background {
    if ds.studio() {
        return machined_fill(ds, base);
    }
    let dark = ds.is_dark();
    let top = blend_color(base, 0x000000, if dark { 22 } else { 10 });
    let bottom = blend_color(base, ds.panel, if dark { 14 } else { 20 });
    linear_gradient(
        180.0,
        linear_color_stop(rgb(top), 0.0),
        linear_color_stop(rgb(bottom), 1.0),
    )
}

/// Zero-blur 1px top specular catch + 1px bottom dark etched rim bevel.
pub(in crate::ui) fn machined_bevel(ds: &DesignSystem, strong: bool) -> Vec<BoxShadow> {
    if ds.studio() {
        return Vec::new();
    }
    let (top_rim, bot_rim) = if ds.is_dark() {
        (
            if strong { 0xffffff14 } else { 0xffffff0b },
            if strong { 0x00000058 } else { 0x00000038 },
        )
    } else {
        (
            if strong { 0xffffffc8 } else { 0xffffff88 },
            if strong { 0x0f172a1e } else { 0x0f172a12 },
        )
    };
    vec![
        BoxShadow::new(px(0.0), px(1.0), rgba(top_rim).into()).inset(),
        BoxShadow::new(px(0.0), px(-1.0), rgba(bot_rim).into()).inset(),
    ]
}

/// Fine 1px powder-coat / bead-blasted mineral grain overlay locked to physical pixels.
pub(in crate::ui) fn etched_grain(ds: &DesignSystem) -> Div {
    if ds.studio() {
        return div().absolute();
    }
    div().absolute().inset_0().bg(checkerboard(
        rgba(if ds.is_dark() { 0xffffff02 } else { 0x00000004 }),
        1.0,
    ))
}

/// Crisp machined bevel + tight 1px seam for seated hardware frames (no plastic blur).
pub(in crate::ui) fn panel_shadow(ds: &DesignSystem) -> Vec<BoxShadow> {
    if ds.studio() {
        return Vec::new();
    }
    let mut shadows = machined_bevel(ds, false);
    shadows.push(BoxShadow::new(
        px(0.0),
        px(1.0),
        rgba(if ds.is_dark() { 0x00000048 } else { 0x0f172a14 }).into(),
    ));
    shadows
}

/// Sharp machined bezel for active/selected controls without soft plastic blur.
pub(in crate::ui) fn extruded_shadow(ds: &DesignSystem) -> Vec<BoxShadow> {
    machined_bevel(ds, true)
}

/// Crisp recessed optical LED indicator.
pub(in crate::ui) fn led_dot(color: u32, size_px: f32, glow: bool) -> Div {
    div()
        .w(px(size_px))
        .h(px(size_px))
        .rounded_full()
        .flex_shrink_0()
        .bg(rgb(color))
        .when(glow, |dot| {
            dot.shadow(vec![
                BoxShadow::new(px(0.0), px(0.0), rgba((color << 8) | 0x60).into())
                    .blur_radius(px(1.5)),
            ])
        })
}

/// Etched recessed slot (search bars, status pockets, segmented tracks).
pub(in crate::ui) fn recessed_well(ds: &DesignSystem) -> Div {
    if ds.sevenpitch() {
        return div()
            .rounded(px(7.))
            .bg(rgb(ds.panel))
            .border_1()
            .border_color(rgb(ds.border));
    }
    div()
        .bg(recessed_fill(ds, ds.panel_dark))
        .rounded(px(ds.radius_md))
        .border_1()
        .border_color(rgba(if ds.is_dark() { 0xffffff0e } else { 0x0f172a18 }))
        .shadow(vec![
            BoxShadow::new(
                px(0.0),
                px(1.0),
                rgba(if ds.is_dark() { 0x0000004c } else { 0x0f172a14 }).into(),
            )
            .inset(),
        ])
}

/// Recessed matte-glass LCD readout pocket.
pub(in crate::ui) fn hardware_lcd(ds: &DesignSystem) -> Div {
    div()
        .rounded(px(ds.radius_md))
        .bg(rgb(ds.panel_dark))
        .border_1()
        .border_color(rgb(ds.module_border()))
}

pub(in crate::ui) fn pill_button(
    ds: &DesignSystem,
    label: impl Into<SharedString>,
    active: bool,
    color: u32,
) -> Div {
    choice_button(ds, label, active, color)
        .px(px(8.))
        .py(px(3.))
}

/// One selection treatment for toggles and groups of mutually exclusive options.
pub(in crate::ui) fn choice_control(ds: &DesignSystem, active: bool, color: u32) -> Div {
    if ds.sevenpitch() {
        // Some callers use semantic text colors. Keep the selection light.
        let fill = if active { 0xb6b9fa } else { ds.panel_dark };
        let hover = if active {
            blend_color(fill, ds.text, 8)
        } else {
            ds.selection_background()
        };
        return div()
            .flex()
            .items_center()
            .justify_center()
            .flex_shrink_0()
            .cursor_pointer()
            .gap(px(4.))
            .px(px(6.))
            .py(px(2.))
            .rounded(px(8.))
            .text_size(px(ds.caption()))
            .line_height(px(ds.caption() + 4.))
            .font_weight(if active {
                FontWeight::SEMIBOLD
            } else {
                FontWeight::MEDIUM
            })
            .text_color(rgb(ds.text))
            .bg(rgb(fill))
            .hover(move |s| s.bg(rgb(hover)));
    }
    let ink = if active {
        blend_color(color, ds.text, if ds.is_dark() { 42 } else { 52 })
    } else {
        ds.text
    };
    flat_control(ds, active, color)
        .gap(px(4.))
        .px(px(5.))
        .py(px(2.))
        .text_size(px(ds.caption()))
        .line_height(px(ds.caption() + 4.))
        .font_weight(if active {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::MEDIUM
        })
        .text_color(rgb(ink))
}

pub(in crate::ui) fn choice_button(
    ds: &DesignSystem,
    label: impl Into<SharedString>,
    active: bool,
    color: u32,
) -> Div {
    choice_control(ds, active, color).child(label.into())
}

/// Selector chip for settings panels and categories.
pub(in crate::ui) fn chip_option(
    ds: &DesignSystem,
    label: impl Into<SharedString>,
    selected: bool,
    accent_color: u32,
) -> Div {
    choice_control(ds, selected, accent_color)
        .px_3()
        .py(px(5.0))
        .gap(px(6.0))
        .rounded(px(ds.radius_md))
        .when(selected, |el| el.child(led_dot(accent_color, 5.5, false)))
        .text_xs()
        .text_color(rgb(if selected { ds.text } else { ds.muted }))
        .child(label.into())
}

/// Compact recessed hardware badge (e.g. `VST3 FX` tag).
pub(in crate::ui) fn badge_tag(
    ds: &DesignSystem,
    label: impl Into<SharedString>,
    color: u32,
) -> Div {
    div()
        .px(px(5.0))
        .py(px(1.5))
        .rounded(px(ds.radius_sm))
        .bg(recessed_fill(ds, ds.panel_dark))
        .border_1()
        .border_color(rgba(if ds.is_dark() { 0xffffff0e } else { 0x0f172a14 }))
        .text_xs()
        .text_color(rgb(color))
        .child(label.into())
}

/// Machined hardware control button with 1px top highlight and etched edge seam.
pub(in crate::ui) fn flat_control(ds: &DesignSystem, active: bool, color: u32) -> Div {
    if ds.studio() {
        let ink = if active { color } else { ds.text };
        let hover = blend_color(ds.panel, ink, if active { 28 } else { 12 });
        return div()
            .flex()
            .items_center()
            .justify_center()
            .flex_shrink_0()
            .rounded(px(ds.radius_sm))
            .bg(rgb(blend_color(ds.panel, ink, if active { 18 } else { 5 })))
            .when(ds.sevenpitch(), |el| {
                el.rounded(px(6.)).bg(rgb(if active {
                    blend_color(ds.panel, color, 16)
                } else {
                    ds.panel_dark
                }))
            })
            .hover(move |s| s.bg(rgb(hover)))
            .cursor_pointer();
    }
    let dark = ds.is_dark();
    if active {
        let bg = blend_color(ds.panel_hover, color, if dark { 20 } else { 14 });
        let hover_bg = machined_fill(
            ds,
            blend_color(ds.panel_hover, color, if dark { 26 } else { 19 }),
        );
        let border = rgba((color << 8) | if dark { 0x6a } else { 0x58 });
        div()
            .flex()
            .items_center()
            .justify_center()
            .flex_shrink_0()
            .rounded(px(ds.radius_sm))
            .bg(machined_fill(ds, bg))
            .border_1()
            .border_color(border)
            .shadow(machined_bevel(ds, true))
            .hover(move |style| style.bg(hover_bg))
            .cursor_pointer()
    } else {
        let bg = if dark {
            ds.panel
        } else {
            blend_color(ds.panel_hover, 0xffffff, 28)
        };
        let hover_bg = machined_fill(
            ds,
            blend_color(ds.panel_hover, color, if dark { 12 } else { 8 }),
        );
        let border = rgba(if dark { 0xffffff12 } else { 0x0f172a1a });
        div()
            .flex()
            .items_center()
            .justify_center()
            .flex_shrink_0()
            .rounded(px(ds.radius_sm))
            .bg(machined_fill(ds, bg))
            .border_1()
            .border_color(border)
            .shadow(machined_bevel(ds, false))
            .hover(move |style| style.bg(hover_bg))
            .cursor_pointer()
    }
}

pub(in crate::ui) fn toggle_badge(
    ds: &DesignSystem,
    label: impl Into<SharedString>,
    active: bool,
    color: u32,
) -> Div {
    flat_control(ds, active, color)
        .min_w(px(19.0))
        .h(px(17.0))
        .px(px(5.0))
        .font_weight(if active {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::MEDIUM
        })
        .text_color(rgb(if active { color } else { ds.muted }))
        .text_size(px(ds.caption()))
        .line_height(px(13.0))
        .child(label.into())
}

/// Mute and Solo must stay legible even on the bright active fill.
pub(in crate::ui) fn mix_badge(ds: &DesignSystem, solo: bool, active: bool) -> Div {
    let color = ds.mix_switch(solo);
    toggle_badge(ds, if solo { "S" } else { "M" }, active, color).when(active && ds.studio(), |b| {
        b.bg(rgb(color))
            .text_color(rgb(0x242329))
            .hover(move |s| s.bg(rgb(blend_color(color, 0xffffff, 15))))
    })
}

/// Common active surface for the primary view and editor tabs.
pub(in crate::ui) fn view_switch(ds: &DesignSystem, active: bool, accent: u32) -> Div {
    let base = flat_control(ds, active, accent);
    if !ds.sevenpitch() {
        return base.rounded(px(ds.radius_md));
    }
    let hover = if active { ds.muted } else { ds.panel_dark };
    base.rounded(px(12.))
        .bg(rgb(if active { ds.text } else { ds.bg }))
        .hover(move |el| el.bg(rgb(hover)))
}

pub(in crate::ui) fn switch_text(ds: &DesignSystem, active: bool) -> u32 {
    if !active {
        ds.muted
    } else if ds.sevenpitch() {
        ds.panel
    } else {
        ds.text
    }
}
