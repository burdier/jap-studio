//! Threshold-independent stereo Transient Shaper (SPL Transient Designer / Ableton style).
//! Differential dual-envelope detectors (Attack / Sustain), detector HPF, and Soft Clip.
//! Zero RT allocations; deterministic in live Play and offline Export.
use super::{
    ParameterId, ParameterSpec, Primitive, PrimitiveError, PrimitiveInfo, ProcessSpec,
    SignalProperty, StereoFrame,
};

pub const ATTACK: ParameterId = ParameterId(0);
pub const SUSTAIN: ParameterId = ParameterId(1);
pub const SPEED: ParameterId = ParameterId(2);
pub const SC_HP: ParameterId = ParameterId(3);
pub const OUTPUT: ParameterId = ParameterId(4);
pub const MIX: ParameterId = ParameterId(5);
pub const CLIP: ParameterId = ParameterId(6);

const PARAMETERS: [ParameterSpec; 7] = [
    ParameterSpec {
        id: ATTACK,
        key: "attack",
        name: "Attack",
        unit: "%",
        min: -100.0,
        max: 100.0,
        default: 0.0,
    },
    ParameterSpec {
        id: SUSTAIN,
        key: "sustain",
        name: "Sustain",
        unit: "%",
        min: -100.0,
        max: 100.0,
        default: 0.0,
    },
    ParameterSpec {
        id: SPEED,
        key: "speed",
        name: "Speed",
        unit: "%",
        min: 0.0,
        max: 100.0,
        default: 50.0,
    },
    ParameterSpec {
        id: SC_HP,
        key: "sc_hp",
        name: "Detector HP",
        unit: "Hz",
        min: 20.0,
        max: 2000.0,
        default: 20.0,
    },
    ParameterSpec {
        id: OUTPUT,
        key: "output",
        name: "Output",
        unit: "dB",
        min: -18.0,
        max: 18.0,
        default: 0.0,
    },
    ParameterSpec {
        id: MIX,
        key: "mix",
        name: "Dry/Wet",
        unit: "%",
        min: 0.0,
        max: 100.0,
        default: 100.0,
    },
    ParameterSpec {
        id: CLIP,
        key: "clip",
        name: "Soft Clip",
        unit: "mode",
        min: 0.0,
        max: 1.0,
        default: 1.0,
    },
];

static INFO: PrimitiveInfo = PrimitiveInfo {
    id: "elevate.dynamics.transient_shaper",
    name: "Transient Shaper",
    properties: &[SignalProperty::Amplitude],
    parameters: &PARAMETERS,
};

const FLOOR_LIN: f32 = 2.511_886_4e-4; // -72 dBFS
const MAX_SHAPE_DB: f32 = 18.0;

#[inline]
fn soft_clip_sample(x: f32) -> f32 {
    const KNEE: f32 = 0.85;
    let ax = x.abs();
    if ax <= KNEE {
        x
    } else {
        let excess = (ax - KNEE) / (1.0 - KNEE);
        x.signum() * (KNEE + (1.0 - KNEE) * excess.tanh())
    }
}

#[derive(Clone, Copy, PartialEq)]
pub struct TransientShaper {
    sample_rate: f32,
    attack_pct: f32,
    sustain_pct: f32,
    speed_pct: f32,
    sc_hp_hz: f32,
    output_db: f32,
    mix_pct: f32,
    soft_clip: bool,
    v2: bool,
    v3: bool,
    bypassed: bool,
    // Linear-domain envelopes (zero zero-crossing ripple, zero RT allocations).
    env_fast: f32,
    env_med: f32,
    env_slow: f32,
    smooth_gain_db: f32,
    hp_prev_in: [f32; 2],
    hp_prev_out: [f32; 2],
    last_shape_db: f32,
}

impl TransientShaper {
    pub const INFO: &'static PrimitiveInfo = &INFO;

    pub fn new(spec: ProcessSpec) -> Self {
        Self {
            sample_rate: spec.sample_rate().max(8_000.0) as f32,
            attack_pct: 0.0,
            sustain_pct: 0.0,
            speed_pct: 50.0,
            sc_hp_hz: 20.0,
            output_db: 0.0,
            mix_pct: 100.0,
            soft_clip: true,
            v2: false,
            v3: false,
            bypassed: false,
            env_fast: FLOOR_LIN,
            env_med: FLOOR_LIN,
            env_slow: FLOOR_LIN,
            smooth_gain_db: 0.0,
            hp_prev_in: [0.0; 2],
            hp_prev_out: [0.0; 2],
            last_shape_db: 0.0,
        }
    }

    fn run_block(&mut self, frames: &mut [StereoFrame], sidechain: Option<&[StereoFrame]>) {
        if self.bypassed || frames.is_empty() {
            self.last_shape_db = 0.0;
            return;
        }
        let sr = self.sample_rate.max(8_000.0);
        // Speed 0% = fast/tight (hats/perc), 50% = balanced, 100% = wide/fat (drum bus).
        let span = 0.45 + 1.15 * (self.speed_pct / 100.0).clamp(0.0, 1.0);
        // Fast envelope: tracks initial impact and hit decay.
        let fast_atk = (-1.0 / (0.00035 * span * sr)).exp();
        let fast_rel = (-1.0 / (0.028 * span * sr)).exp();
        // Medium envelope: slow attack (lags behind the transient) → fast/med isolates the attack.
        let med_atk = (-1.0 / (0.018 * span * sr)).exp();
        let med_rel = (-1.0 / (0.045 * span * sr)).exp();
        // Slow envelope: fast attack (captures peak) + long release → slow/fast isolates the tail.
        let slow_atk = fast_atk;
        let slow_rel = (-1.0 / (0.340 * span * sr)).exp();
        let gain_smooth = (-1.0 / (0.0008 * sr)).exp();

        let atk_scale = (self.attack_pct / 100.0).clamp(-1.0, 1.0) * MAX_SHAPE_DB;
        let sus_scale = (self.sustain_pct / 100.0).clamp(-1.0, 1.0) * MAX_SHAPE_DB;
        let out_lin = 10.0_f32.powf(self.output_db / 20.0);
        let wet = (self.mix_pct / 100.0).clamp(0.0, 1.0);
        let dry = 1.0 - wet;

        let use_hp = self.sc_hp_hz > 22.0;
        let hp_alpha = if use_hp {
            let rc = 1.0 / (std::f32::consts::TAU * self.sc_hp_hz);
            let dt = 1.0 / sr;
            rc / (rc + dt)
        } else {
            0.0
        };

        let mut peak_shape_db = 0.0_f32;
        for (i, frame) in frames.iter_mut().enumerate() {
            let src = sidechain
                .and_then(|sc| sc.get(i).copied())
                .unwrap_or(*frame);
            let mut det_l = src[0];
            let mut det_r = src[1];
            if use_hp {
                let out_l = hp_alpha * (self.hp_prev_out[0] + det_l - self.hp_prev_in[0]);
                let out_r = hp_alpha * (self.hp_prev_out[1] + det_r - self.hp_prev_in[1]);
                self.hp_prev_in = [det_l, det_r];
                self.hp_prev_out = [out_l, out_r];
                det_l = out_l;
                det_r = out_r;
            }
            let level = det_l.abs().max(det_r.abs()).max(FLOOR_LIN);

            let c_fast = if level > self.env_fast {
                fast_atk
            } else {
                fast_rel
            };
            let c_med = if level > self.env_med {
                med_atk
            } else {
                med_rel
            };
            let c_slow = if level > self.env_slow {
                slow_atk
            } else {
                slow_rel
            };

            self.env_fast = level + (self.env_fast - level) * c_fast;
            // V3 tracks a slower copy of the SAME rectified envelope. Two
            // independent attack/release followers have different DC bias on
            // sustained tones, causing the Attack knob to act like gain.
            self.env_med = if self.v3 {
                self.env_fast + (self.env_med - self.env_fast) * med_atk
            } else {
                level + (self.env_med - level) * c_med
            };
            self.env_slow = level + (self.env_slow - level) * c_slow;

            // Differential detectors in dB (independent of absolute track level):
            // - Attack: fast > med during the first milliseconds of impact.
            // - Sustain: slow > fast during the tail/body after the hit.
            let atk_db_diff = if self.env_fast > self.env_med {
                20.0 * (self.env_fast / self.env_med.max(FLOOR_LIN)).log10()
            } else {
                0.0
            };
            // Leave a dead band for the residual ripple of a held bass note.
            let onset = if self.v3 {
                atk_db_diff - 1.75
            } else {
                atk_db_diff
            };
            let raw_atk = onset.clamp(0.0, 24.0) / 8.0;
            let atk_amt = (raw_atk / (1.0 + 0.35 * raw_atk)).clamp(0.0, 1.0);

            let sus_db_diff = if self.env_slow > self.env_fast {
                20.0 * (self.env_slow / self.env_fast.max(FLOOR_LIN)).log10()
            } else {
                0.0
            };
            let raw_sus = sus_db_diff.clamp(0.0, 24.0) / 7.5;
            // Soft gate near the noise floor (-64 dBFS) to avoid boosting hiss during silence.
            let active_gate = ((self.env_fast - FLOOR_LIN) / (FLOOR_LIN * 6.0)).clamp(0.0, 1.0);
            let sus_amt = (raw_sus / (1.0 + 0.35 * raw_sus)).clamp(0.0, 1.0) * active_gate;

            let target_db = (atk_scale * atk_amt + sus_scale * sus_amt).clamp(-24.0, 24.0);
            self.smooth_gain_db = target_db + (self.smooth_gain_db - target_db) * gain_smooth;
            if self.smooth_gain_db.abs() > peak_shape_db.abs() {
                peak_shape_db = self.smooth_gain_db;
            }

            let shape_lin = 10.0_f32.powf(self.smooth_gain_db / 20.0) * out_lin;
            let mut l = frame[0] * (dry + wet * shape_lin);
            let mut r = frame[1] * (dry + wet * shape_lin);
            if self.soft_clip && self.v2 {
                // Protect the processed branch only. Dry at 0% must null.
                l = frame[0] * dry + wet * soft_clip_sample(frame[0] * shape_lin);
                r = frame[1] * dry + wet * soft_clip_sample(frame[1] * shape_lin);
            } else if self.soft_clip {
                l = soft_clip_sample(l);
                r = soft_clip_sample(r);
            }
            frame[0] = l;
            frame[1] = r;
        }
        self.last_shape_db = peak_shape_db;
    }
}

impl Primitive for TransientShaper {
    fn set_v2(&mut self, active: bool) {
        self.v2 = active;
    }
    fn set_v3(&mut self, active: bool) {
        self.v3 = active;
    }
    fn info(&self) -> &'static PrimitiveInfo {
        Self::INFO
    }

    fn parameter(&self, parameter: ParameterId) -> Result<f32, PrimitiveError> {
        Ok(match parameter {
            ATTACK => self.attack_pct,
            SUSTAIN => self.sustain_pct,
            SPEED => self.speed_pct,
            SC_HP => self.sc_hp_hz,
            OUTPUT => self.output_db,
            MIX => self.mix_pct,
            CLIP => {
                if self.soft_clip {
                    1.0
                } else {
                    0.0
                }
            }
            _ => return Err(PrimitiveError::UnknownParameter(parameter)),
        })
    }

    fn set_parameter(&mut self, parameter: ParameterId, value: f32) -> Result<(), PrimitiveError> {
        let spec = PARAMETERS
            .iter()
            .find(|p| p.id == parameter)
            .ok_or(PrimitiveError::UnknownParameter(parameter))?;
        spec.validate(value)?;
        match parameter {
            ATTACK => self.attack_pct = value,
            SUSTAIN => self.sustain_pct = value,
            SPEED => self.speed_pct = value,
            SC_HP => self.sc_hp_hz = value,
            OUTPUT => self.output_db = value,
            MIX => self.mix_pct = value,
            CLIP => self.soft_clip = value.round() >= 1.0,
            _ => unreachable!(),
        }
        Ok(())
    }

    fn prepare(&mut self, specification: ProcessSpec) {
        self.sample_rate = specification.sample_rate().max(8_000.0) as f32;
        self.reset();
    }

    fn process_silence(&mut self, _frames: usize) -> bool {
        super::silent_fixed_point(self)
    }

    fn process(&mut self, frames: &mut [StereoFrame]) {
        self.run_block(frames, None);
    }

    fn process_sidechain(&mut self, frames: &mut [StereoFrame], sidechain: Option<&[StereoFrame]>) {
        self.run_block(frames, sidechain);
    }

    fn gain_reduction_db(&self) -> f32 {
        self.last_shape_db
    }

    fn reset(&mut self) {
        self.env_fast = FLOOR_LIN;
        self.env_med = FLOOR_LIN;
        self.env_slow = FLOOR_LIN;
        self.smooth_gain_db = 0.0;
        self.hp_prev_in = [0.0; 2];
        self.hp_prev_out = [0.0; 2];
        self.last_shape_db = 0.0;
    }

    fn is_bypassed(&self) -> bool {
        self.bypassed
    }

    fn set_bypassed(&mut self, bypassed: bool) {
        self.bypassed = bypassed;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn v3_attack_emphasises_onsets_instead_of_raising_the_sustain() {
        for hz in [30., 60., 1000., 6000.] {
            for speed in [0., 50., 100.] {
                let mut fx = TransientShaper::new(ProcessSpec::new(48_000.).unwrap());
                fx.set_v2(true);
                fx.set_v3(true);
                fx.set_parameter(ATTACK, 50.).unwrap();
                fx.set_parameter(SPEED, speed).unwrap();
                let dry: Vec<_> = (0..24_000)
                    .map(|i| [(std::f32::consts::TAU * hz * i as f32 / 48_000.).sin() * 0.1; 2])
                    .collect();
                let mut wet = dry.clone();
                fx.process(&mut wet);
                let attack = 20. * (rms(&wet[..480]) / rms(&dry[..480])).log10();
                let body = 20. * (rms(&wet[14400..]) / rms(&dry[14400..])).log10();
                assert!(attack > 4.0, "{hz} Hz speed {speed} attack {attack} dB");
                assert!(body.abs() < 0.1, "{hz} Hz speed {speed} body {body} dB");
            }
        }
    }

    fn synthetic_drum_hit(sr: usize) -> Vec<StereoFrame> {
        // Short silence (20 ms) + percussive hit with sharp attack and exponential tail (220 ms).
        let silence = sr / 50;
        let body = sr / 4;
        let mut out = vec![[0.0, 0.0]; silence + body];
        for i in 0..body {
            let t = i as f32 / sr as f32;
            let env = (-t * 16.0).exp();
            let tone = (std::f32::consts::TAU * 180.0 * t).sin();
            let s = 0.35 * env * tone;
            out[silence + i] = [s, s];
        }
        out
    }

    fn rms(slice: &[StereoFrame]) -> f32 {
        let sum: f32 = slice.iter().map(|f| f[0] * f[0]).sum();
        (sum / slice.len().max(1) as f32).sqrt()
    }

    #[test]
    fn attack_boost_amplifies_transient_and_sustain_cut_tightens_tail() {
        let sr = 48_000usize;
        let spec = ProcessSpec::new(sr as f64).unwrap();
        let dry = synthetic_drum_hit(sr);
        let hit_start = sr / 50;
        let atk_window = hit_start..(hit_start + sr / 100); // first 10 ms
        let tail_window = (hit_start + sr / 20)..(hit_start + sr / 6); // 50..166 ms

        let dry_atk = rms(&dry[atk_window.clone()]);
        let dry_tail = rms(&dry[tail_window.clone()]);

        // +80% Attack should add initial punch.
        let mut punch = TransientShaper::new(spec);
        punch.set_parameter(ATTACK, 80.0).unwrap();
        punch.set_parameter(CLIP, 0.0).unwrap();
        let mut boosted = dry.clone();
        punch.process(&mut boosted);
        assert!(
            rms(&boosted[atk_window.clone()]) > dry_atk * 1.35,
            "Attack +80% should boost the initial transient"
        );

        // -80% Sustain should tighten the tail without killing the initial hit.
        let mut tight = TransientShaper::new(spec);
        tight.set_parameter(SUSTAIN, -80.0).unwrap();
        let mut tightened = dry.clone();
        tight.process(&mut tightened);
        assert!(
            rms(&tightened[tail_window]) < dry_tail * 0.72,
            "Sustain -80% should shorten the tail"
        );
        assert!(
            rms(&tightened[atk_window]) > dry_atk * 0.90,
            "Sustain -80% should not attenuate the initial attack"
        );
    }

    #[test]
    fn soft_clip_prevents_digital_overs_and_is_partition_invariant() {
        let spec = ProcessSpec::new(48_000.0).unwrap();
        let mut a = TransientShaper::new(spec);
        let mut b = TransientShaper::new(spec);
        for s in [&mut a, &mut b] {
            s.set_parameter(ATTACK, 100.0).unwrap();
            s.set_parameter(OUTPUT, 12.0).unwrap();
            s.set_parameter(CLIP, 1.0).unwrap();
        }
        let mut whole = synthetic_drum_hit(48_000);
        let mut split = whole.clone();
        a.process(&mut whole);
        for chunk in split.chunks_mut(73) {
            b.process(chunk);
        }
        assert_eq!(whole, split);
        assert!(
            whole
                .iter()
                .flatten()
                .all(|&v| v.is_finite() && v.abs() <= 1.0)
        );
    }
}
