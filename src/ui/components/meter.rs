//! Vertical meters for the Mixer and Arrangement.
use crate::ui::DesignSystem;
use gpui::{Div, div, prelude::*, px, relative, rgb, rgba};

/// Narrow track bus meter (Arrangement TCP).
pub(in crate::ui) fn track_peak_meter(ds: &DesignSystem, peak: f32) -> Div {
    let level = db_fraction(peak);
    let ranges = meter_ranges(ds);
    div()
        .absolute()
        .right(px(4.0))
        .top(px(4.0))
        .bottom(px(4.0))
        .w(px(5.0))
        .bg(rgb(ds.panel_dark))
        .rounded(px(1.5))
        .overflow_hidden()
        .children(
            ranges
                .into_iter()
                .filter(|(start, _, _)| level > *start)
                .map(|(start, end, color)| {
                    div()
                        .absolute()
                        .left_0()
                        .right_0()
                        .bottom(relative(start))
                        .h(relative(level.min(end) - start))
                        .bg(rgb(color))
                }),
        )
}

const METER_FLOOR_DB: f32 = -60.0;
const METER_CEIL_DB: f32 = 3.0;

fn db_fraction(linear: f32) -> f32 {
    if linear <= 1e-6 {
        return 0.0;
    }
    let db = 20.0 * linear.log10();
    ((db - METER_FLOOR_DB) / (METER_CEIL_DB - METER_FLOOR_DB)).clamp(0.0, 1.0)
}

fn db_mark_fraction(db: f32) -> f32 {
    ((db - METER_FLOOR_DB) / (METER_CEIL_DB - METER_FLOOR_DB)).clamp(0.0, 1.0)
}

fn meter_ranges(ds: &DesignSystem) -> [(f32, f32, u32); 3] {
    let amber = db_mark_fraction(-12.);
    let red = db_mark_fraction(0.);
    [
        (0., amber, ds.success),
        (amber, red, ds.warning),
        (red, 1., ds.danger),
    ]
}

/// Studio stereo L/R meter for the Mixer: Peak + RMS + Peak Hold + dBFS/dBTP scale.
pub(in crate::ui) fn stereo_mixer_meter(
    ds: &DesignSystem,
    peak: [f32; 2],
    rms: [f32; 2],
    hold: f32,
    show_scale: bool,
) -> Div {
    let zero_db = db_mark_fraction(0.0);
    let hold_frac = db_fraction(hold);
    let clipped = hold >= 1.0;

    let ranges = meter_ranges(ds);
    let bar = |p: f32, r: f32| {
        let p_frac = db_fraction(p);
        let r_frac = db_fraction(r).min(p_frac);
        div()
            .relative()
            .w(px(7.0))
            .h_full()
            .bg(rgb(ds.panel_dark))
            .rounded(px(1.5))
            .overflow_hidden()
            .children(
                ranges
                    .into_iter()
                    .filter(|(start, _, _)| p_frac > *start)
                    .map(|(start, end, color)| {
                        div()
                            .absolute()
                            .left_0()
                            .right_0()
                            .bottom(relative(start))
                            .h(relative(p_frac.min(end) - start))
                            .bg(rgba((color << 8) | 0xb8))
                    }),
            )
            .when(r_frac > 0.005, |el| {
                el.child(
                    div()
                        .absolute()
                        .left(px(1.5))
                        .right(px(1.5))
                        .bottom_0()
                        .h(relative(r_frac))
                        .bg(rgba((ds.text << 8) | 0x45)),
                )
            })
            .when(hold_frac > 0.005, |el| {
                el.child(
                    div()
                        .absolute()
                        .left_0()
                        .right_0()
                        .bottom(relative(hold_frac.min(0.985)))
                        .h(px(2.0))
                        .bg(rgb(if clipped { ds.danger } else { ds.text })),
                )
            })
            .child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .bottom(relative(zero_db))
                    .h(px(1.0))
                    .bg(rgba((ds.danger << 8) | 0x66)),
            )
    };

    let mut container = div()
        .h_full()
        .py(px(4.0))
        .flex()
        .items_stretch()
        .gap(px(2.0))
        .flex_shrink_0()
        .child(bar(peak[0], rms[0]))
        .child(bar(peak[1], rms[1]));

    if show_scale {
        let ticks = [0.0_f32, -6.0, -12.0, -24.0, -48.0];
        container = container.child(
            div()
                .relative()
                .w(px(22.0))
                .h_full()
                .flex_shrink_0()
                .children(ticks.into_iter().map(|db| {
                    let frac = db_mark_fraction(db);
                    div()
                        .absolute()
                        .left_0()
                        .right_0()
                        .bottom(relative(frac))
                        .mb(px(-4.5))
                        .flex()
                        .items_center()
                        .gap(px(2.0))
                        .child(div().w(px(3.0)).h(px(1.0)).bg(rgb(if db == 0.0 {
                            ds.danger
                        } else {
                            ds.border
                        })))
                        .child(
                            div()
                                .text_size(px(8.5))
                                .text_color(rgb(if db == 0.0 { ds.danger } else { ds.muted }))
                                .child(format!("{db:.0}")),
                        )
                })),
        );
    }

    container
}

pub(in crate::ui) fn format_peak_db(linear: f32) -> String {
    if linear <= 1e-4 {
        "−∞".into()
    } else {
        let db = 20.0 * linear.log10();
        if db >= 0.0 {
            format!("+{db:.1}")
        } else {
            format!("{db:.1}")
        }
    }
}

/// Compact stereo sample peaks, above/below the shared zero line. The number
/// is the hotter channel's held peak, even when the bars have fallen back.
pub(in crate::ui) fn stage_meter(
    ds: &DesignSystem,
    label: &'static str,
    peak: [f32; 2],
    hold: [f32; 2],
) -> Div {
    let max = hold[0].max(hold[1]);
    div()
        .flex()
        .flex_1()
        .min_w_0()
        .items_center()
        .gap(px(4.))
        .text_size(px(10.5))
        .child(div().w(px(23.)).text_color(rgb(ds.muted)).child(label))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(1.))
                .children(peak.into_iter().zip(hold).map(|(p, h)| {
                    let level = db_fraction(p);
                    div()
                        .relative()
                        .h(px(4.))
                        .w_full()
                        .overflow_hidden()
                        .bg(rgb(ds.panel_dark))
                        .children(
                            meter_ranges(ds)
                                .into_iter()
                                .filter(|(start, _, _)| level > *start)
                                .map(|(start, end, color)| {
                                    div()
                                        .absolute()
                                        .left(relative(start))
                                        .w(relative(level.min(end) - start))
                                        .h_full()
                                        .bg(rgb(color))
                                }),
                        )
                        .child(
                            div()
                                .absolute()
                                .left(relative(db_mark_fraction(0.)))
                                .w(px(1.))
                                .h_full()
                                .bg(rgb(ds.muted)),
                        )
                        .when(h > 0., |bar| {
                            bar.child(
                                div()
                                    .absolute()
                                    .left(relative(db_fraction(h)))
                                    .ml(px(-2.))
                                    .w(px(2.))
                                    .h_full()
                                    .bg(rgb(if h >= 1. { ds.danger } else { ds.text })),
                            )
                        })
                })),
        )
        .child(
            div()
                .w(px(36.))
                .text_right()
                .text_color(rgb(if max >= 1. { ds.danger } else { ds.text }))
                .child(format_peak_db(max)),
        )
}
