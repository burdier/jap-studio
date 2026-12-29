//! A shared time axis for the stage meters and detector. GR descends
//! from zero, leaving a separate lane for the input and output peaks.
use crate::ui::{
    DawApp, DesignSystem,
    components::{
        button::choice_button,
        curve_overlay::{
            CurvePath,
            paint::{paint_curve, paint_grid},
        },
        device_layout::DEVICE_DUAL_CURVE_H,
    },
    fx::comp_history::History,
};
use elevate::musical::fx::FxId;
use gpui::{Context, Div, MouseButton, canvas, div, prelude::*, px, rgb};

pub(super) fn tabs(
    app: &DawApp,
    id: FxId,
    live: bool,
    lufs: bool,
    cx: &mut Context<DawApp>,
) -> Div {
    let ds = &app.ds;
    let mut tabs = div().flex().items_center().gap(px(3.)).w_full();
    for (name, label, history) in [
        ("comp-live", app.tr("comp.history"), true),
        ("comp-transfer", app.tr("panel.curve"), false),
    ] {
        tabs = tabs.child(
            choice_button(ds, label, live == history, ds.cyan)
                .id((name, id.0 as usize))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |app, _, _, cx| {
                        app.fx.comp_history.entry(id).or_default().show_history = Some(history);
                        cx.stop_propagation();
                        cx.notify();
                    }),
                ),
        );
    }
    tabs.when(lufs, |d| {
        d.child(
            div()
                .text_size(px(9.))
                .text_color(rgb(ds.success))
                .child("LUFS"),
        )
    })
}

pub(super) fn display(ds: &DesignSystem, data: Option<&History>) -> Div {
    let input = ds.muted;
    let output = ds.cyan;
    let reduction = if ds.is_dark() { 0xf59e0b } else { ds.orange };
    let grid = ds.frame_border();
    let trace = |channel, color, stroke_px, fill_alpha| CurvePath {
        points: data.map_or_else(Vec::new, |s| s.points(channel)),
        color,
        stroke_px,
        fill_alpha,
    };
    let before = trace(0, input, 1.2, 22);
    let after = trace(1, output, 1.55, 35);
    let gr = trace(2, reduction, 1.5, 40);
    let label = |name: &'static str, color| div().text_color(rgb(color)).child(name);
    div()
        .w_full()
        .flex_shrink_0()
        .flex()
        .flex_col()
        .bg(rgb(ds.panel_dark))
        .rounded(px(ds.radius_sm))
        .border_1()
        .border_color(rgb(grid))
        .p(px(4.))
        .gap(px(3.))
        .text_size(px(9.5))
        .line_height(px(13.))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(7.))
                .child(label("IN", input))
                .child(label("OUT", output))
                .child(label("dBFS", input))
                .child(div().flex_1())
                .child(label("GR  0…24 dB", reduction)),
        )
        .child(
            canvas(
                |_, _, _| (),
                move |bounds, _, window, _| {
                    paint_grid(
                        bounds,
                        &[0.25, 0.5, 0.75],
                        &[2. / 15., 4. / 15., 6. / 15., 8. / 15., 10. / 15., 5. / 6.],
                        grid,
                        window,
                    );
                    paint_curve(bounds, &before, 0., window);
                    paint_curve(bounds, &after, 0., window);
                    paint_curve(bounds, &gr, 1., window);
                },
            )
            .w_full()
            .h(px(DEVICE_DUAL_CURVE_H - 20.)),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .child(label("−4 s", input))
                .child(div().flex_1())
                .child(label("−60…0 dBFS", input))
                .child(div().flex_1())
                .child(label("0 s", input)),
        )
}
