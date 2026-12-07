//! Right-hand Ableton Live 12-style Device / Plugin Info Inspector for the Add browser.
use super::entry_visuals;
use crate::ui::{
    DawApp,
    components::button::{flat_control, led_dot, recessed_well},
    design::blend_color,
    icons::render_svg_icon,
    palette::{BrowserTag, PaletteEntry, entry_vendor_and_format},
};
use elevate::catalog::{CatalogAction, EntryKind};
use gpui::{Context, Div, FontWeight, MouseButton, Stateful, div, prelude::*, px, rgb, rgba};

impl DawApp {
    pub(super) fn render_palette_inspector(
        &self,
        selected_entry: Option<&PaletteEntry>,
        target_label: &str,
        track_color: u32,
        cx: &mut Context<Self>,
    ) -> Div {
        let ds = &self.ds;
        let base = div()
            .w(px(262.0))
            .h_full()
            .flex_shrink_0()
            .bg(rgb(ds.bg))
            .border_l_1()
            .border_color(rgba(if ds.is_dark() { 0xffffff0d } else { 0x0f172a12 }))
            .p(px(14.0))
            .flex()
            .flex_col()
            .justify_between()
            .gap(px(10.0));

        let Some(entry) = selected_entry else {
            return self.render_empty_inspector(base);
        };
        base.child(self.render_inspector_body(entry, cx))
            .child(self.render_inspector_footer(entry, target_label, track_color))
    }

    fn render_empty_inspector(&self, base: Div) -> Div {
        let ds = &self.ds;
        base.child(
            div()
                .flex_1()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(6.0))
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(ds.text))
                        .child(self.tr("palette.no_matches")),
                )
                .child(
                    div()
                        .text_size(px(10.5))
                        .text_color(rgb(ds.muted))
                        .child(self.tr("palette.keys_hint")),
                ),
        )
    }

    fn render_inspector_body(&self, entry: &PaletteEntry, cx: &mut Context<Self>) -> Stateful<Div> {
        let ds = &self.ds;
        let is_fx_action = entry.is_fx_action();
        let (icon_bytes, kind_color, _) = entry_visuals(ds, entry, is_fx_action);
        let (vendor, format_label) = entry_vendor_and_format(entry);
        let entry_tags = entry.tags();
        let unavailable_reason = match &entry.action {
            CatalogAction::Unavailable(reason) => Some(reason.clone()),
            CatalogAction::Invoke(_) => None,
        };

        div()
            .id("palette-inspector-body")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(self.render_inspector_header(entry, icon_bytes, kind_color, format_label, cx))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(3.0))
                    .child(
                        div()
                            .text_size(px(14.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(ds.text))
                            .child(entry.name.clone()),
                    )
                    .child(
                        div()
                            .text_size(px(10.5))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(kind_color))
                            .child(vendor),
                    ),
            )
            .child(
                recessed_well(ds)
                    .p(px(10.0))
                    .rounded(px(ds.radius_md))
                    .text_size(px(11.0))
                    .text_color(rgb(ds.text))
                    .child(entry.summary.clone()),
            )
            .when(!entry_tags.is_empty(), |col| {
                col.child(self.render_inspector_tags(entry_tags, kind_color, cx))
            })
            .when_some(unavailable_reason, |col, reason| {
                col.child(
                    div()
                        .px(px(9.0))
                        .py(px(7.0))
                        .rounded(px(ds.radius_sm))
                        .bg(rgb(blend_color(ds.panel_dark, ds.warning, 14)))
                        .text_size(px(10.0))
                        .text_color(rgb(ds.warning))
                        .child(reason),
                )
            })
    }

    fn render_inspector_tags(
        &self,
        entry_tags: Vec<BrowserTag>,
        kind_color: u32,
        cx: &mut Context<Self>,
    ) -> Div {
        let ds = &self.ds;
        div()
            .flex()
            .flex_wrap()
            .gap(px(4.0))
            .children(entry_tags.into_iter().map(|tag| {
                let active = self.palette.active_tags().contains(&tag);
                flat_control(ds, active, kind_color)
                    .id(("palette-insp-tag", tag as usize))
                    .h(px(20.0))
                    .px(px(7.0))
                    .rounded(px(999.0))
                    .text_size(px(9.5))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(if active { kind_color } else { ds.muted }))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.palette.toggle_tag(tag);
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    )
                    .child(self.tr(tag.i18n_key()))
            }))
    }

    fn render_inspector_header(
        &self,
        entry: &PaletteEntry,
        icon_bytes: &'static [u8],
        kind_color: u32,
        format_label: &'static str,
        cx: &mut Context<Self>,
    ) -> Div {
        let ds = &self.ds;
        let is_fav = self.palette.is_favorite(&entry.id);
        let fav_id = entry.id.clone();
        let icon_bg = blend_color(
            ds.panel_dark,
            kind_color,
            if ds.is_dark() { 24 } else { 14 },
        );
        let star_label = if is_fav {
            self.tr("palette.starred")
        } else {
            self.tr("palette.star")
        };

        div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(8.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        div()
                            .size(px(34.0))
                            .rounded(px(ds.radius_md))
                            .bg(rgb(icon_bg))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(render_svg_icon(icon_bytes, 16.5, kind_color)),
                    )
                    .child(
                        div()
                            .px(px(7.0))
                            .py(px(2.5))
                            .rounded(px(ds.radius_sm))
                            .bg(rgb(ds.panel_dark))
                            .font_family("monospace")
                            .text_size(px(9.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(kind_color))
                            .child(format_label),
                    ),
            )
            .child(
                flat_control(ds, is_fav, ds.warning)
                    .id("palette-inspector-star")
                    .h(px(24.0))
                    .px(px(8.0))
                    .rounded(px(999.0))
                    .gap(px(4.0))
                    .text_size(px(10.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(if is_fav { ds.warning } else { ds.muted }))
                    .child(if is_fav { "★" } else { "☆" })
                    .child(star_label)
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

    fn render_inspector_footer(
        &self,
        entry: &PaletteEntry,
        target_label: &str,
        track_color: u32,
    ) -> Div {
        let ds = &self.ds;
        let is_fx_action = entry.is_fx_action();
        let behavior_hint = if matches!(entry.action, CatalogAction::Unavailable(_)) {
            self.tr("palette.unavailable").to_string()
        } else if entry.kind == EntryKind::Instrument {
            format!(
                "{} → {target_label}",
                self.tr("palette.action_load_instrument")
            )
        } else if entry.kind == EntryKind::Component || is_fx_action {
            format!("{} → {target_label}", self.tr("palette.action_insert_fx"))
        } else if entry.has_parameters {
            self.tr("palette.action_configure").to_string()
        } else {
            self.tr("palette.action_run").to_string()
        };

        div()
            .pt(px(8.0))
            .border_t_1()
            .border_color(rgba(if ds.is_dark() { 0xffffff0d } else { 0x0f172a12 }))
            .flex()
            .flex_col()
            .gap(px(6.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(led_dot(track_color, 5.5, false))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(10.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(ds.text))
                            .truncate()
                            .child(behavior_hint),
                    ),
            )
            .child(
                div()
                    .text_size(px(9.5))
                    .text_color(rgb(ds.muted))
                    .child(self.tr("palette.keys_hint")),
            )
    }
}
