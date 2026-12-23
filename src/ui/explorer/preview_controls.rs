use super::Explorer;
use crate::ui::{components::slider, icons::render_svg_icon};
use gpui::{Context, Div, MouseButton, Stateful, div, prelude::*, px, rgb};
const HEADPHONES: &[u8] = include_bytes!("../../../assets/icons/toolbar/headphones.svg");
impl Explorer {
    pub(super) fn render_preview_controls(&self, cx: &mut Context<Self>) -> Div {
        let style = self.style;
        let automatic = self.preview.automatic;
        let icon_color = if automatic { style.accent } else { style.muted };
        div()
            .flex()
            .flex_wrap()
            .flex_shrink_0()
            .items_center()
            .gap_1()
            .px_2()
            .pb_1()
            .child(
                div()
                    .id("library-preview-auto")
                    .flex()
                    .items_center()
                    .gap_1()
                    .h(px(22.0))
                    .px_1()
                    .rounded(px(style.radius))
                    .cursor_pointer()
                    .bg(rgb(if automatic {
                        style.selected
                    } else {
                        style.panel
                    }))
                    .hover(move |s| s.bg(rgb(style.hover)))
                    .text_color(rgb(icon_color))
                    .child(render_svg_icon(HEADPHONES, 13.0, icon_color))
                    .child("Auto")
                    .tooltip(|window, cx| {
                        gpui::component::tooltip::Tooltip::new(
                            "Preview when selecting or navigating with arrow keys",
                        )
                        .build(window, cx)
                    })
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.toggle_auto_preview(cx);
                        }),
                    ),
            )
            .child(self.render_sync_bpm_button(cx))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .ml_auto()
                    .child(div().text_color(rgb(style.muted)).child("Vol"))
                    .child(self.render_preview_level_button("−", -10, cx))
                    .child(
                        div()
                            .w(px(32.0))
                            .text_center()
                            .whitespace_nowrap()
                            .font_family("monospace")
                            .child(format!("{}%", self.preview.level)),
                    )
                    .child(self.render_preview_level_button("+", 10, cx)),
            )
    }

    fn render_preview_level_button(
        &self,
        label: &'static str,
        direction: i16,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let style = self.style;
        div()
            .id(("library-preview-volume", usize::from(direction > 0)))
            .size(px(20.0))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(style.radius))
            .bg(rgb(style.hover))
            .hover(move |s| s.bg(rgb(style.selected)))
            .cursor_pointer()
            .text_color(rgb(style.accent))
            .child(label)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| {
                    this.change_preview_level(direction, cx);
                }),
            )
    }

    fn render_sync_bpm_button(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let style = self.style;
        let active = self.preview.sync_bpm;
        let label = match self.preview.synced_bpm {
            Some(bpm) if active => format!("Sync {bpm:.0}"),
            _ => "Sync BPM".into(),
        };
        div()
            .id("library-preview-sync-bpm")
            .h(px(22.0))
            .px_1()
            .flex()
            .items_center()
            .rounded(px(style.radius))
            .cursor_pointer()
            .text_xs()
            .bg(rgb(if active { style.selected } else { style.panel }))
            .text_color(rgb(if active { style.accent } else { style.muted }))
            .hover(move |s| s.bg(rgb(style.hover)))
            .child(label)
            .tooltip(|window, cx| {
                gpui::component::tooltip::Tooltip::new(
                    "Warp & loop audio previews to match project BPM",
                )
                .build(window, cx)
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.toggle_sync_bpm(cx);
                    cx.stop_propagation();
                }),
            )
    }

    pub(super) fn render_preview_scrub_bar(&self, fraction: f64, cx: &mut Context<Self>) -> Div {
        let style = self.style;
        let pct = (fraction * 100.0).clamp(0.0, 100.0);
        let on_seek: slider::FractionSet =
            std::rc::Rc::new(cx.listener(|this, frac: &f32, _, cx| {
                this.seek_preview(f64::from(*frac), cx);
            }));
        let on_reset: slider::Reset = std::rc::Rc::new(cx.listener(|this, _, _, cx| {
            this.seek_preview(0.0, cx);
        }));
        div()
            .flex()
            .items_center()
            .gap_2()
            .px_2()
            .pb_1()
            .flex_shrink_0()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(div().flex_1().min_w_0().child(slider::slider_bar(
                style,
                style.accent,
                gpui::ElementId::Name("explorer-preview-scrub".into()),
                fraction as f32,
                on_seek,
                on_reset,
            )))
            .child(
                div()
                    .w(px(30.0))
                    .text_right()
                    .text_xs()
                    .font_family("monospace")
                    .text_color(rgb(style.muted))
                    .child(format!("{pct:.0}%")),
            )
    }
}
