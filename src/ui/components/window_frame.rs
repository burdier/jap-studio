//! Marco arquitectónico de módulo y controles de ventana unificados (Separar, Maximizar, Cerrar).
use crate::ui::{
    DesignSystem,
    components::button::{led_dot, panel_shadow},
    design::blend_color,
};
use gpui::{
    AnyElement, Div, ElementId, FontWeight, SharedString, component::tooltip::Tooltip, div,
    prelude::*, px, rgb, rgba,
};

/// Contenedor exterior uniforme para todos los módulos acoplados del DAW.
pub(in crate::ui) fn module_container(ds: &DesignSystem, focused: bool) -> Div {
    let border = if focused {
        blend_color(ds.module_border(), ds.accent, 65)
    } else {
        ds.module_border()
    };
    div()
        .overflow_hidden()
        .bg(rgb(ds.panel))
        .rounded(px(ds.radius_lg))
        .border_1()
        .border_color(rgb(border))
        .shadow(panel_shadow(ds))
}

/// Cabecera de módulo tipo ventana con título, LED de foco y hueco izquierdo/derecho.
pub(in crate::ui) fn module_titlebar(
    ds: &DesignSystem,
    title: impl Into<SharedString>,
    subtitle: Option<SharedString>,
    focused: bool,
    accent: u32,
) -> Div {
    let bar_bg = if ds.is_dark() {
        blend_color(ds.panel_dark, ds.panel, if focused { 35 } else { 15 })
    } else {
        blend_color(ds.panel_dark, ds.panel, if focused { 55 } else { 35 })
    };
    div()
        .h(px(28.0))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(8.0))
        .px(px(9.0))
        .bg(rgb(bar_bg))
        .border_b_1()
        .border_color(rgb(if focused {
            blend_color(ds.module_border(), accent, 45)
        } else {
            ds.module_border()
        }))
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

/// Botón estándar de barra de título (Separar, Maximizar, Cerrar).
pub(in crate::ui) fn window_caption_button(
    ds: &DesignSystem,
    id: impl Into<ElementId>,
    glyph: &'static str,
    tip: &'static str,
    active: bool,
    accent: u32,
) -> gpui::Stateful<Div> {
    let dark = ds.is_dark();
    let idle_bg = rgba(if dark { 0xffffff09 } else { 0x0f172a0b });
    let hover_bg = rgba((accent << 8) | if dark { 0x36 } else { 0x26 });
    let active_bg = rgba((accent << 8) | if dark { 0x2c } else { 0x20 });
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
            rgba((accent << 8) | 0x80)
        } else {
            rgba(if dark { 0xffffff14 } else { 0x0f172a1a })
        })
        .bg(if active { active_bg } else { idle_bg })
        .cursor_pointer()
        .text_size(px(10.5))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgb(if active { accent } else { ds.muted }))
        .hover(move |s| s.bg(hover_bg).text_color(rgb(accent)))
        .tooltip(move |window, cx| Tooltip::new(tip).build(window, cx))
        .child(glyph)
}

/// Agrupa controles de ventana en la esquina superior derecha sin dejar espacios vacíos.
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
