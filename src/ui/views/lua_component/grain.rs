//! Preview the grain windows over 500 ms. This is a control view, not a live waveform.
use super::*;
use elevate::primitives::granular::{density, window};
use elevate::scripting::audio_components::AudioComponent;
use std::collections::BTreeMap;

pub(super) fn display(
    ds: &DesignSystem,
    target: FxTarget,
    id: FxId,
    desc: &AudioComponent,
    params: &BTreeMap<u32, f32>,
    bpm: f32,
    cx: &mut Context<DawApp>,
) -> impl IntoElement {
    let default = |key| {
        desc.controls
            .iter()
            .find(|c| c.id == key)
            .map_or(0., |c| c.default)
    };
    let value = |key| params.get(&key).copied().unwrap_or_else(|| default(key));
    let (size, pitch) = (value(0), value(2));
    let hz = density(value(1), value(8) as u8, bpm);
    let reverse = desc.id == "hay.fx.grain_reverse";
    let harmony = desc.id == "hay.fx.grain_harmony";
    let primary = if reverse { ds.orange } else { ds.accent };
    let mut curves = Vec::new();
    for n in 0..(hz * 0.5).ceil() as usize {
        let start = 2. * n as f32 / hz;
        for voice in 0..if harmony { 2 } else { 1 } {
            let tone = pitch + voice as f32 * value(7);
            let height = (0.48 + tone / 60.).clamp(0.12, 0.87);
            let color = if voice == 1 { ds.cyan } else { primary };
            let points = (0..=24)
                .map(|i| {
                    let t = i as f32 / 24.;
                    let x = start + t * size / 500.;
                    (if reverse { 1. - x } else { x }, 0.94 - height * window(t))
                })
                .filter(|(x, _)| (0.0..=1.).contains(x))
                .collect::<Vec<_>>();
            if points.len() > 1 {
                curves.push(CurvePath {
                    points,
                    color,
                    stroke_px: 1.35,
                    fill_alpha: 22,
                });
            }
        }
    }
    let model = CurveModel {
        header: "X · Size    Y · Pitch".into(),
        readout: format!("{size:.0} ms   {hz:.1} Hz   {pitch:+.1} st").into(),
        grid_x: vec![0.25, 0.5, 0.75],
        grid_y: vec![0.5],
        baseline: Some(0.94),
        curves,
        anchors: vec![CurveAnchor {
            x: (size - 12.) / 228.,
            y: (12. - pitch) / 24.,
            color: ds.cyan,
            stem: true,
            crosshair: true,
        }],
        height_px: crate::ui::components::device_layout::DEVICE_CURVE_H,
        ..Default::default()
    };
    let initial = (default(0), default(2));
    let handler: GestureHandler =
        Rc::new(cx.listener(move |this, gesture: &CurveGesture, _, cx| {
            let (ms, st) = match *gesture {
                CurveGesture::Move { x, y, .. } => (
                    (12. + 228. * x.clamp(0., 1.)).round(),
                    (12. - 24. * y.clamp(0., 1.)).round(),
                ),
                CurveGesture::Reset => initial,
                _ => return,
            };
            if let Err(e) = this.edit_fx_pair(
                target.track,
                FxEdit::Parameter(id, 0, ms),
                Some((id, 2, st)),
            ) {
                this.status_message = e;
            }
            cx.notify();
        }));
    interactive_curve_box(
        gpui::ElementId::Name(format!("grain-{}", id.0).into()),
        ds,
        model,
        handler,
    )
}
