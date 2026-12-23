//! Search stays in place while categories, filters and details open below it.
use super::{BrowserLayout, ICON_SEARCH, category_color, category_label, layout, tag_color};
use crate::ui::{
    DawApp,
    components::button::{flat_control, led_dot},
    icons::render_svg_icon,
    palette::{BrowserTag, Palette, PalettePanel},
};
use gpui::{
    Context, Div, FontWeight, MouseButton,
    component::{Sizable, input::Input, tooltip::Tooltip},
    div,
    prelude::*,
    px, rgb,
};

impl DawApp {
    pub(super) fn render_palette_header(
        &self,
        layout: BrowserLayout,
        has_filters: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let ds = &self.ds;
        let category = self.palette.category();
        let filters = self.palette.active_tags().len();
        let filter_label = if filters > 0 {
            format!("{} · {filters}", self.tr("palette.filters"))
        } else {
            self.tr("palette.filters").to_owned()
        };
        let buttons = [
            (
                "palette-category",
                PalettePanel::Categories,
                format!("{}  ▾", category_label(self, category)),
                self.tr("palette.tab_hint"),
            ),
            (
                "palette-filters",
                PalettePanel::Filters,
                filter_label,
                self.tr("palette.filters"),
            ),
            (
                "palette-details",
                PalettePanel::Details,
                self.tr("palette.details").to_owned(),
                "Ctrl+I",
            ),
        ];
        let hint = self.tr("palette.keys_hint");
        let scanning = self.tr("palette.scanning_vst3");
        let count = self.palette.results().len();
        let current = (self.palette.selected() + 1).min(count);
        div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .child(
                div()
                    .h(px(layout::SEARCH))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .gap(px(9.))
                    .px(px(12.))
                    .bg(rgb(ds.panel_dark))
                    .child(render_svg_icon(ICON_SEARCH, 18., ds.accent))
                    .child(div().flex_1().min_w_0().overflow_hidden().when_some(
                        self.palette.search_input.as_ref(),
                        |el, input| {
                            el.child(
                                Input::new(input)
                                    .large()
                                    .appearance(false)
                                    .w_full()
                                    .aria_label("Search browser"),
                            )
                        },
                    ))
                    .when(self.palette.is_scanning(), |el| {
                        el.child(
                            div()
                                .id("palette-scanning")
                                .child(led_dot(ds.accent, 5., true))
                                .tooltip(move |w, cx| Tooltip::new(scanning).build(w, cx)),
                        )
                    })
                    .child(
                        div()
                            .id("palette-count")
                            .text_size(px(11.))
                            .text_color(rgb(ds.muted))
                            .child(format!("{current} / {count}"))
                            .tooltip(move |w, cx| Tooltip::new(hint).build(w, cx)),
                    )
                    .child(
                        flat_control(ds, false, ds.muted)
                            .id("palette-close")
                            .h(px(22.))
                            .px(px(6.))
                            .text_size(px(10.))
                            .child("Esc")
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _, _, cx| {
                                    this.palette.close();
                                    cx.stop_propagation();
                                    cx.notify();
                                }),
                            ),
                    ),
            )
            .child(
                div()
                    .h(px(layout::ACTIONS))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .gap(px(5.))
                    .px(px(9.))
                    .border_b_1()
                    .border_color(rgb(ds.border))
                    .children(buttons.into_iter().map(|(id, panel, label, tip)| {
                        let active = self.palette.panel == Some(panel)
                            || (panel == PalettePanel::Filters && filters > 0);
                        flat_control(ds, active, ds.accent)
                            .id(id)
                            .h(px(22.))
                            .px(px(7.))
                            .min_w_0()
                            .text_size(px(11.))
                            .text_color(rgb(if active { ds.accent } else { ds.text }))
                            .child(div().min_w_0().truncate().child(label))
                            .tooltip(move |w, cx| Tooltip::new(tip).build(w, cx))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, _, cx| {
                                    this.palette.toggle_panel(panel);
                                    cx.stop_propagation();
                                    cx.notify();
                                }),
                            )
                    }))
                    .when(has_filters, |el| {
                        el.child(
                            flat_control(ds, false, ds.muted)
                                .id("palette-reset")
                                .min_w_0()
                                .h(px(22.))
                                .px(px(6.))
                                .text_size(px(11.))
                                .child(
                                    div()
                                        .min_w_0()
                                        .truncate()
                                        .child(self.tr("palette.clear_filters")),
                                )
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, _, cx| {
                                        this.palette.clear_filters();
                                        cx.stop_propagation();
                                        cx.notify();
                                    }),
                                ),
                        )
                    })
                    .when(layout.width >= 545., |el| {
                        el.child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_right()
                                .text_size(px(10.))
                                .text_color(rgb(ds.muted))
                                .child(self.tr("palette.tab_hint")),
                        )
                    }),
            )
            .when_some(self.palette.panel, |el, panel| {
                el.child(
                    div()
                        .id(("palette-drawer", panel as usize))
                        .h(px(layout.drawer))
                        .flex_shrink_0()
                        .px(px(10.))
                        .py(px(6.))
                        .border_b_1()
                        .border_color(rgb(ds.border))
                        .overflow_y_scroll()
                        .child(match panel {
                            PalettePanel::Categories => self.render_palette_categories(cx),
                            PalettePanel::Filters => self.render_palette_tag_strip(cx),
                            PalettePanel::Details => self.render_palette_details(cx),
                        }),
                )
            })
    }

    fn render_palette_categories(&self, cx: &mut Context<Self>) -> Div {
        let ds = &self.ds;
        div()
            .flex()
            .flex_col()
            .gap(px(3.))
            .children(Palette::CATEGORIES.chunks(3).map(|chunk| {
                div()
                    .flex()
                    .gap(px(5.))
                    .children(chunk.iter().copied().map(|cat| {
                        let active = cat == self.palette.category();
                        let color = category_color(ds, cat);
                        flat_control(ds, active, color)
                            .id(("palette-cat", cat as usize))
                            .flex_1()
                            .min_w_0()
                            .h(px(24.))
                            .px(px(7.))
                            .gap(px(5.))
                            .text_size(px(11.))
                            .text_color(rgb(if active { color } else { ds.text }))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .child(category_label(self, cat)),
                            )
                            .child(
                                div()
                                    .text_size(px(10.))
                                    .text_color(rgb(ds.muted))
                                    .child(self.palette.category_count(cat).to_string()),
                            )
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, _, cx| {
                                    this.palette.set_category(cat);
                                    cx.stop_propagation();
                                    cx.notify();
                                }),
                            )
                    }))
            }))
    }

    fn render_palette_tag_strip(&self, cx: &mut Context<Self>) -> Div {
        let ds = &self.ds;
        let active_tags = self.palette.active_tags();
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(4.0))
            .children(BrowserTag::ALL.into_iter().filter_map(|tag| {
                let active = active_tags.contains(&tag);
                let tag_matches = self.palette.tag_count(tag);
                if !active && tag_matches == 0 {
                    return None;
                }
                let color = tag_color(ds, tag);
                Some(
                    flat_control(ds, active, color)
                        .id(("palette-tag", tag as usize))
                        .h(px(22.0))
                        .px(px(8.0))
                        .rounded(px(999.0))
                        .gap(px(4.0))
                        .text_size(px(10.0))
                        .font_weight(if active {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::MEDIUM
                        })
                        .text_color(rgb(if active { color } else { ds.muted }))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                this.palette.toggle_tag(tag);
                                cx.stop_propagation();
                                cx.notify();
                            }),
                        )
                        .child(led_dot(color, 4.5, active))
                        .child(self.tr(tag.i18n_key()))
                        .child(
                            div()
                                .font_family("monospace")
                                .text_size(px(9.0))
                                .text_color(rgb(if active { color } else { ds.muted }))
                                .child(tag_matches.to_string()),
                        ),
                )
            }))
    }
}
