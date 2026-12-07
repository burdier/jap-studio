//! Empty Arrangement state; opens the same browser as :add and the a key.
use crate::ui::{DawApp, explorer::ExplorerSampleDrag, icons::render_svg_icon};
use gpui::{Context, IntoElement, MouseButton, div, prelude::*, px, rgb};

impl DawApp {
    pub(in crate::ui) fn render_empty_arrangement(
        &self,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let ds = &self.ds;
        div()
            .flex_1()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .bg(rgb(ds.panel_dark))
            .border_1()
            .border_color(rgb(ds.frame_border()))
            .rounded(px(ds.radius_lg))
            .when(self.paint_sample.active, |el| {
                el.cursor(gpui::CursorStyle::Crosshair)
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    if this.paint_sample.active {
                        this.paint_sample_at_empty_arrangement(cx);
                        window.focus(&this.focus_handle, cx);
                        cx.stop_propagation();
                        cx.notify();
                    }
                }),
            )
            .on_drop(
                cx.listener(|this, paths: &gpui::ExternalPaths, window, cx| {
                    this.drop_arrangement_files(paths.paths(), None, window, cx);
                }),
            )
            .on_drop(cx.listener(|this, file: &ExplorerSampleDrag, window, cx| {
                this.drop_arrangement_files(std::slice::from_ref(&file.path), None, window, cx);
            }))
            .child(
                div()
                    .max_w_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap_3()
                    .p_5()
                    .cursor_pointer()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, window, cx| {
                            if this.paint_sample.active {
                                this.paint_sample_at_empty_arrangement(cx);
                            } else {
                                this.open_palette();
                            }
                            window.focus(&this.focus_handle, cx);
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    )
                    .child(
                        div()
                            .p_4()
                            .border_1()
                            .border_color(rgb(ds.accent))
                            .rounded(px(ds.radius_lg))
                            .child(render_svg_icon(
                                include_bytes!("../../../assets/icons/toolbar/plus.svg"),
                                40.0,
                                ds.accent,
                            )),
                    )
                    .child(
                        div()
                            .text_center()
                            .text_lg()
                            .text_color(rgb(ds.text))
                            .child(self.tr("arrangement.empty.title")),
                    )
                    .child(
                        div()
                            .text_center()
                            .text_sm()
                            .text_color(rgb(ds.muted))
                            .child(self.tr("arrangement.empty.subtitle")),
                    ),
            )
    }
}
