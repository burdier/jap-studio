//! Architectural module frame and unified machined window controls (Detach, Maximize, Close).
use crate::ui::{
    DesignSystem,
    components::button::{etched_grain, led_dot, machined_bevel, machined_fill, panel_shadow},
    design::blend_color,
};
use gpui::{
    AnyElement, Div, ElementId, FontWeight, SharedString, component::tooltip::Tooltip, div,
    prelude::*, px, rgb, rgba,
};

/// Uniform machined outer container for all docked DAW modules.
pub(in crate::ui) fn module_container(ds: &DesignSystem, focused: bool) -> Div {
    let border = if focused {
        blend_color(ds.module_border(), ds.accent, 58)
    } else {
        ds.module_border()
    };
    div()
        .overflow_hidden()
        .bg(machined_fill(ds, ds.panel))
        .rounded(px(ds.radius_lg))
        .border_1()
        .border_color(rgb(border))
        .shadow(panel_shadow(ds))
}

/// Brushed/etched module header bar with title, focus LED, and window controls.
pub(in crate::ui) fn module_titlebar(
    ds: &DesignSystem,
    title: impl Into<SharedString>,
    subtitle: Option<SharedString>,
    focused: bool,
    accent: u32,
) -> Div {
    let bar_bg = if ds.is_dark() {
        blend_color(ds.panel_dark, ds.panel, if focused { 48 } else { 25 })
    } else {
        blend_color(ds.panel_dark, ds.panel, if focused { 55 } else { 35 })
    };
    div()
        .relative()
        .h(px(28.0))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(8.0))
        .px(px(9.0))
        .bg(machined_fill(ds, bar_bg))
        .shadow(machined_bevel(ds, false))
        .border_b_1()
        .border_color(rgb(if focused {
            blend_color(ds.module_border(), accent, 42)
        } else {
            ds.module_border()
        }))
        .child(etched_grain(ds))
        .child(
            div()
                .flex()
                .items_center()
                .min_w_0()
                .gap(px(6.0))
                .child(led_dot(
                    if focused { accent } else { ds.muted },
                    5.5,
                    focused,
                ))
                .child(
                    div()
                        .text_size(px(10.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(rgb(if focused { ds.text } else { ds.muted }))
                        .child(title.into()),
                )
                .when_some(subtitle, |row, sub| {
                    row.child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_size(px(10.0))
                            .text_color(rgb(ds.muted))
                            .child(sub),
                    )
                }),
        )
}

/// Machined title bar caption button (Detach, Maximize, Close).
pub(in crate::ui) fn window_caption_button(
    ds: &DesignSystem,
    id: impl Into<ElementId>,
    glyph: &'static str,
    tip: &'static str,
    active: bool,
    accent: u32,
) -> gpui::Stateful<Div> {
    let dark = ds.is_dark();
    let idle_bg = blend_color(ds.panel, ds.panel_dark, if dark { 20 } else { 10 });
    let hover_bg = machined_fill(
        ds,
        blend_color(ds.panel_hover, accent, if dark { 22 } else { 15 }),
    );
    let active_bg = blend_color(ds.panel_hover, accent, if dark { 18 } else { 12 });
    div()
        .id(id)
        .h(px(20.0))
        .min_w(px(22.0))
        .px(px(5.0))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(ds.radius_sm))
        .border_1()
        .border_color(if active {
            rgba((accent << 8) | 0x76)
        } else {
            rgba(if dark { 0xffffff14 } else { 0x0f172a1c })
        })
        .bg(machined_fill(ds, if active { active_bg } else { idle_bg }))
        .shadow(machined_bevel(ds, active))
        .cursor_pointer()
        .text_size(px(10.5))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgb(if active { accent } else { ds.muted }))
        .hover(move |s| s.bg(hover_bg).text_color(rgb(accent)))
        .tooltip(move |window, cx| Tooltip::new(tip).build(window, cx))
        .child(glyph)
}

/// Groups window controls in the top-right corner without leaving empty gaps.
pub(in crate::ui) fn window_controls_group(
    detach: Option<AnyElement>,
    maximize: Option<AnyElement>,
    close: Option<AnyElement>,
) -> Div {
    div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .gap(px(4.0))
        .children(detach)
        .children(maximize)
        .children(close)
}
