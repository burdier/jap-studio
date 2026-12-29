//! Hay Shaper: DAW beat-synced Volume Shaper / Sidechain Ducking.
//! 5 rhythmic shapes (4x4 Pump, Tight Kick, Deep Duck, Trance Gate, Reverse Swell),
//! curve tension (-100..+100%), de-click smoothing, phase offset, and
//! optional LR4 crossover (`Split Hz`) for surgical low-end-only ducking.
//! Zero RT allocations, denormal-free, deterministic in live Play and offline Export.
use super::{
    ParameterId, ParameterSpec, Primitive, PrimitiveError, PrimitiveInfo, ProcessSpec,
    SignalProperty, StereoFrame,
};

pub const SHAPE: ParameterId = ParameterId(0);
pub const RATE: ParameterId = ParameterId(1);
pub const DEPTH: ParameterId = ParameterId(2);
pub const CURVE: ParameterId = ParameterId(3);
pub const SMOOTH: ParameterId = ParameterId(4);
pub const PHASE: ParameterId = ParameterId(5);
pub const SPLIT_HZ: ParameterId = ParameterId(6);
pub const MIX: ParameterId = ParameterId(7);

pub const SHAPE_PUMP: u8 = 0;
pub const SHAPE_TIGHT: u8 = 1;
pub const SHAPE_DEEP: u8 = 2;
pub const SHAPE_GATE: u8 = 3;
pub const SHAPE_SWELL: u8 = 4;

/// Musical cycle divisions for the shaper (`1/16` .. `2 bars`).
pub const SHAPER_RATES: [(&str, f64); 6] = [
    ("1/16", 0.25),
    ("1/8", 0.5),
    ("1/4", 1.0),
    ("1/2", 2.0),
    ("1 bar", 4.0),
    ("2 bars", 8.0),
];

pub fn rate_beats(index: u8) -> f64 {
    SHAPER_RATES
        .get(usize::from(index))
        .map_or(1.0, |&(_, b)| b)
}

pub fn rate_label(index: u8) -> &'static str {
    SHAPER_RATES
        .get(usize::from(index))
        .map_or("1/4", |&(l, _)| l)
}

/// Evaluates the normalized envelope `0.0..=1.0` (0 = full duck, 1 = unity gain)
/// for phase `phase ∈ [0, 1)`, shape `shape` (`0..=4`), and curvature `curve_pct` (`-100..=100`).
/// Shared between the RT DSP engine and the interactive UI curve display.
#[inline]
pub fn evaluate_shape(phase: f32, shape: u8, curve_pct: f32) -> f32 {
    let p = phase.rem_euclid(1.0);
    let c = (curve_pct / 100.0).clamp(-1.0, 1.0);
    // Smooth exponent: c > 0 yields faster/convex recovery; c < 0 yields deeper/concave recovery.
    let exp = 2.0_f32.powf(-c * 2.2);
    match shape {
        SHAPE_TIGHT => {
            // Short, aggressive duck (first 38% of the beat), remainder at unity gain.
            if p >= 0.38 {
                1.0
            } else {
                (p / 0.38).powf(exp).clamp(0.0, 1.0)
            }
        }
        SHAPE_DEEP => {
            // Holds the floor for 18% of the cycle and pumps back up through 96%.
            if p <= 0.18 {
                0.0
            } else if p >= 0.96 {
                1.0
            } else {
                ((p - 0.18) / 0.78).powf(exp).clamp(0.0, 1.0)
            }
        }
        SHAPE_GATE => {
            // Rhythmic gate with pulse width modulated by Curve (25%..80% duty cycle).
            let duty = (0.52 + c * 0.28).clamp(0.18, 0.85);
            if p < duty { 1.0 } else { 0.0 }
        }
        SHAPE_SWELL => {
            // Swells smoothly toward the end of the beat and drops cleanly just before the next hit.
            if p <= 0.90 {
                (p / 0.90).powf(exp * 1.4).clamp(0.0, 1.0)
            } else {
                (1.0 - (p - 0.90) / 0.10).clamp(0.0, 1.0)
            }
        }
        _ => {
            // SHAPE_PUMP: classic 4x4 sidechain with dip at t=0 and musical rise.
            if p >= 0.97 {
                // Tiny downward ramp at the end of the cycle to prevent sharp jumps wrapping back to 0.
                let tail = (1.0 - (p - 0.97) / 0.03).clamp(0.0, 1.0);
                tail
            } else {
                (p / 0.97).powf(exp).clamp(0.0, 1.0)
            }
        }
    }
}

const PARAMETERS: [ParameterSpec; 8] = [
    ParameterSpec {
        id: SHAPE,
        key: "shape",
        name: "Shape",
        unit: "type",
        min: 0.0,
        max: 4.0,
        default: 0.0,
    },
    ParameterSpec {
        id: RATE,
        key: "rate",
        name: "Rate",
        unit: "type",
        min: 0.0,
        max: 5.0,
        default: 2.0,
    },
    ParameterSpec {
        id: DEPTH,
        key: "depth",
        name: "Depth",
        unit: "%",
        min: 0.0,
        max: 100.0,
        default: 80.0,
    },
    ParameterSpec {
        id: CURVE,
        key: "curve",
        name: "Curve",
        unit: "%",
        min: -100.0,
        max: 100.0,
        default: 0.0,
    },
    ParameterSpec {
        id: SMOOTH,
        key: "smooth",
        name: "Smooth",
        unit: "ms",
        min: 0.5,
        max: 25.0,
        default: 3.0,
    },
    ParameterSpec {
        id: PHASE,
        key: "phase",
        name: "Phase",
        unit: "%",
        min: -50.0,
        max: 50.0,
        default: 0.0,
    },
    ParameterSpec {
        id: SPLIT_HZ,
        key: "split_hz",
        name: "Low Only",
        unit: "Hz",
        min: 20.0,
        max: 2000.0,
        default: 20.0,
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
    id: "elevate.dynamics.shaper",
    name: "Hay Shaper",
    properties: &[SignalProperty::Amplitude, SignalProperty::Time],
    parameters: &PARAMETERS,
};

#[derive(Clone, Copy, Default)]
struct Biquad2 {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1: [f32; 2],
    z2: [f32; 2],
}

impl Biquad2 {
    fn set_lp(&mut self, fc: f32, sr: f32) {
        let w0 = std::f32::consts::TAU * (fc / sr).clamp(1e-4, 0.45);
        let c = w0.cos();
        let alpha = w0.sin() / std::f32::consts::SQRT_2;
        let inv = 1.0 / (1.0 + alpha);
        self.b0 = ((1.0 - c) * 0.5) * inv;
        self.b1 = (1.0 - c) * inv;
        self.b2 = ((1.0 - c) * 0.5) * inv;
        self.a1 = (-2.0 * c) * inv;
        self.a2 = (1.0 - alpha) * inv;
    }

    fn set_hp(&mut self, fc: f32, sr: f32) {
        let w0 = std::f32::consts::TAU * (fc / sr).clamp(1e-4, 0.45);
        let c = w0.cos();
        let alpha = w0.sin() / std::f32::consts::SQRT_2;
        let inv = 1.0 / (1.0 + alpha);
        self.b0 = ((1.0 + c) * 0.5) * inv;
        self.b1 = -(1.0 + c) * inv;
        self.b2 = ((1.0 + c) * 0.5) * inv;
        self.a1 = (-2.0 * c) * inv;
        self.a2 = (1.0 - alpha) * inv;
    }

    #[inline]
    fn process(&mut self, ch: usize, x: f32) -> f32 {
        let y = self.b0 * x + self.z1[ch];
        let mut z1 = self.b1 * x - self.a1 * y + self.z2[ch];
        let mut z2 = self.b2 * x - self.a2 * y;
        if z1.abs() < 1e-24 {
            z1 = 0.0;
        }
        if z2.abs() < 1e-24 {
            z2 = 0.0;
        }
        self.z1[ch] = z1;
        self.z2[ch] = z2;
        if y.abs() < 1e-24 { 0.0 } else { y }
    }

    fn reset(&mut self) {
        self.z1 = [0.0; 2];
        self.z2 = [0.0; 2];
    }
}

pub struct Shaper {
    sample_rate: f32,
    tempo_bpm: f64,
    transport_beat: Option<f64>,
    internal_beat: f64,
    shelf: [f32; 2],
    v2: bool,
    v3: bool,
    bypassed: bool,

    shape: u8,
    rate: u8,
    depth_pct: f32,
    curve_pct: f32,
    smooth_ms: f32,
    phase_pct: f32,
    split_hz: f32,
    mix_pct: f32,

    // DSP state (zero RT allocations)
    env_gain: f32,
    smooth_wet: f32,
    lp1: Biquad2,
    lp2: Biquad2,
    hp1: Biquad2,
    hp2: Biquad2,
    coeff_split_hz: f32,
    last_gr_db: f32,
}

impl Shaper {
    pub const INFO: &'static PrimitiveInfo = &INFO;

    pub fn new(spec: ProcessSpec) -> Self {
        let sr = spec.sample_rate().max(8_000.0) as f32;
        let mut s = Self {
            sample_rate: sr,
            tempo_bpm: 120.0,
            transport_beat: None,
            internal_beat: 0.0,
            shelf: [0.; 2],
            v2: false,
            v3: false,
            bypassed: false,
            shape: SHAPE_PUMP,
            rate: 2, // 1/4
            depth_pct: 80.0,
            curve_pct: 0.0,
            smooth_ms: 3.0,
            phase_pct: 0.0,
            split_hz: 20.0,
            mix_pct: 100.0,
            env_gain: 1.0,
            smooth_wet: 1.0,
            lp1: Biquad2::default(),
            lp2: Biquad2::default(),
            hp1: Biquad2::default(),
            hp2: Biquad2::default(),
            coeff_split_hz: 0.0,
            last_gr_db: 0.0,
        };
        s.sync_crossover();
        s
    }

    fn sync_crossover(&mut self) {
        let target = self.split_hz.clamp(20.0, 2000.0);
        if (self.coeff_split_hz - target).abs() > 0.1 {
            self.lp1.set_lp(target, self.sample_rate);
            self.lp2.set_lp(target, self.sample_rate);
            self.hp1.set_hp(target, self.sample_rate);
            self.hp2.set_hp(target, self.sample_rate);
            self.coeff_split_hz = target;
        }
    }

    fn run_block(&mut self, frames: &mut [StereoFrame]) {
        if self.bypassed || frames.is_empty() {
            self.last_gr_db = 0.0;
            return;
        }
        self.sync_crossover();
        let sr = self.sample_rate.max(8_000.0);
        let bpm = self.tempo_bpm.clamp(20.0, 360.0);
        let beats_per_sample = (bpm / 60.0) / f64::from(sr);
        let cycle_beats = rate_beats(self.rate).max(0.0625);
        let phase_offset = f64::from(self.phase_pct / 100.0);
        let depth = (self.depth_pct / 100.0).clamp(0.0, 1.0);
        let target_wet = (self.mix_pct / 100.0).clamp(0.0, 1.0);
        let env_smooth = (-1.0 / (self.smooth_ms.clamp(0.5, 25.0) * 0.001 * sr)).exp();
        let mix_smooth = (-1.0 / (0.004 * sr)).exp();
        let low_only = self.split_hz > 22.0;
        let pole = (std::f32::consts::PI * (self.split_hz / sr).min(0.45)).tan();
        let coeff = pole / (1. + pole);

        let base_beat = self.transport_beat.unwrap_or(self.internal_beat);
        let mut min_gain = 1.0_f32;
        let mut input_power = 0.0_f64;
        let mut output_power = 0.0_f64;

        for (i, frame) in frames.iter_mut().enumerate() {
            let beat = base_beat + i as f64 * beats_per_sample;
            let phase = ((beat / cycle_beats) + phase_offset).rem_euclid(1.0) as f32;
            let env = evaluate_shape(phase, self.shape, self.curve_pct);
            let target_gain = (1.0 - depth * (1.0 - env)).clamp(0.0, 1.0);

            self.env_gain = target_gain + (self.env_gain - target_gain) * env_smooth;
            if self.env_gain < 1e-6 {
                self.env_gain = 0.0;
            }
            self.smooth_wet = target_wet + (self.smooth_wet - target_wet) * mix_smooth;
            let wet = self.smooth_wet;
            let dry = 1.0 - wet;

            let g = self.env_gain;
            let gain = if self.v3 { dry + wet * g } else { g };
            if gain < min_gain {
                min_gain = gain;
            }

            if self.v2 && low_only {
                // A shelving cut of the low end preserves the original phase at zero depth.
                for (x, z) in frame.iter_mut().zip(&mut self.shelf) {
                    let v = (*x - *z) * coeff;
                    let low = v + *z;
                    *z += 2. * v;
                    if z.abs() < 1e-24 {
                        *z = 0.;
                    }
                    let input = *x;
                    *x -= wet * (1. - g) * low;
                    if self.v3 {
                        input_power += f64::from(input).powi(2);
                        output_power += f64::from(*x).powi(2);
                    }
                }
            } else if low_only {
                for ch in 0..2 {
                    let x = frame[ch];
                    let lo = self.lp2.process(ch, self.lp1.process(ch, x));
                    let hi = self.hp2.process(ch, self.hp1.process(ch, x));
                    let shaped = lo * g + hi;
                    let out = x * dry + shaped * wet;
                    frame[ch] = if out.abs() < 1e-24 { 0.0 } else { out };
                }
            } else {
                let eff_gain = dry + wet * g;
                let l = frame[0] * eff_gain;
                let r = frame[1] * eff_gain;
                frame[0] = if l.abs() < 1e-24 { 0.0 } else { l };
                frame[1] = if r.abs() < 1e-24 { 0.0 } else { r };
            }
        }

        let end_beat = base_beat + frames.len() as f64 * beats_per_sample;
        self.internal_beat = end_beat;
        if let Some(ref mut tb) = self.transport_beat {
            *tb = end_beat;
        }

        // In split mode the envelope only applies to the low band. Meter the
        // effective broadband reduction, including Mix, instead of its target.
        self.last_gr_db = if self.v3 && low_only {
            if input_power > 1e-20 && output_power < input_power {
                (10. * (input_power / output_power.max(1e-30)).log10()).clamp(0., 48.) as f32
            } else {
                0.
            }
        } else if min_gain >= 0.999 {
            0.0
        } else {
            (-20.0 * min_gain.max(1e-4).log10()).clamp(0.0, 48.0)
        };
    }
}

impl Primitive for Shaper {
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
            SHAPE => f32::from(self.shape),
            RATE => f32::from(self.rate),
            DEPTH => self.depth_pct,
            CURVE => self.curve_pct,
            SMOOTH => self.smooth_ms,
            PHASE => self.phase_pct,
            SPLIT_HZ => self.split_hz,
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
            SHAPE => self.shape = value.round().clamp(0.0, 4.0) as u8,
            RATE => self.rate = value.round().clamp(0.0, 5.0) as u8,
            DEPTH => self.depth_pct = value,
            CURVE => self.curve_pct = value,
            SMOOTH => self.smooth_ms = value,
            PHASE => self.phase_pct = value,
            SPLIT_HZ => self.split_hz = value,
            MIX => self.mix_pct = value,
            _ => unreachable!(),
        }
        Ok(())
    }

    fn prepare(&mut self, specification: ProcessSpec) {
        self.sample_rate = specification.sample_rate().max(8_000.0) as f32;
        self.coeff_split_hz = 0.0;
        self.sync_crossover();
        self.reset();
    }

    fn set_tempo_bpm(&mut self, bpm: f64) {
        if bpm.is_finite() && bpm >= 20.0 {
            self.tempo_bpm = bpm.clamp(20.0, 360.0);
        }
    }

    fn set_transport_beat(&mut self, beat: Option<f64>) {
        self.transport_beat = beat.filter(|b| b.is_finite() && *b >= 0.0);
    }

    fn process(&mut self, frames: &mut [StereoFrame]) {
        self.run_block(frames);
    }

    fn gain_reduction_db(&self) -> f32 {
        self.last_gr_db
    }

    fn reset(&mut self) {
        self.internal_beat = 0.0;
        self.transport_beat = None;
        self.shelf = [0.; 2];
        self.env_gain = 1.0;
        self.smooth_wet = (self.mix_pct / 100.0).clamp(0.0, 1.0);
        self.lp1.reset();
        self.lp2.reset();
        self.hp1.reset();
        self.hp2.reset();
        self.last_gr_db = 0.0;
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
    fn shaper_ducks_on_downbeat_and_recovers_by_end_of_beat() {
        let spec = ProcessSpec::new(48_000.0).unwrap();
        let mut shaper = Shaper::new(spec);
        shaper.set_tempo_bpm(120.0); // 1 beat = 0.5 s = 24000 samples
        shaper.set_parameter(DEPTH, 100.0).unwrap();
        shaper.set_parameter(SMOOTH, 1.0).unwrap();

        // Block right at the start of the bar (beat 0.0): must attenuate strongly.
        shaper.set_transport_beat(Some(0.0));
        let mut downbeat = vec![[0.8_f32, 0.8_f32]; 1024];
        shaper.process(&mut downbeat);
        let tail_downbeat = downbeat[900][0].abs();
        assert!(
            tail_downbeat < 0.25,
            "Start of beat should duck strongly, got {tail_downbeat}"
        );
        assert!(shaper.gain_reduction_db() > 10.0);

        // Block at 85% of the beat: should have recovered near unity gain.
        shaper.set_transport_beat(Some(0.85));
        let mut recovery = vec![[0.8_f32, 0.8_f32]; 1024];
        shaper.process(&mut recovery);
        let tail_recovery = recovery[900][0].abs();
        assert!(
            tail_recovery > 0.65,
            "At 85% of the beat signal should recover, got {tail_recovery}"
        );
    }

    #[test]
    fn shaper_low_band_split_ducks_sub_while_preserving_highs() {
        let spec = ProcessSpec::new(48_000.0).unwrap();
        let mut shaper = Shaper::new(spec);
        shaper.set_tempo_bpm(120.0);
        shaper.set_parameter(DEPTH, 100.0).unwrap();
        shaper.set_parameter(SHAPE, f32::from(SHAPE_DEEP)).unwrap();
        shaper.set_parameter(SPLIT_HZ, 250.0).unwrap();
        shaper.set_parameter(SMOOTH, 1.0).unwrap();
        shaper.set_transport_beat(Some(0.0));

        // 60 Hz (below crossover) vs 4 kHz (above crossover) within the ducked window (0..0.18 beat = 4320 samples).
        let mut sub: Vec<StereoFrame> = (0..3200)
            .map(|i| {
                let s = 0.7 * (std::f32::consts::TAU * 60.0 * i as f32 / 48_000.0).sin();
                [s, s]
            })
            .collect();
        shaper.process(&mut sub);
        let sub_rms = (sub[1600..].iter().map(|f| f[0] * f[0]).sum::<f32>() / 1600.0).sqrt();

        shaper.reset();
        shaper.set_transport_beat(Some(0.0));
        let mut hi: Vec<StereoFrame> = (0..3200)
            .map(|i| {
                let s = 0.7 * (std::f32::consts::TAU * 4_000.0 * i as f32 / 48_000.0).sin();
                [s, s]
            })
            .collect();
        shaper.process(&mut hi);
        let hi_rms = (hi[1600..].iter().map(|f| f[0] * f[0]).sum::<f32>() / 1600.0).sqrt();

        assert!(
            sub_rms < 0.08,
            "60 Hz should be ducked below 250 Hz, RMS={sub_rms}"
        );
        assert!(
            hi_rms > 0.42,
            "4 kHz should pass nearly untouched above 250 Hz, RMS={hi_rms}"
        );
    }

    #[test]
    fn shaper_is_partition_invariant() {
        let spec = ProcessSpec::new(48_000.0).unwrap();
        let src: Vec<StereoFrame> = (0..4096)
            .map(|i| {
                let s = 0.5 * (std::f32::consts::TAU * 220.0 * i as f32 / 48_000.0).sin();
                [s, -s * 0.8]
            })
            .collect();

        let mut mono = src.clone();
        let mut a = Shaper::new(spec);
        a.set_tempo_bpm(132.0);
        a.set_parameter(SPLIT_HZ, 180.0).unwrap();
        a.process(&mut mono);

        let mut chunked = src;
        let mut b = Shaper::new(spec);
        b.set_tempo_bpm(132.0);
        b.set_parameter(SPLIT_HZ, 180.0).unwrap();
        for c in chunked.chunks_mut(113) {
            b.process(c);
        }

        let diff = mono
            .iter()
            .zip(&chunked)
            .map(|(x, y)| (x[0] - y[0]).abs().max((x[1] - y[1]).abs()))
            .fold(0.0_f32, f32::max);
        assert!(diff < 1e-5, "Shaper varied with block size: {diff:e}");
    }
}
