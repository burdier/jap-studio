//! Empty Arrangement state; opens the same browser as :add and the a key.
use crate::ui::{DawApp, explorer::ExplorerSampleDrag, icons::render_svg_icon};
use gpui::{Context, IntoElement, MouseButton, div, prelude::*, px, rgb};

impl DawApp {
    pub(in crate::ui) fn render_empty_arrangement(
        &self,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let ds = &self.ds;
        let accent = ds.cyan;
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
                    .id("start-choices")
                    .w_full()
                    .max_h_full()
                    .overflow_y_scroll()
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .flex_col()
                            .items_center()
                            .gap_3()
                            .p_3()
                            .child(
                                div()
                                    .text_color(rgb(ds.text))
                                    .text_base()
                                    .text_center()
                                    .child(self.tr("start.drop")),
                            )
                            .when(!self.paint_sample.active, |el| {
                                let icons: [&'static [u8]; 4] = [
                                    include_bytes!("../../../assets/icons/toolbar/mic.svg"),
                                    include_bytes!("../../../assets/icons/toolbar/music-note.svg"),
                                    include_bytes!("../../../assets/icons/toolbar/piano.svg"),
                                    include_bytes!("../../../assets/icons/toolbar/sound-wave.svg"),
                                ];
                                el.child(
                                    div()
                                        .w_full()
                                        .max_w(px(460.))
                                        .flex()
                                        .flex_wrap()
                                        .justify_center()
                                        .gap_2()
                                        .children(
                                            crate::ui::fx::library::starters().enumerate().map(
                                                |(i, p)| {
                                                    let color =
                                                        [ds.cyan, ds.pink, ds.orange, ds.accent][i];
                                                    let name = p.name.clone();
                                                    let detail = p.category.clone();
                                                    div()
                                                        .id(("starter", i))
                                                        .w(px(218.))
                                                        .max_w_full()
                                                        .flex()
                                                        .items_center()
                                                        .gap_3()
                                                        .p_3()
                                                        .rounded(px(ds.radius_lg))
                                                        .border_1()
                                                        .bg(rgb(ds.panel))
                                                        .border_color(rgb(ds.frame_border()))
                                                        .hover(move |s| s.border_color(rgb(color)))
                                                        .cursor_pointer()
                                                        .on_mouse_down(
                                                            MouseButton::Left,
                                                            cx.listener(
                                                                move |this, _, window, cx| {
                                                                    this.start_with_preset(
                                                                        p.clone(),
                                                                        i == 2,
                                                                        cx,
                                                                    );
                                                                    window.focus(
                                                                        &this.focus_handle,
                                                                        cx,
                                                                    );
                                                                    cx.stop_propagation();
                                                                },
                                                            ),
                                                        )
                                                        .child(render_svg_icon(
                                                            icons[i], 20., color,
                                                        ))
                                                        .child(
                                                            div()
                                                                .min_w_0()
                                                                .flex_1()
                                                                .flex()
                                                                .flex_col()
                                                                .gap_1()
                                                                .child(
                                                                    div()
                                                                        .truncate()
                                                                        .text_sm()
                                                                        .text_color(rgb(ds.text))
                                                                        .child(name),
                                                                )
                                                                .child(
                                                                    div()
                                                                        .truncate()
                                                                        .text_xs()
                                                                        .text_color(rgb(ds.muted))
                                                                        .child(detail),
                                                                ),
                                                        )
                                                },
                                            ),
                                        ),
                                )
                                .child(div().flex().justify_center().flex_wrap().gap_2()
                                .child(div().id("new-chop-drop").cursor_pointer().px_3().py_1().text_sm()
                                  .text_color(rgb(accent)).rounded(px(ds.radius_lg)).bg(rgb(ds.panel))
                                  .drag_over::<ExplorerSampleDrag>(move|s,_,_,_|s.border_1().border_color(rgb(accent)))
                                  .drag_over::<gpui::ExternalPaths>(move|s,_,_,_|s.border_1().border_color(rgb(accent)))
                                  .on_drop(cx.listener(|this,file:&ExplorerSampleDrag,w,cx|{
                                    if elevate::explorer::EntryKind::for_file(&file.path)==elevate::explorer::EntryKind::Audio{
                                        this.new_chop_from_file(file.path.clone(),cx);
                                    }else{this.drop_arrangement_files(std::slice::from_ref(&file.path),None,w,cx);}
                                    cx.stop_propagation();
                                  }))
                                  .on_drop(cx.listener(|this,paths:&gpui::ExternalPaths,w,cx|{
                                    if let [f]=paths.paths() && elevate::explorer::EntryKind::for_file(f)==elevate::explorer::EntryKind::Audio{
                                        this.new_chop_from_file(f.clone(),cx);
                                    }else{this.drop_arrangement_files(paths.paths(),None,w,cx);}
                                    cx.stop_propagation();
                                  }))
                                  .on_click(cx.listener(|this,_,w,cx|{
                                    this.insert_chop();w.focus(&this.focus_handle,cx);cx.stop_propagation();cx.notify();
                                  })).child("+ Hay Chop"))
                                .child(
                                    div()
                                        .cursor_pointer()
                                        .text_color(rgb(ds.accent))
                                        .text_sm()
                                        .px_3()
                                        .py_1()
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(|this, _, window, cx| {
                                                this.open_palette();
                                                window.focus(&this.focus_handle, cx);
                                                cx.stop_propagation();
                                                cx.notify();
                                            }),
                                        )
                                        .child(self.tr("arrangement.empty.title"))),
                                )
                            }),
                    ),
            )
    }
}
