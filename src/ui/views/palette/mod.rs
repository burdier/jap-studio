//! Floating device and action launcher. No scrim or focus trap.
mod header;
mod layout;
use layout::BrowserLayout;
mod inspector;
mod rows;

use crate::ui::{
    DawApp, DesignSystem,
    components::button::{extruded_shadow, flat_control, led_dot},
    design::blend_color,
    icons::render_svg_icon,
    palette::{BrowserTag, PaletteCategory, PaletteEntry},
};
use elevate::catalog::{CatalogAction, EntryKind};
use gpui::{
    BoxShadow, Context, Div, FontWeight, IntoElement, MouseButton, div, prelude::*, px, rgb, rgba,
};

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
    pub(in crate::ui) fn render_palette(
        &self,
        viewport: gpui::Size<gpui::Pixels>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let ds = &self.ds;

        let results = self.palette.results();
        let layout = BrowserLayout::new(viewport, results.len(), self.palette.panel.is_some());
        let has_filters =
            !self.palette.query().is_empty() || !self.palette.active_tags().is_empty();
        div()
            .absolute()
            .left(px(layout.left))
            .top(px(layout.top))
            .w(px(layout.width))
            .h(px(layout.height))
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded(px(10.))
            .bg(rgb(ds.panel))
            .border_1()
            .border_color(rgb(ds.border))
            .shadow(browser_shadow(ds))
            .occlude()
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                this.palette.close();
                cx.notify();
            }))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(self.render_palette_header(layout, has_filters, cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .min_w_0()
                    .py(px(layout::LIST_PAD))
                    .px(px(6.))
                    .flex()
                    .flex_col()
                    .overflow_hidden()
                    .child(self.render_palette_results_list(
                        layout,
                        self.palette.category(),
                        has_filters,
                        cx,
                    )),
            )
            .child(self.render_palette_footer(self.palette.selected_entry(), cx))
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

    fn render_palette_footer(
        &self,
        selected_entry: Option<PaletteEntry>,
        cx: &mut Context<Self>,
    ) -> Div {
        let ds = &self.ds;
        let footer_action = selected_entry.map(|entry| {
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

        let color = ds.track_color(self.palette.target_track().unwrap_or(self.cursor_row));
        div()
            .h(px(layout::FOOTER))
            .flex_shrink_0()
            .px(px(10.))
            .border_t_1()
            .border_color(rgb(ds.border))
            .flex()
            .items_center()
            .gap(px(8.))
            .child(led_dot(color, 5., false))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(11.))
                    .text_color(rgb(ds.muted))
                    .child(self.palette_target_label()),
            )
            .when(cfg!(target_os = "linux"), |bar| {
                bar.child(
                    flat_control(ds, false, ds.accent)
                        .id("palette-wine-install-btn")
                        .flex_shrink_0()
                        .h(px(23.))
                        .px(px(7.))
                        .text_size(px(10.))
                        .child(self.tr("wine.open_btn"))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, window, cx| {
                                this.palette.close();
                                this.open_wine_installer(None, window, cx);
                                cx.stop_propagation();
                                cx.notify();
                            }),
                        ),
                )
            })
            .when_some(footer_action, |bar, (entry, unavailable, color, label)| {
                bar.child(
                    flat_control(ds, !unavailable, color)
                        .id("palette-primary-cta")
                        .flex_shrink_0()
                        .h(px(24.0))
                        .px(px(9.0))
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
}

fn category_label(app: &DawApp, cat: PaletteCategory) -> &'static str {
    app.tr(match cat {
        PaletteCategory::Favorites => "palette.cat_favorites",
        PaletteCategory::Recent => "palette.cat_recent",
        PaletteCategory::Devices => "palette.cat_devices",
        PaletteCategory::Hey => "palette.cat_hey",
        PaletteCategory::Instrument => "palette.cat_instruments",
        PaletteCategory::Component => "palette.cat_effects",
        PaletteCategory::Primitive => "palette.cat_primitives",
        PaletteCategory::Action => "palette.cat_actions",
        PaletteCategory::All => "palette.cat_all",
    })
}

fn browser_shadow(ds: &DesignSystem) -> Vec<BoxShadow> {
    if ds.is_dark() {
        vec![
            BoxShadow::new(px(0.0), px(20.0), rgba(0x00000070).into()).blur_radius(px(44.0)),
            BoxShadow::new(px(0.0), px(4.0), rgba(0x00000050).into()).blur_radius(px(12.0)),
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
