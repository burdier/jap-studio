//! Three-band filter with complementary crossovers (legacy versions use LR4)
//! and independent per-band Cytomic ZDF SVF filters (Thru, LP, HP, BP, Notch).
//! Zero real-time allocations, f64 coefficients, and per-sample smoothing without zipper noise.
use super::{
    ParameterId, ParameterSpec, Primitive, PrimitiveError, PrimitiveInfo, ProcessSpec,
    SignalProperty, StereoFrame,
};
use std::f64::consts::{PI, SQRT_2, TAU};

pub const LOW_XOVER: ParameterId = ParameterId(0);
pub const HIGH_XOVER: ParameterId = ParameterId(1);
pub const SOLO: ParameterId = ParameterId(2);
pub const LOW_MODE: ParameterId = ParameterId(3);
pub const LOW_CUTOFF: ParameterId = ParameterId(4);
pub const LOW_Q: ParameterId = ParameterId(5);
pub const LOW_GAIN: ParameterId = ParameterId(6);
pub const MID_MODE: ParameterId = ParameterId(7);
pub const MID_CUTOFF: ParameterId = ParameterId(8);
pub const MID_Q: ParameterId = ParameterId(9);
pub const MID_GAIN: ParameterId = ParameterId(10);
pub const HIGH_MODE: ParameterId = ParameterId(11);
pub const HIGH_CUTOFF: ParameterId = ParameterId(12);
pub const HIGH_Q: ParameterId = ParameterId(13);
pub const HIGH_GAIN: ParameterId = ParameterId(14);
pub const MIX: ParameterId = ParameterId(15);

pub const MODE_THRU: usize = 0;
pub const MODE_LP: usize = 1;
pub const MODE_HP: usize = 2;
pub const MODE_BP: usize = 3;
pub const MODE_NOTCH: usize = 4;
pub const MODE_COUNT: usize = 5;

pub const SOLO_ALL: usize = 0;
pub const SOLO_LOW: usize = 1;
pub const SOLO_MID: usize = 2;
pub const SOLO_HIGH: usize = 3;

const PARAMETERS: [ParameterSpec; 16] = [
    ParameterSpec {
        id: LOW_XOVER,
        key: "low_xover",
        name: "Low Xover",
        unit: "Hz",
        min: 40.0,
        max: 1_000.0,
        default: 200.0,
    },
    ParameterSpec {
        id: HIGH_XOVER,
        key: "high_xover",
        name: "High Xover",
        unit: "Hz",
        min: 800.0,
        max: 12_000.0,
        default: 2_400.0,
    },
    ParameterSpec {
        id: SOLO,
        key: "solo",
        name: "Solo",
        unit: "band",
        min: 0.0,
        max: 3.0,
        default: 0.0,
    },
    ParameterSpec {
        id: LOW_MODE,
        key: "low_mode",
        name: "Low Type",
        unit: "type",
        min: 0.0,
        max: 4.0,
        default: 0.0,
    },
    ParameterSpec {
        id: LOW_CUTOFF,
        key: "low_cutoff",
        name: "Low Freq",
        unit: "Hz",
        min: 20.0,
        max: 20_000.0,
        default: 180.0,
    },
    ParameterSpec {
        id: LOW_Q,
        key: "low_q",
        name: "Low Res",
        unit: "Q",
        min: 0.5,
        max: 12.0,
        default: 0.71,
    },
    ParameterSpec {
        id: LOW_GAIN,
        key: "low_gain",
        name: "Low Gain",
        unit: "dB",
        min: -36.0,
        max: 12.0,
        default: 0.0,
    },
    ParameterSpec {
        id: MID_MODE,
        key: "mid_mode",
        name: "Mid Type",
        unit: "type",
        min: 0.0,
        max: 4.0,
        default: 0.0,
    },
    ParameterSpec {
        id: MID_CUTOFF,
        key: "mid_cutoff",
        name: "Mid Freq",
        unit: "Hz",
        min: 20.0,
        max: 20_000.0,
        default: 1_200.0,
    },
    ParameterSpec {
        id: MID_Q,
        key: "mid_q",
        name: "Mid Res",
        unit: "Q",
        min: 0.5,
        max: 12.0,
        default: 0.71,
    },
    ParameterSpec {
        id: MID_GAIN,
        key: "mid_gain",
        name: "Mid Gain",
        unit: "dB",
        min: -36.0,
        max: 12.0,
        default: 0.0,
    },
    ParameterSpec {
        id: HIGH_MODE,
        key: "high_mode",
        name: "High Type",
        unit: "type",
        min: 0.0,
        max: 4.0,
        default: 0.0,
    },
    ParameterSpec {
        id: HIGH_CUTOFF,
        key: "high_cutoff",
        name: "High Freq",
        unit: "Hz",
        min: 20.0,
        max: 20_000.0,
        default: 6_500.0,
    },
    ParameterSpec {
        id: HIGH_Q,
        key: "high_q",
        name: "High Res",
        unit: "Q",
        min: 0.5,
        max: 12.0,
        default: 0.71,
    },
    ParameterSpec {
        id: HIGH_GAIN,
        key: "high_gain",
        name: "High Gain",
        unit: "dB",
        min: -36.0,
        max: 12.0,
        default: 0.0,
    },
    ParameterSpec {
        id: MIX,
        key: "mix",
        name: "Mix",
        unit: "%",
        min: 0.0,
        max: 100.0,
        default: 100.0,
    },
];

static INFO: PrimitiveInfo = PrimitiveInfo {
    id: "elevate.filter.multiband",
    name: "Multiband Filter",
    properties: &[SignalProperty::Frequency, SignalProperty::Timbre],
    parameters: &PARAMETERS,
};

#[inline]
fn flush_denormal(x: f64) -> f64 {
    if x.abs() < 1e-24 { 0.0 } else { x }
}

#[inline]
fn db_to_lin_kill(db: f64) -> f64 {
    if db <= -35.9 {
        0.0
    } else {
        10.0_f64.powf(db.clamp(-36.0, 12.0) / 20.0)
    }
}

#[derive(Clone, Copy, Default)]
struct BiquadCoeffs {
    b0: f64,
    b1: f64,
    b2: f64,
    a1: f64,
    a2: f64,
}

impl BiquadCoeffs {
    // Bilinear one-pole. H(s) = 1 / (1+s). The LP and its complementary
    // HP both have -3 dB at crossover and reconstruct the undelayed input.
    fn lowpass_one(fc: f64, sr: f64) -> Self {
        let g = (PI * fc / sr).tan();
        let b = g / (1. + g);
        Self {
            b0: b,
            b1: b,
            a1: 2. * b - 1.,
            ..Self::default()
        }
    }

    fn lowpass_bw2(fc: f64, sr: f64) -> Self {
        let w0 = TAU * (fc / sr).clamp(1e-4, 0.45);
        let c = w0.cos();
        let alpha = w0.sin() / SQRT_2;
        let inv = 1.0 / (1.0 + alpha);
        Self {
            b0: ((1.0 - c) * 0.5) * inv,
            b1: (1.0 - c) * inv,
            b2: ((1.0 - c) * 0.5) * inv,
            a1: (-2.0 * c) * inv,
            a2: (1.0 - alpha) * inv,
        }
    }

    fn highpass_bw2(fc: f64, sr: f64) -> Self {
        let w0 = TAU * (fc / sr).clamp(1e-4, 0.45);
        let c = w0.cos();
        let alpha = w0.sin() / SQRT_2;
        let inv = 1.0 / (1.0 + alpha);
        Self {
            b0: ((1.0 + c) * 0.5) * inv,
            b1: -(1.0 + c) * inv,
            b2: ((1.0 + c) * 0.5) * inv,
            a1: (-2.0 * c) * inv,
            a2: (1.0 - alpha) * inv,
        }
    }

    /// 2nd-order all-pass that exactly phase-aligns an LR4 crossover at `fc`.
    fn allpass_lr4(fc: f64, sr: f64) -> Self {
        let w0 = TAU * (fc / sr).clamp(1e-4, 0.45);
        let c = w0.cos();
        let alpha = w0.sin() / SQRT_2;
        let inv = 1.0 / (1.0 + alpha);
        Self {
            b0: (1.0 - alpha) * inv,
            b1: (-2.0 * c) * inv,
            b2: (1.0 + alpha) * inv,
            a1: (-2.0 * c) * inv,
            a2: (1.0 - alpha) * inv,
        }
    }

    /// Complex frequency response `H(e^{j w})` for drawing exact magnitude and phase curves.
    fn eval(&self, w: f64) -> (f64, f64) {
        let c1 = w.cos();
        let s1 = -w.sin();
        let c2 = (2.0 * w).cos();
        let s2 = -(2.0 * w).sin();
        let nr = self.b0 + self.b1 * c1 + self.b2 * c2;
        let ni = self.b1 * s1 + self.b2 * s2;
        let dr = 1.0 + self.a1 * c1 + self.a2 * c2;
        let di = self.a1 * s1 + self.a2 * s2;
        c_div((nr, ni), (dr, di))
    }
}

#[derive(Clone, Copy, Default, PartialEq)]
struct BiquadState {
    z1: f64,
    z2: f64,
}

impl BiquadState {
    #[inline]
    fn process(&mut self, c: &BiquadCoeffs, x: f64) -> f64 {
        let y = c.b0 * x + self.z1;
        self.z1 = flush_denormal(c.b1 * x - c.a1 * y + self.z2);
        self.z2 = flush_denormal(c.b2 * x - c.a2 * y);
        y
    }
}

#[derive(Clone, Copy, Default, PartialEq)]
struct CrossoverChannel {
    low_lp1: BiquadState,
    low_lp2: BiquadState,
    low_hp1: BiquadState,
    low_hp2: BiquadState,
    high_lp1: BiquadState,
    high_lp2: BiquadState,
    high_hp1: BiquadState,
    high_hp2: BiquadState,
    low_ap: BiquadState,
}

impl CrossoverChannel {
    fn reset(&mut self) {
        *self = Self::default();
    }

    #[inline]
    fn complementary(&mut self, x: f64, lo: &BiquadCoeffs, hi: &BiquadCoeffs) -> [f64; 3] {
        let low = self.low_lp1.process(lo, x);
        let low_mid = self.high_lp1.process(hi, x);
        [low, low_mid - low, x - low_mid]
    }

    #[inline]
    fn split(
        &mut self,
        x: f64,
        lo_lp: &BiquadCoeffs,
        lo_hp: &BiquadCoeffs,
        hi_lp: &BiquadCoeffs,
        hi_hp: &BiquadCoeffs,
        hi_ap: &BiquadCoeffs,
    ) -> [f64; 3] {
        let lo_raw = self.low_lp2.process(lo_lp, self.low_lp1.process(lo_lp, x));
        let mh = self.low_hp2.process(lo_hp, self.low_hp1.process(lo_hp, x));
        let low = self.low_ap.process(hi_ap, lo_raw);
        let mid = self
            .high_lp2
            .process(hi_lp, self.high_lp1.process(hi_lp, mh));
        let high = self
            .high_hp2
            .process(hi_hp, self.high_hp1.process(hi_hp, mh));
        [low, mid, high]
    }
}

/// Cytomic TPT / Zero-Delay Feedback SVF (Andrew Simper) in f64:
/// stable under fast cutoff sweeps and simultaneously outputs LP, HP, BP, and Notch.
#[derive(Clone, Copy, Default, PartialEq)]
struct SvfState {
    ic1eq: f64,
    ic2eq: f64,
}

impl SvfState {
    fn reset(&mut self) {
        self.ic1eq = 0.0;
        self.ic2eq = 0.0;
    }

    #[inline]
    fn process(&mut self, x: f64, a1: f64, a2: f64, a3: f64, k: f64, weights: &[f64; 5]) -> f64 {
        let v3 = x - self.ic2eq;
        let v1 = a1 * self.ic1eq + a2 * v3;
        let v2 = self.ic2eq + a2 * self.ic1eq + a3 * v3;
        self.ic1eq = flush_denormal(2.0 * v1 - self.ic1eq);
        self.ic2eq = flush_denormal(2.0 * v2 - self.ic2eq);

        let lp = v2;
        let bp = v1;
        let hp = x - k * v1 - v2;
        let notch = lp + hp;
        weights[MODE_THRU] * x
            + weights[MODE_LP] * lp
            + weights[MODE_HP] * hp
            + weights[MODE_BP] * bp
            + weights[MODE_NOTCH] * notch
    }
}

#[derive(Clone, Copy, PartialEq)]
struct BandSmoothed {
    cutoff: f64,
    q: f64,
    gain: f64,
    mode_weights: [f64; MODE_COUNT],
    solo_gain: f64,
}

impl BandSmoothed {
    fn new(cutoff: f64, q: f64, gain_db: f64, mode: usize) -> Self {
        let mut mode_weights = [0.0; MODE_COUNT];
        mode_weights[mode.min(MODE_COUNT - 1)] = 1.0;
        Self {
            cutoff,
            q,
            gain: db_to_lin_kill(gain_db),
            mode_weights,
            solo_gain: 1.0,
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub struct MultibandFilter {
    values: [f32; 16],
    sample_rate: f64,
    slew: f64,
    v2: bool,
    v3: bool,
    phase_blend: Option<f64>,
    bypassed: bool,
    cur_low_xover: f64,
    cur_high_xover: f64,
    cur_mix: f64,
    bands: [BandSmoothed; 3],
    crossovers: [CrossoverChannel; 2],
    svfs: [[SvfState; 3]; 2],
}

/// Steady-state response curves `(x_norm, db)` for drawing Low, Mid, High, and Total.
pub struct MultibandResponse {
    pub low: Vec<(f32, f32)>,
    pub mid: Vec<(f32, f32)>,
    pub high: Vec<(f32, f32)>,
    pub total: Vec<(f32, f32)>,
}

impl MultibandFilter {
    pub const INFO: &'static PrimitiveInfo = &INFO;

    pub fn new(spec: ProcessSpec) -> Self {
        let mut defaults = [0.0_f32; 16];
        for (i, p) in PARAMETERS.iter().enumerate() {
            defaults[i] = p.default;
        }
        let mut this = Self {
            values: defaults,
            sample_rate: spec.sample_rate(),
            slew: 0.0,
            v2: false,
            v3: false,
            phase_blend: None,
            bypassed: false,
            cur_low_xover: 200.0,
            cur_high_xover: 2_400.0,
            cur_mix: 1.0,
            bands: [
                BandSmoothed::new(180.0, 0.71, 0.0, MODE_THRU),
                BandSmoothed::new(1_200.0, 0.71, 0.0, MODE_THRU),
                BandSmoothed::new(6_500.0, 0.71, 0.0, MODE_THRU),
            ],
            crossovers: [CrossoverChannel::default(); 2],
            svfs: [[SvfState::default(); 3]; 2],
        };
        this.prepare(spec);
        this
    }

    pub fn validate(id: ParameterId, value: f32) -> Result<(), PrimitiveError> {
        let spec = PARAMETERS
            .get(id.0 as usize)
            .ok_or(PrimitiveError::UnknownParameter(id))?;
        spec.validate(value)?;
        if matches!(id, SOLO | LOW_MODE | MID_MODE | HIGH_MODE) && value.fract() != 0.0 {
            return Err(PrimitiveError::InvalidValue {
                parameter: id,
                value,
                min: spec.min,
                max: spec.max,
            });
        }
        Ok(())
    }

    /// Computes exact analytical curves (Low, Mid, High, and phase-accurate LR4 Total sum)
    /// across 128 logarithmic points from `20 Hz` to `20 kHz`.
    #[allow(clippy::too_many_arguments)]
    pub fn response_curves(
        sample_rate: f64,
        low_xover: f32,
        high_xover: f32,
        solo: usize,
        band_modes: [usize; 3],
        band_cutoffs: [f32; 3],
        band_qs: [f32; 3],
        band_gains: [f32; 3],
        mix_pct: f32,
    ) -> MultibandResponse {
        Self::response_for_version(
            sample_rate,
            low_xover,
            high_xover,
            solo,
            band_modes,
            band_cutoffs,
            band_qs,
            band_gains,
            mix_pct,
            false,
        )
    }
    #[allow(clippy::too_many_arguments)]
    pub fn response_for_version(
        sample_rate: f64,
        low_xover: f32,
        high_xover: f32,
        solo: usize,
        band_modes: [usize; 3],
        band_cutoffs: [f32; 3],
        band_qs: [f32; 3],
        band_gains: [f32; 3],
        mix_pct: f32,
        aligned: bool,
    ) -> MultibandResponse {
        Self::response_for_sound(
            sample_rate,
            low_xover,
            high_xover,
            solo,
            band_modes,
            band_cutoffs,
            band_qs,
            band_gains,
            mix_pct,
            aligned,
            false,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn response_for_sound(
        sample_rate: f64,
        low_xover: f32,
        high_xover: f32,
        solo: usize,
        band_modes: [usize; 3],
        band_cutoffs: [f32; 3],
        band_qs: [f32; 3],
        band_gains: [f32; 3],
        mix_pct: f32,
        aligned: bool,
        complementary: bool,
    ) -> MultibandResponse {
        let sr = sample_rate.max(8_000.0);
        let lo_x = f64::from(low_xover).clamp(40.0, (sr * 0.42).min(1_000.0));
        let hi_x =
            f64::from(high_xover).clamp((lo_x * 1.25).min(sr * 0.44), (sr * 0.45).min(12_000.0));
        let lowpass = if complementary {
            BiquadCoeffs::lowpass_one
        } else {
            BiquadCoeffs::lowpass_bw2
        };
        let lo_lp = lowpass(lo_x, sr);
        let lo_hp = BiquadCoeffs::highpass_bw2(lo_x, sr);
        let hi_lp = lowpass(hi_x, sr);
        let hi_hp = BiquadCoeffs::highpass_bw2(hi_x, sr);
        let hi_ap = BiquadCoeffs::allpass_lr4(hi_x, sr);

        let solo_g = |b: usize| -> f64 {
            if solo == SOLO_ALL || solo == b + 1 {
                1.0
            } else {
                0.0
            }
        };
        let gains = [
            db_to_lin_kill(f64::from(band_gains[0])) * solo_g(0),
            db_to_lin_kill(f64::from(band_gains[1])) * solo_g(1),
            db_to_lin_kill(f64::from(band_gains[2])) * solo_g(2),
        ];
        let mix = (f64::from(mix_pct) / 100.0).clamp(0.0, 1.0);

        const POINTS: usize = 128;
        let mut low_pts = Vec::with_capacity(POINTS);
        let mut mid_pts = Vec::with_capacity(POINTS);
        let mut high_pts = Vec::with_capacity(POINTS);
        let mut total_pts = Vec::with_capacity(POINTS);

        for i in 0..POINTS {
            let nx = i as f32 / (POINTS - 1) as f32;
            let hz = 20.0 * 1000.0_f64.powf(f64::from(nx));
            let w = TAU * (hz / sr).min(0.495);

            let h_lo_lp2 = lo_lp.eval(w);
            let h_lo_lp4 = c_mul(h_lo_lp2, h_lo_lp2);
            let h_lo_hp2 = lo_hp.eval(w);
            let h_lo_hp4 = c_mul(h_lo_hp2, h_lo_hp2);
            let h_hi_lp2 = hi_lp.eval(w);
            let h_hi_lp4 = c_mul(h_hi_lp2, h_hi_lp2);
            let h_hi_hp2 = hi_hp.eval(w);
            let h_hi_hp4 = c_mul(h_hi_hp2, h_hi_hp2);
            let h_hi_ap = hi_ap.eval(w);

            let h_band_base = if complementary {
                [
                    h_lo_lp2,
                    (h_hi_lp2.0 - h_lo_lp2.0, h_hi_lp2.1 - h_lo_lp2.1),
                    (1. - h_hi_lp2.0, -h_hi_lp2.1),
                ]
            } else {
                [
                    c_mul(h_lo_lp4, h_hi_ap),
                    c_mul(h_lo_hp4, h_hi_lp4),
                    c_mul(h_lo_hp4, h_hi_hp4),
                ]
            };
            let mut h_band = [(0.0, 0.0); 3];
            for b in 0..3 {
                let h_svf = eval_svf_complex(
                    w,
                    sr,
                    f64::from(band_cutoffs[b]),
                    f64::from(band_qs[b]),
                    band_modes[b],
                );
                h_band[b] = c_scale(c_mul(h_band_base[b], h_svf), gains[b]);
            }

            let sum_wet = (
                h_band[0].0 + h_band[1].0 + h_band[2].0,
                h_band[0].1 + h_band[1].1 + h_band[2].1,
            );
            let dry = if aligned && !complementary {
                h_band_base
                    .into_iter()
                    .fold((0., 0.), |(r, i), (a, b)| (r + a, i + b))
            } else {
                (1., 0.)
            };
            let h_tot = (
                (1.0 - mix) * dry.0 + mix * sum_wet.0,
                (1.0 - mix) * dry.1 + mix * sum_wet.1,
            );

            low_pts.push((nx, mag_to_db(c_abs(h_band[0]))));
            mid_pts.push((nx, mag_to_db(c_abs(h_band[1]))));
            high_pts.push((nx, mag_to_db(c_abs(h_band[2]))));
            total_pts.push((nx, mag_to_db(c_abs(h_tot))));
        }

        MultibandResponse {
            low: low_pts,
            mid: mid_pts,
            high: high_pts,
            total: total_pts,
        }
    }

    fn target_xovers(&self) -> (f64, f64) {
        let max_lo = (self.sample_rate * 0.40).min(1_000.0);
        let lo = f64::from(self.values[LOW_XOVER.0 as usize]).clamp(40.0, max_lo);
        let max_hi = (self.sample_rate * 0.45).min(12_000.0);
        let min_hi = (lo * 1.25).min(max_hi);
        let hi = f64::from(self.values[HIGH_XOVER.0 as usize]).clamp(min_hi, max_hi);
        (lo, hi)
    }

    fn band_targets(&self, band: usize) -> (usize, f64, f64, f64) {
        let base = 3 + band * 4;
        let mode = (self.values[base].round() as usize).min(MODE_COUNT - 1);
        let cutoff =
            f64::from(self.values[base + 1]).clamp(20.0, (self.sample_rate * 0.45).max(20.0));
        let q = f64::from(self.values[base + 2]).clamp(0.5, 12.0);
        let gain = db_to_lin_kill(f64::from(self.values[base + 3]));
        (mode, cutoff, q, gain)
    }
}

impl Primitive for MultibandFilter {
    fn set_v3(&mut self, active: bool) {
        if self.v3 != active {
            self.v3 = active;
            self.reset();
        }
    }

    fn set_v2(&mut self, active: bool) {
        if active != self.v2 {
            self.v2 = active;
            self.phase_blend = None;
        }
    }
    fn info(&self) -> &'static PrimitiveInfo {
        &INFO
    }

    fn parameter(&self, parameter: ParameterId) -> Result<f32, PrimitiveError> {
        self.values
            .get(parameter.0 as usize)
            .copied()
            .ok_or(PrimitiveError::UnknownParameter(parameter))
    }

    fn set_parameter(&mut self, parameter: ParameterId, value: f32) -> Result<(), PrimitiveError> {
        Self::validate(parameter, value)?;
        self.values[parameter.0 as usize] = value;
        Ok(())
    }

    fn prepare(&mut self, specification: ProcessSpec) {
        self.sample_rate = specification.sample_rate().max(8_000.0);
        // ~7 ms smoothing constant: fast and musical, free of zipper noise on aggressive sweeps.
        self.slew = 1.0 - (-1.0 / (self.sample_rate * 0.007)).exp();
        self.reset();
    }

    fn process_silence(&mut self, _frames: usize) -> bool {
        super::silent_fixed_point(self)
    }

    fn process(&mut self, frames: &mut [StereoFrame]) {
        if self.bypassed || frames.is_empty() {
            return;
        }
        let (target_lo_x, target_hi_x) = self.target_xovers();
        let target_mix = (f64::from(self.values[MIX.0 as usize]) / 100.0).clamp(0.0, 1.0);
        let solo_mode = (self.values[SOLO.0 as usize].round() as usize).min(SOLO_HIGH);

        let target_bands = [
            self.band_targets(0),
            self.band_targets(1),
            self.band_targets(2),
        ];

        let neutral = solo_mode == SOLO_ALL
            && target_bands
                .iter()
                .all(|&(m, _, _, g)| m == MODE_THRU && g == 1.);
        let target = if neutral || target_mix == 0. { 0. } else { 1. };
        let step = 1. / (0.007 * self.sample_rate);
        let lowpass = if self.v3 {
            BiquadCoeffs::lowpass_one
        } else {
            BiquadCoeffs::lowpass_bw2
        };
        let mut lo_lp = lowpass(self.cur_low_xover, self.sample_rate);
        let mut lo_hp = BiquadCoeffs::highpass_bw2(self.cur_low_xover, self.sample_rate);
        let mut hi_lp = lowpass(self.cur_high_xover, self.sample_rate);
        let mut hi_hp = BiquadCoeffs::highpass_bw2(self.cur_high_xover, self.sample_rate);
        let mut hi_ap = BiquadCoeffs::allpass_lr4(self.cur_high_xover, self.sample_rate);
        let mut last_lo_x = self.cur_low_xover;
        let mut last_hi_x = self.cur_high_xover;

        let sr = self.sample_rate;
        let slew = self.slew;

        for frame in frames.iter_mut() {
            self.cur_low_xover += (target_lo_x - self.cur_low_xover) * slew;
            self.cur_high_xover += (target_hi_x - self.cur_high_xover) * slew;
            self.cur_mix += (target_mix - self.cur_mix) * slew;
            if self.v2 && (self.cur_mix - target_mix).abs() < 1e-10 {
                self.cur_mix = target_mix;
            }

            if (self.cur_low_xover - last_lo_x).abs() > 1e-4 {
                lo_lp = lowpass(self.cur_low_xover, sr);
                lo_hp = BiquadCoeffs::highpass_bw2(self.cur_low_xover, sr);
                last_lo_x = self.cur_low_xover;
            }
            if (self.cur_high_xover - last_hi_x).abs() > 1e-4 {
                hi_lp = lowpass(self.cur_high_xover, sr);
                hi_hp = BiquadCoeffs::highpass_bw2(self.cur_high_xover, sr);
                hi_ap = BiquadCoeffs::allpass_lr4(self.cur_high_xover, sr);
                last_hi_x = self.cur_high_xover;
            }

            let mut svf_params = [(0.0_f64, 0.0_f64, 0.0_f64, 0.0_f64); 3];
            for b in 0..3 {
                let (t_mode, t_cutoff, t_q, t_gain) = target_bands[b];
                let t_solo = if solo_mode == SOLO_ALL || solo_mode == b + 1 {
                    1.0
                } else {
                    0.0
                };
                let bs = &mut self.bands[b];
                bs.cutoff += (t_cutoff - bs.cutoff) * slew;
                bs.q += (t_q - bs.q) * slew;
                bs.gain += (t_gain - bs.gain) * slew;
                bs.solo_gain += (t_solo - bs.solo_gain) * slew;
                for (m, w) in bs.mode_weights.iter_mut().enumerate() {
                    let tw = if m == t_mode { 1.0 } else { 0.0 };
                    *w += (tw - *w) * slew;
                }

                let g = (PI * (bs.cutoff / sr).clamp(1e-4, 0.45)).tan();
                let k = 1.0 / bs.q.clamp(0.5, 12.0);
                let a1 = 1.0 / (1.0 + g * (g + k));
                let a2 = g * a1;
                let a3 = g * a2;
                svf_params[b] = (a1, a2, a3, k);
            }

            let dry_g = 1.0 - self.cur_mix;
            let wet_g = self.cur_mix;
            // A neutral split needn't rotate the dry waveform at all.
            // Keep the filters warm. Fade into the aligned pair on edits.
            let blend = self.phase_blend.get_or_insert(target);
            *blend += (target - *blend).clamp(-step, step);

            for ch in 0..2 {
                let dry = f64::from(frame[ch]);
                // For a parallel send, aligning the internal dry branch to
                // LR4 still rotates the *entire* insert against the source.
                // In V3 the three unprocessed bands sum to dry itself.
                let split = if self.v3 {
                    self.crossovers[ch].complementary(dry, &lo_lp, &hi_lp)
                } else {
                    self.crossovers[ch].split(dry, &lo_lp, &lo_hp, &hi_lp, &hi_hp, &hi_ap)
                };

                let mut wet_sum = 0.0;
                for b in 0..3 {
                    let (a1, a2, a3, k) = svf_params[b];
                    let bs = &self.bands[b];
                    let filtered =
                        self.svfs[ch][b].process(split[b], a1, a2, a3, k, &bs.mode_weights);
                    wet_sum += filtered * bs.gain * bs.solo_gain;
                }

                // Both branches must see the crossover phase when blended.
                let out = if self.v3 {
                    dry + wet_g * (wet_sum - dry)
                } else if self.v2 {
                    let aligned = dry_g * split.iter().sum::<f64>() + wet_g * wet_sum;
                    dry + *blend * (aligned - dry)
                } else {
                    dry_g * dry + wet_g * wet_sum
                };
                frame[ch] = flush_denormal(out) as f32;
            }
        }
    }

    fn reset(&mut self) {
        self.phase_blend = None;
        let (lo, hi) = self.target_xovers();
        self.cur_low_xover = lo;
        self.cur_high_xover = hi;
        self.cur_mix = (f64::from(self.values[MIX.0 as usize]) / 100.0).clamp(0.0, 1.0);
        let solo_mode = (self.values[SOLO.0 as usize].round() as usize).min(SOLO_HIGH);
        for b in 0..3 {
            let (mode, cutoff, q, gain) = self.band_targets(b);
            let mut bs = BandSmoothed::new(cutoff, q, 0.0, mode);
            bs.gain = gain;
            bs.solo_gain = if solo_mode == SOLO_ALL || solo_mode == b + 1 {
                1.0
            } else {
                0.0
            };
            self.bands[b] = bs;
        }
        for c in &mut self.crossovers {
            c.reset();
        }
        for ch in &mut self.svfs {
            for svf in ch {
                svf.reset();
            }
        }
    }

    fn is_bypassed(&self) -> bool {
        self.bypassed
    }

    fn set_bypassed(&mut self, bypassed: bool) {
        self.bypassed = bypassed;
    }
}

#[inline]
fn c_mul(a: (f64, f64), b: (f64, f64)) -> (f64, f64) {
    (a.0 * b.0 - a.1 * b.1, a.0 * b.1 + a.1 * b.0)
}

#[inline]
fn c_div(a: (f64, f64), b: (f64, f64)) -> (f64, f64) {
    let denom = (b.0 * b.0 + b.1 * b.1).max(1e-30);
    (
        (a.0 * b.0 + a.1 * b.1) / denom,
        (a.1 * b.0 - a.0 * b.1) / denom,
    )
}

#[inline]
fn c_scale(a: (f64, f64), s: f64) -> (f64, f64) {
    (a.0 * s, a.1 * s)
}

#[inline]
fn c_abs(a: (f64, f64)) -> f64 {
    a.0.hypot(a.1)
}

#[inline]
fn mag_to_db(mag: f64) -> f32 {
    if mag <= 1e-4 {
        -60.0
    } else {
        (20.0 * mag.log10()).clamp(-60.0, 24.0) as f32
    }
}

/// Exact complex transfer function of the Cytomic SVF (bilinear TPT) at angular frequency `w`.
fn eval_svf_complex(w: f64, sr: f64, cutoff: f64, q: f64, mode: usize) -> (f64, f64) {
    if mode == MODE_THRU {
        return (1.0, 0.0);
    }
    let g = (PI * (cutoff / sr).clamp(1e-4, 0.45)).tan();
    let k = 1.0 / q.clamp(0.5, 12.0);
    // In the bilinear transform s = j * tan(w/2)
    let omega = (w * 0.5).tan();
    // Denominator: s^2 + k*g*s + g^2 = (g^2 - omega^2) + j*(k*g*omega)
    let denom = (g * g - omega * omega, k * g * omega);
    let num = match mode {
        MODE_LP => (g * g, 0.0),
        MODE_HP => (-omega * omega, 0.0),
        MODE_BP => (0.0, g * omega),
        MODE_NOTCH => (g * g - omega * omega, 0.0),
        _ => return (1.0, 0.0),
    };
    c_div(num, denom)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine_rms(filter: &mut MultibandFilter, freq: f64, sr: f64) -> f32 {
        filter.reset();
        let n = (sr * 0.4) as usize;
        let mut buf = vec![[0.0_f32; 2]; n];
        for (i, f) in buf.iter_mut().enumerate() {
            let s = (TAU * freq * i as f64 / sr).sin() as f32 * 0.5;
            *f = [s, s];
        }
        filter.process(&mut buf);
        let tail = &buf[n / 2..];
        let sum: f64 = tail.iter().map(|f| f64::from(f[0]) * f64::from(f[0])).sum();
        (sum / tail.len() as f64).sqrt() as f32
    }

    #[test]
    fn neutral_thru_lr4_crossover_sums_flat_across_spectrum() {
        let sr = 48_000.0;
        let mut f = MultibandFilter::new(ProcessSpec::new(sr).unwrap());
        let expected = 0.5_f32 / std::f32::consts::SQRT_2;
        for freq in [60.0, 200.0, 800.0, 2_400.0, 8_000.0] {
            let rms = sine_rms(&mut f, freq, sr);
            assert!(
                (rms - expected).abs() < 0.008,
                "Neutral LR4 crossover deviated at {freq} Hz: got {rms}, expected {expected}"
            );
        }
    }

    #[test]
    fn solo_and_per_band_filtering_isolate_and_shape_bands_independently() {
        let sr = 48_000.0;
        let mut f = MultibandFilter::new(ProcessSpec::new(sr).unwrap());
        f.set_parameter(LOW_XOVER, 250.0).unwrap();
        f.set_parameter(HIGH_XOVER, 2_500.0).unwrap();
        // Solo Low: 80 Hz passes strongly, 6 kHz is heavily attenuated.
        f.set_parameter(SOLO, SOLO_LOW as f32).unwrap();
        let rms_lo = sine_rms(&mut f, 80.0, sr);
        let rms_hi = sine_rms(&mut f, 6_000.0, sr);
        assert!(rms_lo > 0.30, "80 Hz should pass in Solo Low: {rms_lo}");
        assert!(
            rms_hi < 0.01,
            "6 kHz should be rejected in Solo Low: {rms_hi}"
        );

        // Return to All and set High to LP at 2000 Hz: 80 Hz and 800 Hz stay intact, 10 kHz attenuated.
        f.set_parameter(SOLO, SOLO_ALL as f32).unwrap();
        f.set_parameter(HIGH_MODE, MODE_LP as f32).unwrap();
        f.set_parameter(HIGH_CUTOFF, 2_000.0).unwrap();
        let rms_mid = sine_rms(&mut f, 800.0, sr);
        let rms_10k = sine_rms(&mut f, 10_000.0, sr);
        assert!(rms_mid > 0.30, "Mid band should stay intact: {rms_mid}");
        assert!(rms_10k < 0.04, "High band LP should cut 10 kHz: {rms_10k}");
    }

    #[test]
    fn multiband_filter_is_partition_invariant() {
        let spec = ProcessSpec::new(48_000.0).unwrap();
        let mut whole = MultibandFilter::new(spec);
        let mut chunked = MultibandFilter::new(spec);
        for d in [&mut whole, &mut chunked] {
            d.set_parameter(LOW_MODE, MODE_LP as f32).unwrap();
            d.set_parameter(LOW_CUTOFF, 140.0).unwrap();
            d.set_parameter(LOW_Q, 3.0).unwrap();
            d.set_parameter(MID_MODE, MODE_BP as f32).unwrap();
            d.set_parameter(MID_CUTOFF, 1_100.0).unwrap();
            d.set_parameter(HIGH_MODE, MODE_NOTCH as f32).unwrap();
            d.set_parameter(HIGH_CUTOFF, 5_000.0).unwrap();
            d.set_parameter(MIX, 80.0).unwrap();
            d.reset();
        }
        let mut a: Vec<StereoFrame> = (0..1024)
            .map(|i| {
                let t = i as f32 / 48_000.0;
                let s = (t * 90.0 * std::f32::consts::TAU).sin() * 0.3
                    + (t * 1_100.0 * std::f32::consts::TAU).sin() * 0.3
                    + (t * 5_500.0 * std::f32::consts::TAU).sin() * 0.2;
                [s, s * 0.8]
            })
            .collect();
        let mut b = a.clone();
        whole.process(&mut a);
        let mut off = 0;
        for &len in &[13, 64, 199, 311, 437] {
            chunked.process(&mut b[off..off + len]);
            off += len;
        }
        for (i, (x, y)) in a.iter().zip(&b).enumerate() {
            assert!(
                (x[0] - y[0]).abs() < 1e-6 && (x[1] - y[1]).abs() < 1e-6,
                "Mismatch at frame {i}: {x:?} vs {y:?}"
            );
        }
    }

    #[test]
    fn bundled_lua_descriptor_parses_and_builds_device() {
        let src = include_str!("../../assets/scripts/components/audio/multiband_filter.lua");
        let desc = crate::scripting::audio_components::parse(src)
            .expect("multiband_filter.lua must validate");
        assert_eq!(desc.id, "hay.fx.multiband_filter");
        assert_eq!(
            desc.controls.iter().filter(|c| !c.sound_switch()).count(),
            16
        );
        assert!(desc.controls.last().unwrap().sound_switch());
        let spec = ProcessSpec::new(48_000.0).unwrap();
        let _dev = crate::devices::audio_component::AudioComponentDevice::new(
            std::sync::Arc::new(desc),
            spec,
        )
        .expect("AudioComponentDevice must instantiate without error");
    }
}
