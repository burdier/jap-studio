//! Hay Disperser: cascade of up to 32 2nd-order all-pass filters for phase rotation,
//! elastic basses, laser kicks, and modern transients. Zero RT allocations, denormal-free,
//! block-size invariant.
use super::{
    ParameterId, ParameterSpec, Primitive, PrimitiveError, PrimitiveInfo, ProcessSpec,
    SignalProperty, StereoFrame,
};

pub const FREQ: ParameterId = ParameterId(0);
pub const AMOUNT: ParameterId = ParameterId(1);
pub const PINCH: ParameterId = ParameterId(2);
pub const SPREAD: ParameterId = ParameterId(3);
pub const MIX: ParameterId = ParameterId(4);

pub const MAX_STAGES: usize = 32;

const PARAMETERS: [ParameterSpec; 5] = [
    ParameterSpec {
        id: FREQ,
        key: "freq",
        name: "Frequency",
        unit: "Hz",
        min: 20.0,
        max: 12_000.0,
        default: 220.0,
    },
    ParameterSpec {
        id: AMOUNT,
        key: "amount",
        name: "Stages",
        unit: "x",
        min: 1.0,
        max: MAX_STAGES as f32,
        default: 16.0,
    },
    ParameterSpec {
        id: PINCH,
        key: "pinch",
        name: "Pinch",
        unit: "%",
        min: 0.0,
        max: 100.0,
        default: 50.0,
    },
    ParameterSpec {
        id: SPREAD,
        key: "spread",
        name: "Spread",
        unit: "%",
        min: 0.0,
        max: 100.0,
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
];

static INFO: PrimitiveInfo = PrimitiveInfo {
    id: "elevate.phase.disperser",
    name: "Hay Disperser",
    properties: &[SignalProperty::Phase, SignalProperty::Timbre],
    parameters: &PARAMETERS,
};

#[derive(Clone, Copy, Default, PartialEq)]
struct AllPass2State {
    z1: f64,
    z2: f64,
}

impl AllPass2State {
    #[inline]
    fn process(&mut self, x: f64, b0: f64, b1: f64, b2: f64, a1: f64, a2: f64) -> f64 {
        let y = b0 * x + self.z1;
        let mut z1 = b1 * x - a1 * y + self.z2;
        let mut z2 = b2 * x - a2 * y;
        if z1.abs() < 1e-24 {
            z1 = 0.0;
        }
        if z2.abs() < 1e-24 {
            z2 = 0.0;
        }
        self.z1 = z1;
        self.z2 = z2;
        if y.abs() < 1e-24 { 0.0 } else { y }
    }
}

#[inline]
fn allpass2_coeffs(freq_hz: f32, q: f32, sr: f32) -> (f64, f64, f64, f64, f64) {
    let w0 = std::f64::consts::TAU * (f64::from(freq_hz) / f64::from(sr)).clamp(1e-4, 0.45);
    let cos_w0 = w0.cos();
    let alpha = w0.sin() / (2.0 * f64::from(q.clamp(0.35, 8.0)));
    let inv_a0 = 1.0 / (1.0 + alpha);
    let b0 = (1.0 - alpha) * inv_a0;
    let b1 = (-2.0 * cos_w0) * inv_a0;
    let b2 = (1.0 + alpha) * inv_a0;
    let a1 = b1;
    let a2 = b0;
    (b0, b1, b2, a1, a2)
}

/// Normalized visual group-delay curve (0..1) at frequency `hz` for UI display.
pub fn group_delay_profile(hz: f32, center_hz: f32, amount: f32, pinch_pct: f32) -> f32 {
    let q = 0.5 + (pinch_pct / 100.0).clamp(0.0, 1.0) * 5.0;
    let ratio = (hz / center_hz.max(20.0)).max(1e-3);
    let diff = ratio - 1.0 / ratio;
    let resonance = 1.0 / (1.0 + (q * diff).powi(2));
    let scale = (amount / MAX_STAGES as f32).clamp(0.05, 1.0);
    (resonance * (0.25 + 0.75 * scale)).clamp(0.0, 1.0)
}

#[derive(Clone, Copy, PartialEq)]
pub struct Disperser {
    sample_rate: f32,
    freq_hz: f32,
    amount: f32,
    pinch_pct: f32,
    spread_pct: f32,
    mix_pct: f32,
    active_stages: f32,
    v2: bool,
    bypassed: bool,

    // DSP state (zero RT allocations)
    smooth_freq: f32,
    smooth_pinch: f32,
    smooth_wet: f32,
    stages_l: [AllPass2State; MAX_STAGES],
    stages_r: [AllPass2State; MAX_STAGES],
}

impl Disperser {
    pub const INFO: &'static PrimitiveInfo = &INFO;

    pub fn new(spec: ProcessSpec) -> Self {
        let sr = spec.sample_rate().max(8_000.0) as f32;
        Self {
            sample_rate: sr,
            freq_hz: 220.0,
            amount: 16.0,
            pinch_pct: 50.0,
            spread_pct: 0.0,
            mix_pct: 100.0,
            active_stages: 16.,
            v2: false,
            bypassed: false,
            smooth_freq: 220.0,
            smooth_pinch: 50.0,
            smooth_wet: 1.0,
            stages_l: [AllPass2State::default(); MAX_STAGES],
            stages_r: [AllPass2State::default(); MAX_STAGES],
        }
    }
}

impl Primitive for Disperser {
    fn set_v2(&mut self, active: bool) {
        self.v2 = active;
    }
    fn info(&self) -> &'static PrimitiveInfo {
        Self::INFO
    }

    fn parameter(&self, parameter: ParameterId) -> Result<f32, PrimitiveError> {
        Ok(match parameter {
            FREQ => self.freq_hz,
            AMOUNT => self.amount,
            PINCH => self.pinch_pct,
            SPREAD => self.spread_pct,
            MIX => self.mix_pct,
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
            FREQ => self.freq_hz = value,
            AMOUNT => self.amount = value,
            PINCH => self.pinch_pct = value,
            SPREAD => self.spread_pct = value,
            MIX => self.mix_pct = value,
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
        if self.bypassed || frames.is_empty() {
            return;
        }
        let sr = self.sample_rate.max(8_000.0);
        let smooth = (-1.0 / (0.005 * sr)).exp();
        let stage_count = (self.amount.round() as usize).clamp(1, MAX_STAGES);
        let spread = (self.spread_pct / 100.0).clamp(0.0, 1.0);
        let target_wet = (self.mix_pct / 100.0).clamp(0.0, 1.0);
        let max_fc = (sr * 0.44).min(18_000.0);

        for frame in frames.iter_mut() {
            self.smooth_freq = self.freq_hz + (self.smooth_freq - self.freq_hz) * smooth;
            self.smooth_pinch = self.pinch_pct + (self.smooth_pinch - self.pinch_pct) * smooth;
            self.smooth_wet = target_wet + (self.smooth_wet - target_wet) * smooth;

            let q = 0.45 + (self.smooth_pinch / 100.0).clamp(0.0, 1.0) * 5.2;
            let fc_l = (self.smooth_freq * (1.0 - spread * 0.14)).clamp(20.0, max_fc);
            let fc_r = (self.smooth_freq * (1.0 + spread * 0.14)).clamp(20.0, max_fc);
            let (b0_l, b1_l, b2_l, a1_l, a2_l) = allpass2_coeffs(fc_l, q, sr);
            let (b0_r, b1_r, b2_r, a1_r, a2_r) = if spread > 0.001 {
                allpass2_coeffs(fc_r, q, sr)
            } else {
                (b0_l, b1_l, b2_l, a1_l, a2_l)
            };

            let dry_l = frame[0];
            let dry_r = frame[1];
            let mut wl = f64::from(dry_l);
            let mut wr = f64::from(dry_r);
            // Move continuously between adjacent all-pass taps instead of
            // jumping across many stages on a single sample.
            let (stages, fraction) = if self.v2 {
                let step = 1. / (sr * 0.001);
                let previous = self.active_stages.ceil() as usize;
                self.active_stages += (stage_count as f32 - self.active_stages).clamp(-step, step);
                let n = self.active_stages.ceil() as usize;
                if n > previous {
                    self.stages_l[n - 1] = Default::default();
                    self.stages_r[n - 1] = Default::default();
                }
                (n, f64::from(n as f32 - self.active_stages))
            } else {
                (stage_count, 0.)
            };
            for i in 0..stages {
                let (before_l, before_r) = (wl, wr);
                wl = self.stages_l[i].process(wl, b0_l, b1_l, b2_l, a1_l, a2_l);
                wr = self.stages_r[i].process(wr, b0_r, b1_r, b2_r, a1_r, a2_r);
                if i + 1 == stages && fraction > 0. {
                    wl += (before_l - wl) * fraction;
                    wr += (before_r - wr) * fraction;
                }
            }

            let wet = self.smooth_wet;
            let dry = 1.0 - wet;
            let out_l = dry_l * dry + (wl as f32) * wet;
            let out_r = dry_r * dry + (wr as f32) * wet;
            frame[0] = if out_l.abs() < 1e-24 { 0.0 } else { out_l };
            frame[1] = if out_r.abs() < 1e-24 { 0.0 } else { out_r };
        }
    }

    fn reset(&mut self) {
        self.active_stages = self.amount.round().clamp(1., MAX_STAGES as f32);
        self.smooth_freq = self.freq_hz;
        self.smooth_pinch = self.pinch_pct;
        self.smooth_wet = (self.mix_pct / 100.0).clamp(0.0, 1.0);
        self.stages_l = [AllPass2State::default(); MAX_STAGES];
        self.stages_r = [AllPass2State::default(); MAX_STAGES];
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
    fn disperser_preserves_steady_sine_magnitude_and_smears_impulse_phase() {
        let spec = ProcessSpec::new(48_000.0).unwrap();
        let mut d = Disperser::new(spec);
        d.set_parameter(FREQ, 250.0).unwrap();
        d.set_parameter(AMOUNT, 24.0).unwrap();
        d.set_parameter(PINCH, 70.0).unwrap();
        d.reset();

        // 1. All-pass preserves steady-state sine energy after exceeding group delay (~240 ms).
        let mut sine: Vec<StereoFrame> = (0..24_000)
            .map(|i| {
                let s = 0.5 * (std::f32::consts::TAU * 250.0 * i as f32 / 48_000.0).sin();
                [s, s]
            })
            .collect();
        d.process(&mut sine);
        let rms = (sine[18_000..].iter().map(|f| f[0] * f[0]).sum::<f32>() / 6_000.0).sqrt();
        let expected_rms = 0.5 / std::f32::consts::SQRT_2;
        assert!(
            (rms - expected_rms).abs() < 0.015,
            "All-pass must preserve magnitude: rms={rms}, expected={expected_rms}"
        );

        // 2. A unit impulse smears into a time tail (peak < 1.0, energy conserved).
        d.reset();
        let mut imp = vec![[0.0_f32; 2]; 24_000];
        imp[0] = [1.0, 1.0];
        d.process(&mut imp);
        let peak = imp.iter().map(|f| f[0].abs()).fold(0.0_f32, f32::max);
        let tail_energy: f32 = imp[1..].iter().map(|f| f[0] * f[0]).sum();
        let energy: f32 = imp.iter().map(|f| f[0] * f[0]).sum();
        assert!(peak < 0.90, "Impulse should disperse: peak={peak}");
        assert!(
            tail_energy > 0.25,
            "Energy around fc should disperse into the tail: tail_energy={tail_energy}"
        );
        assert!(
            (energy - 1.0).abs() < 0.03,
            "All-pass energy must be conserved: energy={energy}"
        );
    }
}
