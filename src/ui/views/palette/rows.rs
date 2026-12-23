//! Single-line launcher results, virtualized even for large plugin catalogs.
use super::{entry_visuals, palette_card, palette_icon};
use crate::ui::{
    DawApp,
    components::button::flat_control,
    palette::{PaletteCategory, PaletteEntry, entry_vendor_and_format},
};
use elevate::catalog::CatalogAction;
use gpui::{
    Context, Div, FontWeight, IntoElement, MouseButton, MouseDownEvent, Stateful, div, prelude::*,
    px, rgb, rgba,
};

impl DawApp {
    pub(super) fn render_palette_results_list(
        &self,
        layout: super::BrowserLayout,
        active_category: PaletteCategory,
        has_filters: bool,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let results = self.palette.results();
        if results.is_empty() {
            return self
                .render_palette_empty_state(active_category, has_filters, cx)
                .into_any_element();
        }
        let format = layout.show_format();
        let list = crate::ui::components::tree::list(
            "palette-results-scroll",
            results.len(),
            &self.palette.scroll,
            cx.processor(move |this, range: std::ops::Range<usize>, _, cx| {
                range
                    .filter_map(|i| {
                        let entry = this.palette.results().get(i)?;
                        Some(this.render_palette_row(i, entry, format, cx))
                    })
                    .collect()
            }),
        )
        .min_h_0();
        list.into_any_element()
    }

    fn render_palette_empty_state(
        &self,
        active_category: PaletteCategory,
        has_filters: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let ds = &self.ds;
        let all_count = self.palette.all_match_count();
        div()
            .flex_1()
            .h_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(8.0))
            .px(px(16.0))
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(ds.text))
                    .child(self.tr("palette.no_matches")),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(ds.muted))
                    .child(self.tr("palette.no_matches_hint")),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .when(has_filters, |row| {
                        row.child(
                            flat_control(ds, true, ds.warning)
                                .id("palette-empty-reset")
                                .h(px(24.0))
                                .px(px(10.0))
                                .rounded(px(999.0))
                                .text_size(px(10.5))
                                .text_color(rgb(ds.warning))
                                .child(self.tr("palette.clear_filters"))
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
                    .when(
                        active_category != PaletteCategory::All && all_count > 0,
                        |row| {
                            row.child(
                                flat_control(ds, true, ds.accent)
                                    .id("palette-empty-show-all")
                                    .h(px(24.0))
                                    .px(px(10.0))
                                    .rounded(px(999.0))
                                    .text_size(px(10.5))
                                    .text_color(rgb(ds.accent))
                                    .child(format!(
                                        "{} ({all_count})",
                                        self.tr("palette.search_in_all")
                                    ))
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|this, _, _, cx| {
                                            this.palette.set_category(PaletteCategory::All);
                                            cx.stop_propagation();
                                            cx.notify();
                                        }),
                                    ),
                            )
                        },
                    ),
            )
    }

    fn render_palette_row(
        &self,
        index: usize,
        entry: &PaletteEntry,
        format: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let ds = &self.ds;
        let choice = entry.clone();
        let active = index == self.palette.selected();
        let is_fx_action = entry.is_fx_action();
        let (icon_bytes, kind_color, _) = entry_visuals(ds, entry, is_fx_action);
        let (vendor, _) = entry_vendor_and_format(entry);
        let tip = format!("{} · {}", entry.name, vendor);
        let unavailable = matches!(entry.action, CatalogAction::Unavailable(_));

        palette_card(ds, kind_color, active)
            .id(("palette-row", index))
            .w_full()
            .overflow_hidden()
            .h(px(super::layout::ROW))
            .py(px(3.0))
            .px(px(6.0))
            .gap(px(5.0))
            .tooltip(move |window, cx| {
                gpui::component::tooltip::Tooltip::new(tip.clone()).build(window, cx)
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    if event.click_count >= 2 && !unavailable {
                        this.activate_palette_entry(choice.clone(), window, cx);
                    } else {
                        this.palette.select(index);
                    }
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .child(div().w(px(2.5)).h(px(16.0)).rounded_full().bg(if active {
                rgb(kind_color)
            } else {
                rgba(0x00000000)
            }))
            .child(palette_icon(ds, icon_bytes, kind_color, active).size(px(20.)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(13.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(if unavailable { ds.muted } else { ds.text }))
                    .child(entry.name.clone()),
            )
            .child(self.render_palette_row_actions(index, entry, format, cx))
    }

    fn render_palette_row_actions(
        &self,
        index: usize,
        entry: &PaletteEntry,
        format: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let ds = &self.ds;
        let (_, kind_color, short_tag) = entry_visuals(ds, entry, entry.is_fx_action());
        let unavailable = matches!(entry.action, CatalogAction::Unavailable(_));
        let is_fav = self.palette.is_favorite(&entry.id);
        let fav_id = entry.id.clone();
        let active = index == self.palette.selected();
        div()
            .flex_shrink_0()
            .flex()
            .items_center()
            .gap(px(4.0))
            .when(format || unavailable, |row| {
                row.child(
                    div()
                        .w(px(64.))
                        .truncate()
                        .text_size(px(10.0))
                        .text_color(rgb(if unavailable {
                            ds.warning
                        } else if active {
                            kind_color
                        } else {
                            ds.muted
                        }))
                        .child(if unavailable {
                            self.tr("palette.soon")
                        } else {
                            short_tag
                        }),
                )
            })
            .child(
                div()
                    .id(("palette-row-star", index))
                    .w(px(22.))
                    .flex()
                    .justify_center()
                    .py(px(2.0))
                    .rounded(px(ds.radius_sm))
                    .text_size(px(11.0))
                    .text_color(rgb(if is_fav { ds.warning } else { ds.muted }))
                    .cursor_pointer()
                    .child(if is_fav { "★" } else { "☆" })
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.palette.toggle_favorite(&fav_id);
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            )
    }
}
