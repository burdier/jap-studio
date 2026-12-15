//! Ableton Live 12-style header, search box, and interactive filter tag strip.
use super::{ICON_SEARCH, tag_color};
use crate::ui::{
    DawApp, DesignSystem,
    components::button::{flat_control, led_dot, recessed_well},
    design::blend_color,
    icons::render_svg_icon,
    palette::BrowserTag,
};
use gpui::{
    Context, Div, FontWeight, MouseButton, component::input::Input, div, prelude::*, px, rgb, rgba,
};

impl DawApp {
    pub(super) fn render_palette_header(
        &self,
        target_label: &str,
        track_color: u32,
        count: usize,
        has_filters: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        div()
            .px(px(16.0))
            .pt(px(12.0))
            .pb(px(10.0))
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(self.render_palette_title_bar(target_label, track_color, has_filters, cx))
            .child(self.render_palette_search_bar(count, cx))
            .child(self.render_palette_tag_strip(cx))
    }

    fn render_palette_title_bar(
        &self,
        target_label: &str,
        track_color: u32,
        has_filters: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let ds = &self.ds;
        div()
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        div()
                            .text_size(px(10.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(ds.muted))
                            .child(self.tr("palette.title")),
                    )
                    .child(div().text_color(rgb(ds.muted)).child("·"))
                    .child(render_target_pill(
                        ds,
                        self.tr("palette.target_label"),
                        target_label,
                        track_color,
                    ))
                    .when(self.palette.is_scanning(), |row| {
                        row.child(
                            div()
                                .px(px(8.0))
                                .py(px(2.0))
                                .rounded(px(999.0))
                                .bg(rgb(blend_color(ds.panel_dark, ds.cyan, 16)))
                                .text_size(px(9.5))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(rgb(ds.cyan))
                                .child(self.tr("palette.scanning_vst3")),
                        )
                    }),
            )
            .child(self.render_palette_header_actions(has_filters, cx))
    }

    fn render_palette_header_actions(&self, has_filters: bool, cx: &mut Context<Self>) -> Div {
        let ds = &self.ds;
        div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .when(has_filters, |bar| {
                bar.child(
                    flat_control(ds, true, ds.warning)
                        .id("palette-header-reset")
                        .h(px(22.0))
                        .px(px(8.0))
                        .rounded(px(999.0))
                        .text_size(px(10.0))
                        .font_weight(FontWeight::MEDIUM)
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
            .when(cfg!(target_os = "linux"), |bar| {
                bar.child(
                    flat_control(ds, true, ds.cyan)
                        .id("palette-wine-install-btn")
                        .h(px(22.0))
                        .px(px(9.0))
                        .rounded(px(999.0))
                        .text_size(px(10.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(ds.cyan))
                        .child(self.tr("wine.open_btn"))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, window, cx| {
                                this.palette.close();
                                this.open_wine_installer(None, window, cx);
                                cx.stop_propagation();
                            }),
                        ),
                )
            })
            .child(
                flat_control(ds, false, ds.muted)
                    .id("palette-close-btn")
                    .w(px(24.0))
                    .h(px(24.0))
                    .rounded_full()
                    .text_size(px(12.0))
                    .text_color(rgb(ds.muted))
                    .child("×")
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.palette.close();
                            this.status_message = "Browser closed".into();
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            )
    }

    fn render_palette_search_bar(&self, count: usize, cx: &mut Context<Self>) -> Div {
        let ds = &self.ds;
        let query = self.palette.query();
        let divider_bg = if ds.is_dark() { 0xffffff08 } else { 0x0f172a08 };
        recessed_well(ds)
            .h(px(38.0))
            .px(px(12.0))
            .rounded(px(10.0))
            .border_1()
            .border_color(rgb(if query.is_empty() {
                ds.border
            } else {
                ds.accent
            }))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(10.0))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(px(9.0))
                    .child(render_svg_icon(ICON_SEARCH, 15.0, ds.accent))
                    .child(if let Some(input) = &self.palette.search_input {
                        div().flex_1().min_w_0().child(
                            Input::new(input)
                                .appearance(false)
                                .w_full()
                                .aria_label("Search browser"),
                        )
                    } else {
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(13.0))
                            .text_color(rgb(if query.is_empty() { ds.muted } else { ds.text }))
                            .truncate()
                            .child(if query.is_empty() {
                                self.tr("palette.search_placeholder").to_string()
                            } else {
                                format!("{query}▌")
                            })
                    }),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .when(!query.is_empty(), |box_el| {
                        box_el.child(
                            div()
                                .id("palette-search-clear")
                                .px(px(5.0))
                                .py(px(1.5))
                                .rounded(px(ds.radius_sm))
                                .bg(rgba(divider_bg))
                                .text_size(px(10.5))
                                .text_color(rgb(ds.muted))
                                .cursor_pointer()
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, window, cx| {
                                        this.palette.handle_key_input("u", false, true, false);
                                        if let Some(input) = this.palette.search_input.clone() {
                                            input.update(cx, |s, cx| {
                                                s.set_value("", window, cx);
                                                s.focus(window, cx);
                                            });
                                        }
                                        cx.stop_propagation();
                                        cx.notify();
                                    }),
                                )
                                .child("✕"),
                        )
                    })
                    .child(
                        div()
                            .font_family("monospace")
                            .text_size(px(10.5))
                            .text_color(rgb(ds.muted))
                            .child(count.to_string()),
                    ),
            )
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

fn render_target_pill(
    ds: &DesignSystem,
    prefix: &str,
    target_label: &str,
    track_color: u32,
) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(5.0))
        .px(px(8.0))
        .py(px(2.5))
        .rounded(px(999.0))
        .bg(rgb(ds.panel_dark))
        .child(
            div()
                .text_size(px(9.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(ds.muted))
                .child(prefix.to_string()),
        )
        .child(led_dot(track_color, 5.5, false))
        .child(
            div()
                .max_w(px(260.0))
                .truncate()
                .text_size(px(11.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(rgb(ds.text))
                .child(target_label.to_string()),
        )
}
