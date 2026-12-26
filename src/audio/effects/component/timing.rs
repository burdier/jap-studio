//! Inspect graph targets ahead of publication. No graph walk in the sample loop.
use super::*;
use elevate::{
    primitives::{compressor, echo, limiter, reverb},
    scripting::audio_components::{AudioControl, NativeKind},
};

fn changes_latency(desc: &AudioComponent, c: &AudioControl) -> bool {
    c.targets.iter().any(|&(node, id)| {
        matches!(
            (desc.nodes[node].kind, id),
            (NativeKind::Limiter, limiter::LOOKAHEAD)
                | (NativeKind::Compressor, compressor::LOOKAHEAD)
                | (NativeKind::LabDrive, ParameterId(24))
        )
    })
}

impl ComponentEffect {
    pub(super) fn fixed_controls(desc: &AudioComponent) -> Vec<bool> {
        desc.controls
            .iter()
            .map(|c| c.sound_switch() || changes_latency(desc, c))
            .collect()
    }

    pub(crate) fn latency_control(&self, id: u32) -> bool {
        self.descriptor
            .controls
            .iter()
            .any(|c| c.id == id && changes_latency(&self.descriptor, c))
    }

    pub(super) fn node_parameter(&self, node: usize, pid: ParameterId) -> f32 {
        if let Some(control) = self
            .descriptor
            .controls
            .iter()
            .find(|c| c.targets.contains(&(node, pid)))
            && let Some((_, value)) = self.controls.iter().find(|(id, _)| id.0 == control.id)
        {
            return f32::from_bits(value.load(Ordering::Acquire));
        }
        self.descriptor.nodes[node]
            .values
            .get(pid.0 as usize)
            .copied()
            .unwrap_or(0.)
    }

    /// Reserve a finite drain for full-length prints. Preserve older project bounds.
    /// A held capture or an extreme feedback setting still needs a chosen end.
    pub(in crate::audio::effects) fn hay_tail(&self, rate: u32, bpm: f64) -> u64 {
        let v3 = self
            .descriptor
            .controls
            .iter()
            .zip(&self.controls)
            .any(|(c, (_, value))| {
                c.sound_switch() && f32::from_bits(value.load(Ordering::Acquire)) >= 2.
            });
        if !v3 {
            return 0;
        }
        let mut seconds = 0.;
        for (i, node) in self.descriptor.nodes.iter().enumerate() {
            let p = |id| self.node_parameter(i, id);
            seconds += match node.kind {
                NativeKind::Echo if p(echo::MIX) > 0. => {
                    let ms = if p(echo::SYNC) >= 0.5 {
                        echo::division_ms(p(echo::DIV_L) as u8, bpm)
                            .max(echo::division_ms(p(echo::DIV_R) as u8, bpm))
                    } else {
                        p(echo::TIME_L).max(p(echo::TIME_R))
                    };
                    let gain = (p(echo::FEEDBACK) * 0.01).clamp(0., 0.95);
                    // Keep the first echo and subsequent taps down to -72 dB.
                    let repeats = if gain > 0. {
                        1. + (-3.6 / gain.log10()).floor()
                    } else {
                        1.
                    };
                    (ms + 0.045 * p(echo::WOBBLE)) * 0.001 * repeats + 0.025
                }
                NativeKind::Reverb if p(reverb::MIX_PCT) > 0. => {
                    let (pre, decay) = if p(reverb::SYNC) >= 0.5 {
                        (
                            reverb::predelay_sync_ms(p(reverb::PRE_DIV) as u8, bpm),
                            reverb::decay_sync_s(p(reverb::DECAY_DIV) as u8, bpm),
                        )
                    } else {
                        (p(reverb::PREDELAY_MS), p(reverb::DECAY_S))
                    };
                    pre * 0.001 + 0.1 + 1.2 * decay
                }
                NativeKind::Granular if p(ParameterId(5)) > 0. => {
                    let get = |id| p(ParameterId(id));
                    let speed = 2f32.powf(
                        (get(2) + if get(10) == 1. { get(7).max(0.) } else { 0. }).max(0.) / 12.,
                    );
                    0.001 * (get(0) * (1. + speed) + get(3) + get(9)) + 0.01
                }
                _ => 0.,
            };
        }
        (f64::from(seconds.min(120.)) * f64::from(rate)).ceil() as u64
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use elevate::scripting::audio_components::parse;
    fn prepared(src: &str) -> Arc<ComponentEffect> {
        ComponentEffect::prepare(Arc::new(parse(src).unwrap()), 48000).unwrap()
    }

    #[test]
    fn only_latency_controls_require_republishing_the_graph() {
        let fx = prepared(include_str!(
            "../../../../assets/scripts/components/audio/compressor.lua"
        ));
        let lookahead = fx
            .descriptor
            .controls
            .iter()
            .find(|c| c.key == "lookahead")
            .unwrap();
        assert!(fx.latency_control(lookahead.id));
        assert!(!fx.latency_control(0));
        fx.set(lookahead.id, 10.).unwrap();
        assert_eq!(fx.latency_samples(), 480);
        let limiter = prepared(include_str!(
            "../../../../assets/scripts/components/audio/limiter.lua"
        ));
        assert!(limiter.latency_control(3));
        assert!(!limiter.latency_control(4));
    }

    #[test]
    fn echo_drain_tracks_tempo_feedback_and_mix_only_on_v3() {
        let fx = prepared(include_str!(
            "../../../../assets/scripts/components/audio/echo.lua"
        ));
        for (id, value) in [(9, 1.), (10, 8.), (11, 8.), (3, 0.), (63, 1.)] {
            fx.set(id, value).unwrap();
        }
        assert_eq!(fx.hay_tail(48000, 100.), 0);
        fx.set(63, 2.).unwrap();
        assert!((115200..120000).contains(&fx.hay_tail(48000, 100.)));
        assert!(fx.hay_tail(48000, 60.) > 192000);
        fx.set(3, 50.).unwrap();
        assert!(fx.hay_tail(48000, 100.) >= 115200 * 10);
        fx.set(8, 0.).unwrap();
        assert_eq!(fx.hay_tail(48000, 100.), 0);
    }
}
