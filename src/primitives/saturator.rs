//! Stereo Saturator / Clipper with 2x oversampling, 5 modes, asymmetric Bias, Tone, and DC Blocker.
//! Zero RT allocations; deterministic in live Play and offline Export.
use super::{
    ParameterId, ParameterSpec, Primitive, PrimitiveError, PrimitiveInfo, ProcessSpec,
    SignalProperty, StereoFrame,
};

pub const DRIVE: ParameterId = ParameterId(0);
pub const BIAS: ParameterId = ParameterId(1);
pub const TONE: ParameterId = ParameterId(2);
pub const OUTPUT: ParameterId = ParameterId(3);
pub const MIX: ParameterId = ParameterId(4);
pub const MODE: ParameterId = ParameterId(5);
pub const OVERSAMPLE: ParameterId = ParameterId(6);

pub const MODE_SOFT_SINE: u8 = 0;
pub const MODE_WARM_TAPE: u8 = 1;
pub const MODE_HARD_CLIP: u8 = 2;
pub const MODE_WAVEFOLD: u8 = 3;
pub const MODE_BITCRUSH: u8 = 4;

const PARAMETERS: [ParameterSpec; 7] = [
    ParameterSpec {
        id: DRIVE,
        key: "drive",
        name: "Drive",
        unit: "dB",
        min: 0.0,
        max: 36.0,
        default: 6.0,
    },
    ParameterSpec {
        id: BIAS,
        key: "bias",
        name: "Bias",
        unit: "%",
        min: -100.0,
        max: 100.0,
        default: 0.0,
    },
    ParameterSpec {
        id: TONE,
        key: "tone",
        name: "Tone",
        unit: "%",
        min: -100.0,
        max: 100.0,
        default: 0.0,
    },
    ParameterSpec {
        id: OUTPUT,
        key: "output",
        name: "Output",
        unit: "dB",
        min: -24.0,
        max: 12.0,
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
        id: MODE,
        key: "mode",
        name: "Mode",
        unit: "type",
        min: 0.0,
        max: 4.0,
        default: 0.0,
    },
    ParameterSpec {
        id: OVERSAMPLE,
        key: "oversample",
        name: "Oversampling",
        unit: "mode",
        min: 0.0,
        max: 1.0,
        default: 1.0,
    },
];

static INFO: PrimitiveInfo = PrimitiveInfo {
    id: "elevate.saturation.saturator",
    name: "Saturator",
    properties: &[SignalProperty::Timbre, SignalProperty::Amplitude],
    parameters: &PARAMETERS,
};

/// Pure transfer evaluator (shared by the DSP engine and the visual curve in GPUI).
#[inline]
pub fn shape_sample(x: f32, mode: u8, bias: f32) -> f32 {
    let biased = x + bias * 0.45;
    match mode {
        MODE_SOFT_SINE => {
            // Smooth sinusoidal saturation with continuous transition toward the ±1.0 ceiling.
            let ax = biased.abs();
            if ax < 1.5 {
                (biased * (std::f32::consts::FRAC_PI_2 / 1.5)).sin()
            } else {
                biased.signum() * (1.0 - 0.04 * (-(ax - 1.5)).exp())
            }
        }
        MODE_WARM_TAPE => {
            // Asymmetric tape/tube-style curve (more compression on the positive half-cycle).
            let asym = if biased >= 0.0 {
                (biased * 1.15).tanh()
            } else {
                (biased * 0.85).tanh() * 1.06
            };
            asym.clamp(-1.05, 1.05)
        }
        MODE_HARD_CLIP => {
            // Musical hard clip with a micro-knee in 0.92..1.0 for club punch without clicks.
            const KNEE: f32 = 0.92;
            let ax = biased.abs();
            if ax <= KNEE {
                biased
            } else {
                let over = (ax - KNEE) / (1.0 - KNEE);
                biased.signum() * (KNEE + (1.0 - KNEE) * over.tanh())
            }
        }
        MODE_WAVEFOLD => {
            // Buchla/Serum-style wavefolder: smoothly folds the waveform into metallic harmonics.
            let folded = (biased * std::f32::consts::FRAC_PI_2).sin();
            (folded * 0.82 + (biased * 0.4).tanh() * 0.25).clamp(-1.05, 1.05)
        }
        MODE_BITCRUSH => {
            // Smooth amplitude quantization (drive controls step aggressiveness).
            let levels = (16.0 - (bias.abs() * 10.0)).clamp(3.0, 24.0);
            let clipped = biased.clamp(-1.0, 1.0);
            (clipped * levels).round() / levels
        }
        _ => biased.tanh(),
    }
}

/// V2 removes the operating-point offset before oversampling filters. In
/// particular a biased insert on silence must never generate a DC transient.
fn shape_v2(x: f32, mode: u8, bias: f32) -> f32 {
    let law = |v: f32| {
        if mode == MODE_SOFT_SINE {
            // At 1.5 the original curve jumped from 1 to .96.
            ((v + bias * 0.45).clamp(-1.5, 1.5) * (std::f32::consts::FRAC_PI_2 / 1.5)).sin()
        } else {
            shape_sample(v, mode, bias)
        }
    };
    law(x) - if bias == 0. { 0. } else { law(0.) }
}

// Offset the first 9 dB of drive on the wet path. Higher drive still
// gives a useful output level on very quiet sources.
fn drive_trim(linear: f32) -> f32 {
    linear.recip().max(0.3548134)
}

pub fn transfer_v2(x: f32, drive_db: f32, bias_pct: f32, mode: u8) -> f32 {
    let drive = 10f32.powf(drive_db / 20.);
    (shape_v2(x * drive, mode, bias_pct * 0.01) * drive_trim(drive)).clamp(-1., 1.)
}

/// Static transfer curve Input [-1..1] → Output [-1..1] for visualization.
pub fn transfer_curve(x: f32, drive_db: f32, bias_pct: f32, mode: u8) -> f32 {
    let drive_lin = 10.0_f32.powf(drive_db.clamp(0.0, 36.0) / 20.0);
    let bias = (bias_pct / 100.0).clamp(-1.0, 1.0);
    let dc_ref = shape_sample(0.0, mode, bias);
    (shape_sample(x * drive_lin, mode, bias) - dc_ref).clamp(-1.0, 1.0)
}

#[derive(Clone, Copy, Default, PartialEq)]
struct BiquadState {
    z1: f32,
    z2: f32,
}

impl BiquadState {
    #[inline]
    fn process(&mut self, x: f32, b0: f32, b1: f32, b2: f32, a1: f32, a2: f32) -> f32 {
        let y = b0 * x + self.z1;
        self.z1 = b1 * x - a1 * y + self.z2;
        self.z2 = b2 * x - a2 * y;
        if self.z1.abs() < 1e-24 {
            self.z1 = 0.0;
        }
        if self.z2.abs() < 1e-24 {
            self.z2 = 0.0;
        }
        y
    }
}

/// 2nd-order Butterworth LPF coefficients for anti-aliasing at Nyquist/2 (fc = 0.42 * sr_base).
fn butterworth_lpf_2x() -> (f32, f32, f32, f32, f32) {
    // Normalized frequency at 2x rate: fc / (2 * sr) = 0.42 / 2 = 0.21
    let w0 = std::f32::consts::TAU * 0.21;
    let cos_w0 = w0.cos();
    let alpha = w0.sin() / std::f32::consts::SQRT_2;
    let inv_a0 = 1.0 / (1.0 + alpha);
    let b0 = ((1.0 - cos_w0) * 0.5) * inv_a0;
    let b1 = (1.0 - cos_w0) * inv_a0;
    let b2 = b0;
    let a1 = (-2.0 * cos_w0) * inv_a0;
    let a2 = (1.0 - alpha) * inv_a0;
    (b0, b1, b2, a1, a2)
}

#[derive(Clone, Copy, PartialEq)]
pub struct Saturator {
    sample_rate: f32,
    drive_db: f32,
    bias_pct: f32,
    tone_pct: f32,
    output_db: f32,
    mix_pct: f32,
    mode: u8,
    oversample: bool,
    v2: bool,
    v3: bool,
    bypassed: bool,
    // DSP state (zero RT allocations)
    smooth_drive: f32,
    smooth_out: f32,
    smooth_bias: f32,
    smooth_wet: f32,
    reference_peak: [f32; 2],
    prev_in: [f32; 2],
    aa_up: [BiquadState; 2],
    aa_down1: [BiquadState; 2],
    aa_down2: [BiquadState; 2],
    dc_x1: [f32; 2],
    dc_y1: [f32; 2],
    tone_lp: [f32; 2],
    crush_hold: [f32; 2],
    crush_phase: f32,
    last_drive_activity: f32,
}

impl Saturator {
    pub const INFO: &'static PrimitiveInfo = &INFO;

    pub fn new(spec: ProcessSpec) -> Self {
        let drive_lin = 10.0_f32.powf(6.0 / 20.0);
        Self {
            sample_rate: spec.sample_rate().max(8_000.0) as f32,
            drive_db: 6.0,
            bias_pct: 0.0,
            tone_pct: 0.0,
            output_db: 0.0,
            mix_pct: 100.0,
            mode: MODE_SOFT_SINE,
            oversample: true,
            v2: false,
            v3: false,
            bypassed: false,
            smooth_drive: drive_lin,
            smooth_out: 1.0,
            smooth_bias: 0.0,
            smooth_wet: 1.0,
            reference_peak: [0.; 2],
            prev_in: [0.0; 2],
            aa_up: [BiquadState::default(); 2],
            aa_down1: [BiquadState::default(); 2],
            aa_down2: [BiquadState::default(); 2],
            dc_x1: [0.0; 2],
            dc_y1: [0.0; 2],
            tone_lp: [0.0; 2],
            crush_hold: [0.0; 2],
            crush_phase: 0.0,
            last_drive_activity: 0.0,
        }
    }

    fn run_block(&mut self, frames: &mut [StereoFrame]) {
        if self.bypassed || frames.is_empty() {
            self.last_drive_activity = 0.0;
            return;
        }
        let sr = self.sample_rate.max(8_000.0);
        let target_drive = 10.0_f32.powf(self.drive_db / 20.0);
        let target_out = 10.0_f32.powf(self.output_db / 20.0);
        let target_bias = (self.bias_pct / 100.0).clamp(-1.0, 1.0);
        let target_wet = (self.mix_pct / 100.0).clamp(0.0, 1.0);
        let tone = (self.tone_pct / 100.0).clamp(-1.0, 1.0);
        let smooth = (-1.0 / (0.004 * sr)).exp();

        // DC blocker filter at ~10 Hz (removes any DC offset from asymmetric distortion).
        let dc_r = 1.0 - (std::f32::consts::TAU * 10.0 / sr).min(0.15);
        // 1-pole tilt filter at 1.6 kHz for the Tone control (-100% warm/dark, +100% bright).
        let tone_a = (-std::f32::consts::TAU * 1_600.0 / sr).exp();
        let (b0, b1, b2, a1, a2) = butterworth_lpf_2x();
        let transfer = if self.v2 { shape_v2 } else { shape_sample };
        let use_os = self.oversample && self.mode != MODE_BITCRUSH;
        // In Bitcrush mode, drive also lowers the effective sample rate (from 1x down to ~16x).
        let crush_step = if self.mode == MODE_BITCRUSH {
            1.0 / (1.0 + (self.drive_db / 36.0).powi(2) * 14.0)
        } else {
            1.0
        };

        let reference_release = (-1. / (0.040 * sr)).exp();
        let mut peak_activity = 0.0_f32;
        for frame in frames.iter_mut() {
            self.smooth_drive = target_drive + (self.smooth_drive - target_drive) * smooth;
            self.smooth_out = target_out + (self.smooth_out - target_out) * smooth;
            self.smooth_bias = target_bias + (self.smooth_bias - target_bias) * smooth;
            self.smooth_wet = target_wet + (self.smooth_wet - target_wet) * smooth;
            let wet = self.smooth_wet;
            let dry = 1.0 - wet;

            if self.mode == MODE_BITCRUSH {
                self.crush_phase += crush_step;
                if self.crush_phase >= 1.0 {
                    self.crush_phase -= 1.0;
                    self.crush_hold = *frame;
                }
            }

            let output = if self.v2 {
                self.smooth_out * drive_trim(self.smooth_drive)
            } else {
                self.smooth_out
            };
            let mut wet_pair = [0.0_f32; 2];
            for ch in 0..2 {
                let raw = if self.mode == MODE_BITCRUSH {
                    self.crush_hold[ch]
                } else {
                    frame[ch]
                };
                let mut activity = None;
                let shaped = if use_os {
                    // 2x interpolation + anti-aliasing filter + nonlinearity + 4th-order LPF + 2x decimation.
                    let mid = 0.5 * (self.prev_in[ch] + raw);
                    self.prev_in[ch] = raw;
                    let u0 = self.aa_up[ch].process(mid, b0, b1, b2, a1, a2);
                    let u1 = self.aa_up[ch].process(raw, b0, b1, b2, a1, a2);
                    let s0 = transfer(u0 * self.smooth_drive, self.mode, self.smooth_bias);
                    let s1 = transfer(u1 * self.smooth_drive, self.mode, self.smooth_bias);
                    // Keep the linear component on a zero-latency path. Filter
                    // only its nonlinear residual. Limit the reference slope
                    // as the input crosses the knee, otherwise a heavily
                    // driven HF peak could pass unattenuated around the clipper.
                    let mut reference_gain = 0.;
                    let (s0, s1) = if self.v3 {
                        let peak = (self.reference_peak[ch] * reference_release).max(raw.abs());
                        // Below this level even +36 dB cannot reach the
                        // smallest reference ceiling. Allow idle suspension.
                        self.reference_peak[ch] = if peak < 0.002 { 0. } else { peak };
                        let ceiling = match self.mode {
                            // First-harmonic amplitude of a fully clipped sine.
                            MODE_HARD_CLIP => 4. / std::f32::consts::PI,
                            MODE_WAVEFOLD => 0.60,
                            _ => 0.80,
                        } - self.smooth_bias.abs() * 0.45;
                        reference_gain = self.smooth_drive.min(ceiling / peak.max(1e-12));
                        // Compare at the same instant and rate. Comparing
                        // raw input to a delayed output meters phase as drive.
                        activity = Some(((u1 * self.smooth_drive).abs(), s1.abs()));
                        (s0 - reference_gain * u0, s1 - reference_gain * u1)
                    } else {
                        (s0, s1)
                    };
                    let d0 = self.aa_down1[ch].process(s0, b0, b1, b2, a1, a2);
                    let _ = self.aa_down2[ch].process(d0, b0, b1, b2, a1, a2);
                    let d1 = self.aa_down1[ch].process(s1, b0, b1, b2, a1, a2);
                    let filtered = self.aa_down2[ch].process(d1, b0, b1, b2, a1, a2);
                    if self.v3 {
                        filtered + reference_gain * raw
                    } else {
                        filtered
                    }
                } else {
                    self.prev_in[ch] = raw;
                    transfer(raw * self.smooth_drive, self.mode, self.smooth_bias)
                };

                // Measure how much the nonlinearity compressed/saturated for the activity meter.
                let (driven_mag, shaped_mag) =
                    activity.unwrap_or(((raw * self.smooth_drive).abs(), shaped.abs()));
                if driven_mag > 0.05 && shaped_mag > 1e-4 {
                    let ratio = (driven_mag / shaped_mag).max(1.0);
                    let sat_db = 20.0 * ratio.log10();
                    if sat_db > peak_activity {
                        peak_activity = sat_db;
                    }
                }

                // DC Blocker
                let dc_out = shaped - self.dc_x1[ch] + dc_r * self.dc_y1[ch];
                self.dc_x1[ch] = shaped;
                self.dc_y1[ch] = if dc_out.abs() < 1e-24 { 0.0 } else { dc_out };

                // Tone tilt EQ (LP vs HP around 1.6 kHz)
                let lp = (1.0 - tone_a) * dc_out + tone_a * self.tone_lp[ch];
                self.tone_lp[ch] = if lp.abs() < 1e-24 { 0.0 } else { lp };
                let hp = dc_out - lp;
                let toned = if tone >= 0.0 {
                    dc_out + hp * (tone * 0.85) - lp * (tone * 0.25)
                } else {
                    dc_out + lp * (-tone * 0.45) - hp * (-tone * 0.72)
                };

                wet_pair[ch] = toned * output;
            }

            frame[0] = frame[0] * dry + wet_pair[0] * wet;
            frame[1] = frame[1] * dry + wet_pair[1] * wet;
        }
        self.last_drive_activity = peak_activity.clamp(0.0, 24.0);
    }
}

impl Primitive for Saturator {
    fn set_v3(&mut self, active: bool) {
        self.v3 = active;
    }

    fn set_v2(&mut self, active: bool) {
        self.v2 = active;
    }
    fn info(&self) -> &'static PrimitiveInfo {
        Self::INFO
    }

    fn parameter(&self, parameter: ParameterId) -> Result<f32, PrimitiveError> {
        Ok(match parameter {
            DRIVE => self.drive_db,
            BIAS => self.bias_pct,
            TONE => self.tone_pct,
            OUTPUT => self.output_db,
            MIX => self.mix_pct,
            MODE => f32::from(self.mode),
            OVERSAMPLE => {
                if self.oversample {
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
            DRIVE => self.drive_db = value,
            BIAS => self.bias_pct = value,
            TONE => self.tone_pct = value,
            OUTPUT => self.output_db = value,
            MIX => self.mix_pct = value,
            MODE => self.mode = value.round().clamp(0.0, 4.0) as u8,
            OVERSAMPLE => self.oversample = value.round() >= 1.0,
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
        self.run_block(frames);
    }

    fn gain_reduction_db(&self) -> f32 {
        self.last_drive_activity
    }

    fn reset(&mut self) {
        self.smooth_drive = 10.0_f32.powf(self.drive_db / 20.0);
        self.smooth_out = 10.0_f32.powf(self.output_db / 20.0);
        self.smooth_bias = (self.bias_pct / 100.0).clamp(-1.0, 1.0);
        self.smooth_wet = (self.mix_pct / 100.0).clamp(0.0, 1.0);
        self.reference_peak = [0.; 2];
        self.prev_in = [0.0; 2];
        self.aa_up = [BiquadState::default(); 2];
        self.aa_down1 = [BiquadState::default(); 2];
        self.aa_down2 = [BiquadState::default(); 2];
        self.dc_x1 = [0.0; 2];
        self.dc_y1 = [0.0; 2];
        self.tone_lp = [0.0; 2];
        self.crush_hold = [0.0; 2];
        self.crush_phase = 0.0;
        self.last_drive_activity = 0.0;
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
    fn all_modes_saturate_cleanly_and_dc_blocker_removes_bias_offset() {
        let spec = ProcessSpec::new(48_000.0).unwrap();
        for mode in 0..=4u8 {
            let mut sat = Saturator::new(spec);
            sat.set_parameter(MODE, f32::from(mode)).unwrap();
            sat.set_parameter(DRIVE, 20.0).unwrap();
            sat.set_parameter(BIAS, 80.0).unwrap();
            let mut buf: Vec<StereoFrame> = (0..16_384)
                .map(|i| {
                    let s = 0.5 * (std::f32::consts::TAU * 220.0 * i as f32 / 48_000.0).sin();
                    [s, -s]
                })
                .collect();
            sat.process(&mut buf);
            assert!(buf.iter().flatten().all(|v| v.is_finite() && v.abs() < 2.0));
            // In the final section the DC blocker should have centered the mean near 0.
            let tail = &buf[12_000..];
            let mean: f32 = tail.iter().map(|f| f[0]).sum::<f32>() / tail.len() as f32;
            assert!(
                mean.abs() < 0.03,
                "mode {mode}: residual DC too high ({mean})"
            );
        }
    }

    #[test]
    fn oversampling_is_partition_invariant() {
        let spec = ProcessSpec::new(48_000.0).unwrap();
        let mut a = Saturator::new(spec);
        let mut b = Saturator::new(spec);
        for s in [&mut a, &mut b] {
            s.set_parameter(MODE, f32::from(MODE_WAVEFOLD)).unwrap();
            s.set_parameter(DRIVE, 18.0).unwrap();
            s.set_parameter(OVERSAMPLE, 1.0).unwrap();
        }
        let mut whole: Vec<StereoFrame> = (0..2048)
            .map(|i| {
                let s = 0.6 * (std::f32::consts::TAU * 440.0 * i as f32 / 48_000.0).sin();
                [s, s]
            })
            .collect();
        let mut split = whole.clone();
        a.process(&mut whole);
        for chunk in split.chunks_mut(61) {
            b.process(chunk);
        }
        assert_eq!(whole, split);
    }
}
