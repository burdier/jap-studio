//! Compact header oscilloscope, L/R peak meter, and active voice counter for the synth.
use crate::ui::{DawApp, synth_curves::sample_wavetable_preview};
use gpui::{Bounds, IntoElement, canvas, div, fill, point, prelude::*, px, rgb, rgba, size};

impl DawApp {
    pub(super) fn render_synth_header_scope(&self) -> impl IntoElement + use<> {
        let ds = &self.ds;
        let active_notes = self.synth.active_note_count();
        let live_audio = self.synth_ui.scope_active();
        let params = &self.synth.params;
        let lab = params.engine == elevate::devices::synth::SynthEngineKind::Lab440;
        let mut wave: Vec<f32> = if live_audio && !self.synth_ui.scope_wave.is_empty() {
            self.synth_ui.scope_wave.clone()
        } else if lab {
            vec![0.; 96]
        } else {
            let mut preview = [0.0_f32; 96];
            sample_wavetable_preview(
                params.voice.osc_a_table,
                params.custom_wt_a.as_deref(),
                params.shape,
                params.voice.osc_a_warp_mode,
                params.voice.osc_a_warp,
                &mut preview,
            );
            preview.into_iter().map(|v| v * 0.72).collect()
        };
        // Auto-scale only the trace. The meters retain the actual peak levels.
        if lab {
            let peak = wave.iter().fold(0.01_f32, |a, v| a.max(v.abs()));
            for x in &mut wave {
                *x *= 0.90 / peak;
            }
        }
        let meter_l = self.synth_ui.meter_l;
        let meter_r = self.synth_ui.meter_r;
        let cyan = ds.cyan;
        let accent = ds.accent;
        let border = ds.border;

        div()
            .flex()
            .items_center()
            .gap(px(5.))
            .px(px(6.))
            .py(px(3.))
            .rounded(px(ds.radius_sm))
            .bg(rgb(ds.bg))
            .border_1()
            .border_color(rgb(if live_audio { ds.cyan } else { ds.border }))
            .child(
                div()
                    .w(px(if lab { 168. } else { 74. }))
                    .h(px(if lab { 42. } else { 20. }))
                    .child(
                        canvas(
                            |_, _, _| (),
                            move |bounds, (), window, _| {
                                let w = f32::from(bounds.size.width).max(1.0);
                                let h = f32::from(bounds.size.height).max(1.0);
                                let mid = h * 0.5;
                                window.paint_quad(fill(
                                    Bounds::new(
                                        point(bounds.left(), bounds.top() + px(mid)),
                                        size(px(w), px(1.0)),
                                    ),
                                    rgba((border << 8) | 0x60),
                                ));
                                let n = wave.len().max(2);
                                let dx = w / n as f32;
                                let col = if live_audio {
                                    rgb(cyan)
                                } else {
                                    rgba((cyan << 8) | 0x77)
                                };
                                for i in 0..n {
                                    let y = mid - wave[i].clamp(-1.0, 1.0) * (mid - 2.0);
                                    let prev = if i > 0 {
                                        mid - wave[i - 1].clamp(-1.0, 1.0) * (mid - 2.0)
                                    } else {
                                        y
                                    };
                                    let top = y.min(prev);
                                    let seg_h = (y - prev).abs().max(1.5);
                                    window.paint_quad(fill(
                                        Bounds::new(
                                            point(
                                                bounds.left() + px(i as f32 * dx),
                                                bounds.top() + px(top),
                                            ),
                                            size(px((dx + 0.6).max(1.3)), px(seg_h)),
                                        ),
                                        col,
                                    ));
                                }
                            },
                        )
                        .size_full(),
                    ),
            )
            .child(
                div().w(px(10.)).h(px(20.)).child(
                    canvas(
                        |_, _, _| (),
                        move |bounds, (), window, _| {
                            let h = f32::from(bounds.size.height).max(1.0);
                            for (ch, lv) in [(0, meter_l), (1, meter_r)] {
                                let x = ch as f32 * 5.0;
                                window.paint_quad(fill(
                                    Bounds::new(
                                        point(bounds.left() + px(x), bounds.top()),
                                        size(px(3.5), px(h)),
                                    ),
                                    rgba((border << 8) | 0x55),
                                ));
                                let mh = (lv.clamp(0.0, 1.0).sqrt() * h).max(1.0);
                                window.paint_quad(fill(
                                    Bounds::new(
                                        point(bounds.left() + px(x), bounds.top() + px(h - mh)),
                                        size(px(3.5), px(mh)),
                                    ),
                                    rgb(if lv > 0.85 { accent } else { cyan }),
                                ));
                            }
                        },
                    )
                    .size_full(),
                ),
            )
            .child(
                div()
                    .font_family("monospace")
                    .text_size(px(9.))
                    .text_color(rgb(if active_notes > 0 { ds.cyan } else { ds.muted }))
                    .child(format!("{active_notes}v")),
            )
    }
}
