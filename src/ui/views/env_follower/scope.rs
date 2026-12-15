//! Live scrolling Peak + Envelope oscilloscope and scaling helpers for Hay Env Follower.
use crate::ui::{
    DawApp,
    components::curve_overlay::{
        CurveAnchor, CurveGesture, CurveModel, CurvePath, GestureHandler, interactive_curve_box,
    },
    env_follower::ENV_SCOPE_LEN,
};
use elevate::musical::{env_follower::EnvFollowerSpec, modulation::LfoPolarity};
use gpui::{Context, IntoElement};
use std::rc::Rc;

impl DawApp {
    pub(super) fn render_env_scope(
        &self,
        env: &EnvFollowerSpec,
        depth: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let ds = &self.ds;
        let env_id = env.id;
        let history = self.env_ui.scopes.get(&env_id.0);

        let map_env_y = |val: f32| -> f32 {
            let sig = match env.polarity {
                LfoPolarity::Unipolar => val.clamp(0.0, 1.0),
                LfoPolarity::Bipolar => (val.clamp(0.0, 1.0) * 2.0 - 1.0).clamp(-1.0, 1.0),
            };
            let scaled = (sig * depth).clamp(-1.0, 1.0);
            match env.polarity {
                LfoPolarity::Bipolar => (0.5 + scaled * 0.42).clamp(0.06, 0.94),
                LfoPolarity::Unipolar => {
                    if depth >= 0.0 {
                        (0.10 + scaled * 0.80).clamp(0.06, 0.94)
                    } else {
                        (0.90 + scaled * 0.80).clamp(0.06, 0.94)
                    }
                }
            }
        };

        let mut env_pts = Vec::with_capacity(ENV_SCOPE_LEN);
        let mut peak_pts = Vec::with_capacity(ENV_SCOPE_LEN);
        let (latest_env, latest_peak) = if let Some(h) = history {
            for i in 0..ENV_SCOPE_LEN {
                let nx = i as f32 / (ENV_SCOPE_LEN - 1) as f32;
                let pk = (0.10 + h.peak[i] * 0.80).clamp(0.06, 0.94);
                peak_pts.push((nx, pk));
                env_pts.push((nx, map_env_y(if env.enabled { h.env[i] } else { 0.0 })));
            }
            (if env.enabled { h.latest_env } else { 0.0 }, h.latest_peak)
        } else {
            for i in 0..ENV_SCOPE_LEN {
                let nx = i as f32 / (ENV_SCOPE_LEN - 1) as f32;
                peak_pts.push((nx, 0.10));
                env_pts.push((nx, map_env_y(0.0)));
            }
            (0.0, 0.0)
        };

        let live_sig = match env.polarity {
            LfoPolarity::Unipolar => latest_env,
            LfoPolarity::Bipolar => (latest_env * 2.0 - 1.0).clamp(-1.0, 1.0),
        };
        let live_out = if env.enabled { live_sig * depth } else { 0.0 };
        let baseline = match env.polarity {
            LfoPolarity::Bipolar => Some(0.5),
            LfoPolarity::Unipolar => Some(if depth >= 0.0 { 0.10 } else { 0.90 }),
        };

        let header = format!(
            "{} · {} / {} · {:.0}%",
            self.env_input_label(env),
            format_ms(env.rise_ms),
            format_ms(env.fall_ms),
            latest_peak * 100.0
        );
        let model = CurveModel {
            grid_x: vec![0.25, 0.5, 0.75],
            grid_y: vec![0.25, 0.5, 0.75],
            baseline,
            curves: vec![
                CurvePath {
                    points: peak_pts,
                    color: ds.muted,
                    stroke_px: 1.0,
                    fill_alpha: 0x16,
                },
                CurvePath {
                    points: env_pts,
                    color: if env.enabled { ds.accent } else { ds.muted },
                    stroke_px: 2.0,
                    fill_alpha: if env.enabled { 0x34 } else { 0x10 },
                },
            ],
            anchors: vec![CurveAnchor {
                x: 1.0,
                y: map_env_y(latest_env),
                stem: false,
                crosshair: true,
                color: if env.enabled { ds.cyan } else { ds.muted },
            }],
            header: header.into(),
            readout: format!("{live_out:+.2}").into(),
            height_px: crate::ui::components::device_layout::DEVICE_CURVE_H,
            ..Default::default()
        };

        let on_gesture: GestureHandler =
            Rc::new(cx.listener(move |this, gesture: &CurveGesture, _, cx| {
                match *gesture {
                    CurveGesture::Move { y, .. } => {
                        this.set_env_gain(env_id, fraction_to_gain(y));
                    }
                    CurveGesture::Wheel { delta, .. } => {
                        if let Some(cur) = this.timeline.modulation.env_follower(env_id) {
                            let factor = if delta > 0.0 { 1.15 } else { 1.0 / 1.15 };
                            this.set_env_fall(env_id, cur.fall_ms * factor);
                        }
                    }
                    CurveGesture::Reset => {
                        this.set_env_gain(env_id, 1.0);
                    }
                    CurveGesture::Commit => {}
                }
                cx.notify();
            }));

        interactive_curve_box(
            gpui::ElementId::from(("hay-env-scope", env_id.0 as usize)),
            ds,
            model,
            on_gesture,
        )
    }
}

pub(super) fn gain_to_fraction(gain: f32) -> f32 {
    ((gain.clamp(EnvFollowerSpec::MIN_GAIN, EnvFollowerSpec::MAX_GAIN) - EnvFollowerSpec::MIN_GAIN)
        / (EnvFollowerSpec::MAX_GAIN - EnvFollowerSpec::MIN_GAIN))
        .clamp(0.0, 1.0)
}

pub(super) fn fraction_to_gain(frac: f32) -> f32 {
    EnvFollowerSpec::MIN_GAIN
        + frac.clamp(0.0, 1.0) * (EnvFollowerSpec::MAX_GAIN - EnvFollowerSpec::MIN_GAIN)
}

pub(super) fn log_to_fraction(val: f32, min_val: f32, max_val: f32) -> f32 {
    let lo = min_val.ln();
    let hi = max_val.ln();
    ((val.clamp(min_val, max_val).ln() - lo) / (hi - lo)).clamp(0.0, 1.0)
}

pub(super) fn fraction_to_log(frac: f32, min_val: f32, max_val: f32) -> f32 {
    let lo = min_val.ln();
    let hi = max_val.ln();
    (lo + frac.clamp(0.0, 1.0) * (hi - lo)).exp()
}

pub(super) fn format_ms(ms: f32) -> String {
    if ms >= 100.0 {
        format!("{ms:.0} ms")
    } else if ms >= 10.0 {
        format!("{ms:.1} ms")
    } else {
        format!("{ms:.2} ms")
    }
}
