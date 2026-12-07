//! Ableton Live 12-style 3-pane device, plugin, tag, and action browser.
mod header;
mod inspector;
mod rows;

use crate::ui::{
    DawApp, DesignSystem,
    components::{
        button::{extruded_shadow, flat_control, led_dot},
        modal::{ModalClose, modal_backdrop},
    },
    design::blend_color,
    icons::render_svg_icon,
    palette::{BrowserTag, Palette, PaletteCategory, PaletteEntry},
};
use elevate::catalog::{CatalogAction, EntryKind};
use gpui::{
    BoxShadow, Context, Div, FontWeight, IntoElement, MouseButton, Stateful, div, prelude::*, px,
    rgb, rgba,
};
use std::rc::Rc;

const ICON_INSTRUMENT: &[u8] = include_bytes!("../../../../assets/icons/toolbar/piano.svg");
const ICON_EFFECT: &[u8] = include_bytes!("../../../../assets/icons/toolbar/sliders.svg");
const ICON_PRIMITIVE: &[u8] = include_bytes!("../../../../assets/icons/toolbar/wave.svg");
const ICON_ACTION: &[u8] = include_bytes!("../../../../assets/icons/toolbar/bolt.svg");
const ICON_LUA: &[u8] = include_bytes!("../../../../assets/icons/toolbar/code.svg");
pub(super) const ICON_SEARCH: &[u8] =
    include_bytes!("../../../../assets/icons/toolbar/word-search.svg");

/// Clean row without hard borders, shared with the top bar dropdown menus.
pub(in crate::ui::views) fn palette_card(ds: &DesignSystem, color: u32, active: bool) -> Div {
    let bg = if active {
        blend_color(ds.panel_hover, color, if ds.is_dark() { 14 } else { 10 })
    } else {
        ds.panel
    };
    let hover = blend_color(ds.panel_hover, color, if ds.is_dark() { 10 } else { 7 });
    div()
        .flex()
        .items_center()
        .gap(px(10.0))
        .px(px(10.0))
        .py(px(6.0))
        .rounded(px(ds.radius_md))
        .bg(if active { rgb(bg) } else { rgba(0x00000000) })
        .when(active, |row| row.shadow(extruded_shadow(ds)))
        .hover(move |style| style.bg(rgb(hover)))
        .cursor_pointer()
}

/// Sculpted icon badge (without a 1 px border box).
pub(in crate::ui::views) fn palette_icon(
    ds: &DesignSystem,
    icon: &'static [u8],
    color: u32,
    active: bool,
) -> Div {
    let surface = if active {
        blend_color(ds.panel_dark, color, if ds.is_dark() { 24 } else { 14 })
    } else {
        ds.panel_dark
    };
    div()
        .size(px(24.0))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(ds.radius_sm))
        .bg(rgb(surface))
        .child(render_svg_icon(
            icon,
            13.0,
            if active { color } else { ds.muted },
        ))
}

impl DawApp {
    pub(in crate::ui) fn render_palette(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let ds = &self.ds;
        let selected = self.palette.selected();
        let active_category = self.palette.category();
        let results = self.palette.results();
        let target_label = self.palette_target_label();
        let target_track = self.palette.target_track().unwrap_or(self.cursor_row);
        let track_color = ds.track_color(target_track);
        let selected_entry = results.get(selected).cloned();
        let has_filters =
            !self.palette.query().is_empty() || !self.palette.active_tags().is_empty();

        let on_close: ModalClose = Rc::new(cx.listener(|this, _, _, cx| {
            this.palette.close();
            this.status_message = "Browser closed".into();
            cx.stop_propagation();
            cx.notify();
        }));

        let list =
            self.render_palette_results_list(results, selected, active_category, has_filters, cx);
        let inspector_pane =
            self.render_palette_inspector(selected_entry.as_ref(), &target_label, track_color, cx);

        modal_backdrop(
            if ds.is_dark() { 0x05040ab0 } else { 0x0f172a55 },
            on_close,
            div()
                .w(px(860.0))
                .max_w(gpui::relative(0.95))
                .max_h(gpui::relative(0.90))
                .flex()
                .flex_col()
                .overflow_hidden()
                .rounded(px(14.0))
                .bg(rgb(ds.panel))
                .shadow(browser_shadow(ds))
                .child(self.render_palette_header(
                    &target_label,
                    track_color,
                    results.len(),
                    has_filters,
                    cx,
                ))
                .child(
                    div()
                        .h(px(368.0))
                        .flex_shrink_0()
                        .overflow_hidden()
                        .flex()
                        .border_t_1()
                        .border_b_1()
                        .border_color(rgba(if ds.is_dark() { 0xffffff0d } else { 0x0f172a12 }))
                        .child(self.render_palette_sidebar(active_category, cx))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .h_full()
                                .min_h_0()
                                .overflow_hidden()
                                .flex()
                                .flex_col()
                                .child(list),
                        )
                        .child(inspector_pane),
                )
                .child(self.render_palette_footer(selected_entry, cx)),
        )
    }

    fn palette_target_label(&self) -> String {
        let target_track = self.palette.target_track().unwrap_or(self.cursor_row);
        let mut label = if self.fx.master_focus && self.palette.fx_target.is_some() {
            self.tr("workspace.master_bus").to_string()
        } else {
            self.tracks
                .get(target_track)
                .map(|t| t.name.to_string())
                .unwrap_or_else(|| self.tr("palette.project").into())
        };
        if let Some(target) = self.palette.fx_target
            && let Some(node) = self.fx_node(target)
        {
            label.push_str(" › ");
            label.push_str(&node.name);
        }
        label
    }

    fn render_palette_sidebar(
        &self,
        active_category: PaletteCategory,
        cx: &mut Context<Self>,
    ) -> Div {
        let ds = &self.ds;
        div()
            .w(px(164.0))
            .h_full()
            .flex_shrink_0()
            .p(px(10.0))
            .bg(rgb(ds.bg))
            .flex()
            .flex_col()
            .justify_between()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(3.0))
                    .child(sidebar_section_label(
                        ds,
                        self.tr("palette.section_library"),
                        false,
                    ))
                    .children(
                        Palette::LIBRARY_CATEGORIES
                            .into_iter()
                            .map(|cat| self.render_palette_category_item(cat, active_category, cx)),
                    )
                    .child(sidebar_section_label(
                        ds,
                        self.tr("palette.section_more"),
                        true,
                    ))
                    .children(
                        Palette::MORE_CATEGORIES
                            .into_iter()
                            .map(|cat| self.render_palette_category_item(cat, active_category, cx)),
                    ),
            )
            .child(
                div()
                    .px(px(8.0))
                    .pt(px(6.0))
                    .text_size(px(9.5))
                    .text_color(rgb(ds.muted))
                    .child(self.tr("palette.tab_hint")),
            )
    }

    fn render_palette_footer(
        &self,
        selected_entry: Option<PaletteEntry>,
        cx: &mut Context<Self>,
    ) -> Div {
        let ds = &self.ds;
        let footer_action = selected_entry.clone().map(|entry| {
            let unavailable = matches!(entry.action, CatalogAction::Unavailable(_));
            let is_fx_action = entry.is_fx_action();
            let (_, kind_color, _) = entry_visuals(ds, &entry, is_fx_action);
            let label = if unavailable {
                self.tr("palette.unavailable")
            } else if entry.kind == EntryKind::Instrument {
                self.tr("palette.action_load_instrument")
            } else if entry.kind == EntryKind::Component || is_fx_action {
                self.tr("palette.action_insert_fx")
            } else if entry.has_parameters {
                self.tr("palette.action_configure")
            } else {
                self.tr("palette.action_run")
            };
            (entry, unavailable, kind_color, label)
        });

        div()
            .h(px(44.0))
            .px(px(16.0))
            .bg(rgb(ds.bg))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(12.0))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .font_family("monospace")
                    .text_size(px(10.0))
                    .text_color(rgb(ds.muted))
                    .truncate()
                    .child(
                        selected_entry
                            .as_ref()
                            .map(|e| format!("{} · {}", e.id, self.tr("palette.preview_hint")))
                            .unwrap_or_else(|| self.tr("palette.nav_hint").into()),
                    ),
            )
            .when_some(footer_action, |bar, (entry, unavailable, color, label)| {
                bar.child(
                    flat_control(ds, !unavailable, color)
                        .id("palette-primary-cta")
                        .h(px(28.0))
                        .px(px(12.0))
                        .rounded(px(ds.radius_md))
                        .text_size(px(11.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(if unavailable { ds.muted } else { color }))
                        .child(label)
                        .when(!unavailable, |btn| {
                            btn.on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, window, cx| {
                                    this.activate_palette_entry(entry.clone(), window, cx);
                                    cx.stop_propagation();
                                    cx.notify();
                                }),
                            )
                        }),
                )
            })
    }

    fn render_palette_category_item(
        &self,
        cat: PaletteCategory,
        active_category: PaletteCategory,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let ds = &self.ds;
        let is_active = cat == active_category;
        let cat_color = category_color(ds, cat);
        let (label, icon, star_prefix) = category_visuals(self, cat);
        let count = self.palette.category_count(cat);
        let hover = ds.panel_hover;

        div()
            .id(("palette-cat", cat as usize))
            .h(px(27.0))
            .px(px(8.0))
            .rounded(px(ds.radius_md))
            .flex()
            .items_center()
            .justify_between()
            .bg(rgb(if is_active { ds.panel } else { ds.bg }))
            .when(is_active, |el| el.shadow(extruded_shadow(ds)))
            .hover(move |el| el.bg(rgb(hover)))
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| {
                    this.palette.set_category(cat);
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(7.0))
                    .min_w_0()
                    .when(star_prefix, |row| {
                        row.child(
                            div()
                                .text_size(px(11.0))
                                .text_color(rgb(if is_active { ds.warning } else { ds.muted }))
                                .child("★"),
                        )
                    })
                    .when_some(icon.filter(|_| !star_prefix), |row, bytes| {
                        row.child(render_svg_icon(
                            bytes,
                            12.0,
                            if is_active { cat_color } else { ds.muted },
                        ))
                    })
                    .when(icon.is_none() && !star_prefix, |row| {
                        row.child(led_dot(
                            if is_active { cat_color } else { ds.muted },
                            4.5,
                            is_active,
                        ))
                    })
                    .child(
                        div()
                            .truncate()
                            .text_size(px(11.0))
                            .font_weight(if is_active {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::NORMAL
                            })
                            .text_color(rgb(if is_active { ds.text } else { ds.muted }))
                            .child(label),
                    ),
            )
            .child(
                div()
                    .font_family("monospace")
                    .text_size(px(9.5))
                    .text_color(rgb(if is_active { cat_color } else { ds.muted }))
                    .child(count.to_string()),
            )
    }
}

fn sidebar_section_label(ds: &DesignSystem, text: &str, top_pad: bool) -> Div {
    div()
        .px(px(8.0))
        .when(top_pad, |el| el.pt(px(8.0)))
        .pb(px(2.0))
        .text_size(px(9.0))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgb(ds.muted))
        .child(text.to_string())
}

fn category_visuals<'a>(
    app: &'a DawApp,
    cat: PaletteCategory,
) -> (&'a str, Option<&'static [u8]>, bool) {
    match cat {
        PaletteCategory::Favorites => (app.tr("palette.cat_favorites"), None, true),
        PaletteCategory::Recent => (app.tr("palette.cat_recent"), None, false),
        PaletteCategory::Devices => (app.tr("palette.cat_devices"), Some(ICON_INSTRUMENT), false),
        PaletteCategory::Hey => (app.tr("palette.cat_hey"), Some(ICON_EFFECT), false),
        PaletteCategory::Instrument => (
            app.tr("palette.cat_instruments"),
            Some(ICON_INSTRUMENT),
            false,
        ),
        PaletteCategory::Component => (app.tr("palette.cat_effects"), Some(ICON_EFFECT), false),
        PaletteCategory::Primitive => (
            app.tr("palette.cat_primitives"),
            Some(ICON_PRIMITIVE),
            false,
        ),
        PaletteCategory::Action => (app.tr("palette.cat_actions"), Some(ICON_ACTION), false),
        PaletteCategory::All => (app.tr("palette.cat_all"), None, false),
    }
}

fn browser_shadow(ds: &DesignSystem) -> Vec<BoxShadow> {
    if ds.is_dark() {
        vec![
            BoxShadow::new(px(0.0), px(20.0), rgba(0x000000cc).into()).blur_radius(px(44.0)),
            BoxShadow::new(px(0.0), px(4.0), rgba(0x00000088).into()).blur_radius(px(12.0)),
            BoxShadow::new(px(-1.0), px(-1.0), rgba(ds.shadow_light()).into()).blur_radius(px(4.0)),
        ]
    } else {
        vec![
            BoxShadow::new(px(0.0), px(18.0), rgba(0x0f172a38).into()).blur_radius(px(38.0)),
            BoxShadow::new(px(0.0), px(4.0), rgba(0x0f172a1c).into()).blur_radius(px(10.0)),
            BoxShadow::new(px(-1.0), px(-1.0), rgba(0xffffffdd).into()).blur_radius(px(3.0)),
        ]
    }
}

pub(super) fn entry_visuals(
    ds: &DesignSystem,
    entry: &PaletteEntry,
    is_fx_action: bool,
) -> (&'static [u8], u32, &'static str) {
    match entry.kind {
        EntryKind::Instrument => {
            let label = if entry.plugin.is_some() {
                "VST3"
            } else {
                "INST"
            };
            (ICON_INSTRUMENT, ds.accent, label)
        }
        EntryKind::Component => {
            let label = if entry.plugin.is_some() {
                "VST3 FX"
            } else if entry.component_id.is_some() {
                "LUA FX"
            } else {
                "FX"
            };
            (ICON_EFFECT, ds.orange, label)
        }
        EntryKind::Primitive => (ICON_PRIMITIVE, ds.cyan, "DSP"),
        EntryKind::Action => {
            if is_fx_action {
                (ICON_EFFECT, ds.orange, "FX")
            } else if entry.is_tool {
                (ICON_LUA, ds.success, "LUA")
            } else {
                (ICON_ACTION, ds.success, "CMD")
            }
        }
    }
}

fn category_color(ds: &DesignSystem, kind: PaletteCategory) -> u32 {
    match kind {
        PaletteCategory::Favorites => ds.warning,
        PaletteCategory::Recent => ds.cyan,
        PaletteCategory::Devices | PaletteCategory::All | PaletteCategory::Instrument => ds.accent,
        PaletteCategory::Hey | PaletteCategory::Primitive => ds.cyan,
        PaletteCategory::Component => ds.orange,
        PaletteCategory::Action => ds.success,
    }
}

pub(super) fn tag_color(ds: &DesignSystem, tag: BrowserTag) -> u32 {
    match tag {
        BrowserTag::Native | BrowserTag::SynthKeys => ds.accent,
        BrowserTag::Vst3 | BrowserTag::Sampler | BrowserTag::SpaceTime | BrowserTag::ModUtility => {
            ds.cyan
        }
        BrowserTag::Dynamics | BrowserTag::ToneFilter => ds.orange,
        BrowserTag::Lua | BrowserTag::Commands => ds.success,
    }
}
