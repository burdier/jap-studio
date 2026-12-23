//! Optional inline details with the full name, vendor and tags.
use super::entry_visuals;
use crate::ui::{
    DawApp,
    components::button::flat_control,
    palette::{BrowserTag, entry_vendor_and_format},
};
use elevate::catalog::CatalogAction;
use gpui::{Context, Div, FontWeight, MouseButton, div, prelude::*, px, rgb};

impl DawApp {
    pub(super) fn render_palette_details(&self, cx: &mut Context<Self>) -> Div {
        let ds = &self.ds;
        let base = div()
            .flex()
            .flex_col()
            .gap(px(4.))
            .text_size(px(11.))
            .text_color(rgb(ds.muted));
        let Some(entry) = self.palette.results().get(self.palette.selected()) else {
            return base.child(self.tr("palette.nav_hint"));
        };
        let (_, color, _) = entry_visuals(ds, entry, entry.is_fx_action());
        let (vendor, format) = entry_vendor_and_format(entry);
        let body = match &entry.action {
            CatalogAction::Unavailable(reason) => reason.clone(),
            CatalogAction::Invoke(_) => entry.summary.clone(),
        };
        base.child(
            div()
                .text_color(rgb(ds.text))
                .font_weight(FontWeight::SEMIBOLD)
                .child(format!("{}  ·  {vendor}  ·  {format}", entry.name)),
        )
        .child(body)
        .child(self.render_inspector_tags(entry.tags(), color, cx))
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
}
