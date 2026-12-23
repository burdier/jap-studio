//! Display the last audio block's detector or cutoff without running DSP in the UI.
use super::*;
pub(super) fn monitor(ds: &DesignSystem, id: &str, reading: f32, base: f32) -> Option<Div> {
    let (title, value, position, ink) = match id {
        "hay.fx.lab440_auto_filter" | "hay.fx.lab440_bjt" => {
            let hz = if reading > 0. { reading } else { base };
            (
                "BJT  ·  LP 24",
                knobs::format_fx_value("Hz", hz),
                (hz / 20.).log10() / 3.,
                ds.orange,
            )
        }
        "hay.fx.lab440_follower" | "hay.fx.lab440_rc_env" | "hay.fx.lab440_slew" => {
            ("CV", format!("{:.0}%", reading * 100.), reading, ds.cyan)
        }
        _ => return None,
    };
    Some(
        device_mode_row(ds)
            .gap(px(7.))
            .text_size(px(10.))
            .text_color(rgb(ds.muted))
            .child(title)
            .child(
                div()
                    .flex_1()
                    .h(px(4.))
                    .rounded_full()
                    .bg(rgb(ds.panel_dark))
                    .child(
                        div()
                            .h_full()
                            .rounded_full()
                            .bg(rgb(ink))
                            .w(gpui::relative(position.clamp(0., 1.))),
                    ),
            )
            .child(div().min_w(px(46.)).text_color(rgb(ink)).child(value)),
    )
}
