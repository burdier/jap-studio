//! 3-band OTT multiband compressor (Upward + Downward) with Linkwitz-Riley LR4 crossover.
//! Legacy crossover has flat summed magnitude but frequency-dependent phase.
mod dynamic;
mod parameters;
use super::{
    ParameterId, Primitive, PrimitiveError, PrimitiveInfo, ProcessSpec, SignalProperty, StereoFrame,
};
use parameters::PARAMETERS;

pub const DEPTH: ParameterId = ParameterId(0);
pub const TIME: ParameterId = ParameterId(1);
pub const IN_GAIN: ParameterId = ParameterId(2);
pub const OUT_GAIN: ParameterId = ParameterId(3);
pub const LOW_GAIN: ParameterId = ParameterId(4);
pub const MID_GAIN: ParameterId = ParameterId(5);
pub const HIGH_GAIN: ParameterId = ParameterId(6);
pub const UPWARD: ParameterId = ParameterId(7);
pub const DOWNWARD: ParameterId = ParameterId(8);
pub const OUTPUT: ParameterId = ParameterId(9);

static INFO: PrimitiveInfo = PrimitiveInfo {
    id: "elevate.dynamics.ott",
    name: "OTT Multiband",
    properties: &[SignalProperty::Amplitude, SignalProperty::Timbre],
    parameters: &PARAMETERS,
};

const LOW_CROSSOVER_HZ: f32 = 120.0;
const HIGH_CROSSOVER_HZ: f32 = 2_500.0;

#[derive(Clone, Copy, Default, PartialEq)]
struct Biquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1: f32,
    z2: f32,
}

impl Biquad {
    fn lowpass_bw2(fc: f32, sr: f32) -> Self {
        let w0 = std::f32::consts::TAU * (fc / sr).clamp(1e-4, 0.45);
        let c = w0.cos();
        let alpha = w0.sin() / std::f32::consts::SQRT_2;
        let inv = 1.0 / (1.0 + alpha);
        Self {
            b0: ((1.0 - c) * 0.5) * inv,
            b1: (1.0 - c) * inv,
            b2: ((1.0 - c) * 0.5) * inv,
            a1: (-2.0 * c) * inv,
            a2: (1.0 - alpha) * inv,
            z1: 0.0,
            z2: 0.0,
        }
    }

    fn highpass_bw2(fc: f32, sr: f32) -> Self {
        let w0 = std::f32::consts::TAU * (fc / sr).clamp(1e-4, 0.45);
        let c = w0.cos();
        let alpha = w0.sin() / std::f32::consts::SQRT_2;
        let inv = 1.0 / (1.0 + alpha);
        Self {
            b0: ((1.0 + c) * 0.5) * inv,
            b1: -(1.0 + c) * inv,
            b2: ((1.0 + c) * 0.5) * inv,
            a1: (-2.0 * c) * inv,
            a2: (1.0 - alpha) * inv,
            z1: 0.0,
            z2: 0.0,
        }
    }

    /// 2nd-order all-pass whose phase response exactly matches an LR4 crossover at `fc`.
    fn allpass_lr4(fc: f32, sr: f32) -> Self {
        let w0 = std::f32::consts::TAU * (fc / sr).clamp(1e-4, 0.45);
        let c = w0.cos();
        let alpha = w0.sin() / std::f32::consts::SQRT_2;
        let inv = 1.0 / (1.0 + alpha);
        Self {
            b0: (1.0 - alpha) * inv,
            b1: (-2.0 * c) * inv,
            b2: (1.0 + alpha) * inv,
            a1: (-2.0 * c) * inv,
            a2: (1.0 - alpha) * inv,
            z1: 0.0,
            z2: 0.0,
        }
    }

    #[inline]
    fn process(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.z1;
        self.z1 = self.b1 * x - self.a1 * y + self.z2;
        self.z2 = self.b2 * x - self.a2 * y;
        if self.z1.abs() < 1e-24 {
            self.z1 = 0.0;
        }
        if self.z2.abs() < 1e-24 {
            self.z2 = 0.0;
        }
        y
    }

    fn reset(&mut self) {
        self.z1 = 0.0;
        self.z2 = 0.0;
    }
}

#[derive(Clone, Copy, PartialEq)]
struct Lr4BandSplit {
    lp1: Biquad,
    lp2: Biquad,
    hp1: Biquad,
    hp2: Biquad,
}

impl Lr4BandSplit {
    fn new(fc: f32, sr: f32) -> Self {
        Self {
            lp1: Biquad::lowpass_bw2(fc, sr),
            lp2: Biquad::lowpass_bw2(fc, sr),
            hp1: Biquad::highpass_bw2(fc, sr),
            hp2: Biquad::highpass_bw2(fc, sr),
        }
    }

    #[inline]
    fn split(&mut self, x: f32) -> (f32, f32) {
        let low = self.lp2.process(self.lp1.process(x));
        let high = self.hp2.process(self.hp1.process(x));
        (low, high)
    }

    fn reset(&mut self) {
        self.lp1.reset();
        self.lp2.reset();
        self.hp1.reset();
        self.hp2.reset();
    }
}

#[derive(Clone, Copy)]
struct BandSpec {
    above_thresh_db: f32,
    above_ratio: f32,
    below_thresh_db: f32,
    below_ratio: f32,
    attack_ms: f32,
    release_ms: f32,
    makeup_db: f32,
}

// Classic Ableton OTT-style thresholds and ratios (Low / Mid / High).
const BAND_SPECS: [BandSpec; 3] = [
    BandSpec {
        above_thresh_db: -33.8,
        above_ratio: 66.7,
        below_thresh_db: -40.8,
        below_ratio: 4.17,
        attack_ms: 47.8,
        release_ms: 282.0,
        makeup_db: 5.2,
    },
    BandSpec {
        above_thresh_db: -30.2,
        above_ratio: 66.7,
        below_thresh_db: -41.8,
        below_ratio: 4.17,
        attack_ms: 22.4,
        release_ms: 282.0,
        makeup_db: 5.7,
    },
    BandSpec {
        above_thresh_db: -35.5,
        above_ratio: 66.7,
        below_thresh_db: -40.8,
        below_ratio: 4.17,
        attack_ms: 13.5,
        release_ms: 132.0,
        makeup_db: 9.8,
    },
];

#[derive(Clone, Copy, PartialEq)]
pub struct Ott {
    sample_rate: f32,
    depth_pct: f32,
    time_pct: f32,
    in_gain_db: f32,
    out_gain_db: f32,
    output_db: f32,
    band_gains_db: [f32; 3],
    upward_pct: f32,
    downward_pct: f32,
    dynamic: dynamic::Dynamic,
    v2: bool,
    v3: bool,
    bypassed: bool,
    // Stereo LR4 crossover with all-pass phase alignment on the low band.
    split_lo: [Lr4BandSplit; 2],
    split_hi: [Lr4BandSplit; 2],
    low_ap: [Biquad; 2],
    // Per-band RMS/Peak envelopes (dB) and meter activity.
    band_env_db: [f32; 3],
    last_band_delta_db: [f32; 3],
    last_activity_db: f32,
}

impl Ott {
    pub const INFO: &'static PrimitiveInfo = &INFO;

    pub fn new(spec: ProcessSpec) -> Self {
        let sr = spec.sample_rate().max(8_000.0) as f32;
        Self {
            sample_rate: sr,
            depth_pct: 50.0,
            time_pct: 100.0,
            in_gain_db: 0.0,
            out_gain_db: 0.0,
            output_db: 0.0,
            band_gains_db: [0.0; 3],
            upward_pct: 100.0,
            downward_pct: 100.0,
            dynamic: Default::default(),
            v2: false,
            v3: false,
            bypassed: false,
            split_lo: [Lr4BandSplit::new(LOW_CROSSOVER_HZ, sr); 2],
            split_hi: [Lr4BandSplit::new(HIGH_CROSSOVER_HZ, sr); 2],
            low_ap: [Biquad::allpass_lr4(HIGH_CROSSOVER_HZ, sr); 2],
            band_env_db: [-90.0; 3],
            last_band_delta_db: [0.0; 3],
            last_activity_db: 0.0,
        }
    }

    fn rebuild_filters(&mut self) {
        let sr = self.sample_rate.max(8_000.0);
        self.split_lo = [Lr4BandSplit::new(LOW_CROSSOVER_HZ, sr); 2];
        self.split_hi = [Lr4BandSplit::new(HIGH_CROSSOVER_HZ, sr); 2];
        self.low_ap = [Biquad::allpass_lr4(HIGH_CROSSOVER_HZ, sr); 2];
    }

    #[inline]
    fn band_gain_delta_db(
        down_env_db: f32,
        up_env_db: f32,
        spec: BandSpec,
        up_amt: f32,
        down_amt: f32,
    ) -> f32 {
        // Soft gate near the silence floor (-66..-54 dBFS) to avoid amplifying background noise.
        if down_env_db <= -66.0 {
            return 0.0;
        }
        let down_db = if down_env_db > spec.above_thresh_db {
            let over = down_env_db - spec.above_thresh_db;
            let compressed = over * (1.0 - 1.0 / spec.above_ratio);
            -compressed * down_amt
        } else {
            0.0
        };
        let up_db = if up_env_db < spec.below_thresh_db {
            let under = spec.below_thresh_db - up_env_db;
            let boost = (under * (1.0 - 1.0 / spec.below_ratio)).min(18.0);
            let gate = ((up_env_db + 66.0) / 12.0).clamp(0.0, 1.0);
            boost * up_amt * gate
        } else {
            0.0
        };
        (down_db + up_db + spec.makeup_db * 0.5 * (up_amt.max(down_amt))).clamp(-28.0, 22.0)
    }

    fn run_block(&mut self, frames: &mut [StereoFrame]) {
        if self.bypassed || frames.is_empty() {
            self.last_activity_db = 0.0;
            self.last_band_delta_db = [0.0; 3];
            return;
        }
        if self.v2 {
            return self.modern(frames);
        }
        let sr = self.sample_rate.max(8_000.0);
        let depth = (self.depth_pct / 100.0).clamp(0.0, 1.0);
        let dry_mix = 1.0 - depth;
        let time_scale = (self.time_pct / 100.0).clamp(0.1, 4.0);
        let in_lin = 10.0_f32.powf(self.in_gain_db / 20.0);
        let out_lin = 10.0_f32.powf(self.out_gain_db / 20.0);
        let up_amt = (self.upward_pct / 100.0).clamp(0.0, 1.0);
        let down_amt = (self.downward_pct / 100.0).clamp(0.0, 1.0);

        let mut atk_c = [0.0_f32; 3];
        let mut rel_c = [0.0_f32; 3];
        let mut band_trim = [1.0_f32; 3];
        for b in 0..3 {
            let atk_s = (BAND_SPECS[b].attack_ms * time_scale * 0.001).max(0.0005);
            let rel_s = (BAND_SPECS[b].release_ms * time_scale * 0.001).max(0.005);
            atk_c[b] = (-1.0 / (atk_s * sr)).exp();
            rel_c[b] = (-1.0 / (rel_s * sr)).exp();
            band_trim[b] = 10.0_f32.powf(self.band_gains_db[b] / 20.0);
        }

        let mut peak_band = [0.0_f32; 3];
        for frame in frames.iter_mut() {
            let dry_l = frame[0];
            let dry_r = frame[1];
            let in_l = dry_l * in_lin;
            let in_r = dry_r * in_lin;

            // Cascaded LR4 crossover with all-pass compensation for Low for flat summed magnitude.
            let (low_l_raw, midhi_l) = self.split_lo[0].split(in_l);
            let (low_r_raw, midhi_r) = self.split_lo[1].split(in_r);
            let low_l = self.low_ap[0].process(low_l_raw);
            let low_r = self.low_ap[1].process(low_r_raw);
            let (mid_l, high_l) = self.split_hi[0].split(midhi_l);
            let (mid_r, high_r) = self.split_hi[1].split(midhi_r);

            let bands_l = [low_l, mid_l, high_l];
            let bands_r = [low_r, mid_r, high_r];

            let mut sum_l = 0.0_f32;
            let mut sum_r = 0.0_f32;
            for b in 0..3 {
                let mag = bands_l[b].abs().max(bands_r[b].abs());
                let level_db = if mag <= 3.16e-5 {
                    -90.0
                } else {
                    (20.0 * mag.log10()).max(-90.0)
                };
                let coeff = if level_db > self.band_env_db[b] {
                    atk_c[b]
                } else {
                    rel_c[b]
                };
                self.band_env_db[b] = level_db + (self.band_env_db[b] - level_db) * coeff;

                let up_env_db = self.band_env_db[b].max(level_db);
                let delta_db = Self::band_gain_delta_db(
                    self.band_env_db[b],
                    up_env_db,
                    BAND_SPECS[b],
                    up_amt,
                    down_amt,
                );
                if delta_db.abs() > peak_band[b].abs() {
                    peak_band[b] = delta_db;
                }
                let gain = 10.0_f32.powf(delta_db / 20.0) * band_trim[b];
                sum_l += bands_l[b] * gain;
                sum_r += bands_r[b] * gain;
            }

            // When Depth = 0%, blend cleanly with the dry signal (with output trim if adjusted).
            let wet_l = sum_l * out_lin;
            let wet_r = sum_r * out_lin;
            frame[0] = dry_l * dry_mix + wet_l * depth;
            frame[1] = dry_r * dry_mix + wet_r * depth;
        }

        self.last_band_delta_db = peak_band;
        self.last_activity_db = peak_band
            .into_iter()
            .fold(0.0_f32, |acc, v| if v.abs() > acc.abs() { v } else { acc })
            * depth;
    }
}

impl Primitive for Ott {
    fn set_v2(&mut self, active: bool) {
        if self.v2 != active {
            self.v2 = active;
            self.reset();
        }
    }
    fn set_v3(&mut self, active: bool) {
        self.v3 = active;
    }

    fn info(&self) -> &'static PrimitiveInfo {
        Self::INFO
    }

    fn parameter(&self, parameter: ParameterId) -> Result<f32, PrimitiveError> {
        Ok(match parameter {
            DEPTH => self.depth_pct,
            TIME => self.time_pct,
            IN_GAIN => self.in_gain_db,
            OUT_GAIN => self.out_gain_db,
            OUTPUT => self.output_db,
            LOW_GAIN => self.band_gains_db[0],
            MID_GAIN => self.band_gains_db[1],
            HIGH_GAIN => self.band_gains_db[2],
            UPWARD => self.upward_pct,
            DOWNWARD => self.downward_pct,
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
            DEPTH => self.depth_pct = value,
            TIME => self.time_pct = value,
            IN_GAIN => self.in_gain_db = value,
            OUT_GAIN => self.out_gain_db = value,
            OUTPUT => self.output_db = value,
            LOW_GAIN => self.band_gains_db[0] = value,
            MID_GAIN => self.band_gains_db[1] = value,
            HIGH_GAIN => self.band_gains_db[2] = value,
            UPWARD => self.upward_pct = value,
            DOWNWARD => self.downward_pct = value,
            _ => unreachable!(),
        }
        Ok(())
    }

    fn prepare(&mut self, specification: ProcessSpec) {
        self.sample_rate = specification.sample_rate().max(8_000.0) as f32;
        self.rebuild_filters();
        self.reset();
    }

    fn process_silence(&mut self, _frames: usize) -> bool {
        super::silent_fixed_point(self)
    }

    fn process(&mut self, frames: &mut [StereoFrame]) {
        self.run_block(frames);
        // Output follows the entire wet/dry combination, including at Depth 0%.
        if self.v3 && !self.bypassed && self.output_db != 0. {
            let out = 10_f32.powf(self.output_db / 20.);
            for x in frames.iter_mut().flatten() {
                *x *= out;
            }
        }
    }

    fn band_change_db(&self) -> Option<[f32; 3]> {
        Some(if self.v2 {
            self.last_band_delta_db
        } else {
            self.last_band_delta_db.map(|v| v * self.depth_pct * 0.01)
        })
    }
    fn gain_reduction_db(&self) -> f32 {
        self.last_activity_db
    }

    fn reset(&mut self) {
        for s in &mut self.split_lo {
            s.reset();
        }
        for s in &mut self.split_hi {
            s.reset();
        }
        for ap in &mut self.low_ap {
            ap.reset();
        }
        self.dynamic = Default::default();
        self.band_env_db = [-90.0; 3];
        self.last_band_delta_db = [0.0; 3];
        self.last_activity_db = 0.0;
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

    fn rms(frames: &[StereoFrame]) -> f32 {
        let s: f32 = frames.iter().map(|f| f[0] * f[0]).sum();
        (s / frames.len().max(1) as f32).sqrt()
    }

    #[test]
    fn output_is_post_depth_and_wet_trim_keeps_its_original_law() {
        let mut ott = Ott::new(ProcessSpec::new(48_000.).unwrap());
        ott.set_v2(true);
        ott.set_parameter(UPWARD, 0.).unwrap();
        ott.set_parameter(DOWNWARD, 0.).unwrap();
        ott.set_parameter(OUT_GAIN, -6.).unwrap();
        ott.set_parameter(OUTPUT, 6.).unwrap();
        ott.set_parameter(DEPTH, 0.).unwrap();
        let mut legacy = [[0.25; 2]; 16];
        ott.process(&mut legacy);
        assert_eq!(legacy, [[0.25; 2]; 16], "V2 ignores V3 Output");
        ott.set_v3(true);
        for depth in [0., 25., 50., 100.] {
            ott.set_parameter(DEPTH, depth).unwrap();
            let mut frames = [[0.25, -0.25]; 1024];
            ott.process(&mut frames);
            let want = 6. * (1. - 0.01 * depth);
            for [l, r] in frames {
                assert!((20. * (l / 0.25).log10() - want).abs() < 0.001);
                assert_eq!(l, -r);
            }
        }
        ott.set_bypassed(true);
        let mut dry = [[0.2; 2]];
        ott.process(&mut dry);
        assert_eq!(dry, [[0.2; 2]]);
    }

    #[test]
    fn lr4_three_band_crossover_sums_flat_across_frequencies() {
        let sr = 48_000.0;
        for &hz in &[60.0_f32, 120.0, 500.0, 2_500.0, 8_000.0] {
            let mut split_lo = Lr4BandSplit::new(LOW_CROSSOVER_HZ, sr);
            let mut split_hi = Lr4BandSplit::new(HIGH_CROSSOVER_HZ, sr);
            let mut low_ap = Biquad::allpass_lr4(HIGH_CROSSOVER_HZ, sr);
            let mut in_sq = 0.0_f32;
            let mut out_sq = 0.0_f32;
            for i in 0..24_000 {
                let x = (std::f32::consts::TAU * hz * i as f32 / sr).sin();
                let (lo_raw, midhi) = split_lo.split(x);
                let lo = low_ap.process(lo_raw);
                let (mid, hi) = split_hi.split(midhi);
                let sum = lo + mid + hi;
                if i >= 12_000 {
                    in_sq += x * x;
                    out_sq += sum * sum;
                }
            }
            let diff_db = 10.0 * (out_sq / in_sq).log10();
            assert!(
                diff_db.abs() < 0.25,
                "LR4 crossover at {hz} Hz did not sum flat: {diff_db:+.2} dB"
            );
        }
    }

    #[test]
    fn ott_boosts_quiet_signal_compresses_loud_and_keeps_silence_clean() {
        let spec = ProcessSpec::new(48_000.0).unwrap();

        // 1. Pure silence must stay at 0.0 (no noise boost).
        let mut ott = Ott::new(spec);
        ott.set_parameter(DEPTH, 100.0).unwrap();
        let mut silence = vec![[0.0, 0.0]; 4096];
        ott.process(&mut silence);
        assert_eq!(rms(&silence), 0.0);

        // 2. Quiet signal (-48 dBFS) should receive Upward compression.
        ott.reset();
        let mut quiet: Vec<StereoFrame> = (0..12_000)
            .map(|i| {
                let s = 0.004 * (std::f32::consts::TAU * 600.0 * i as f32 / 48_000.0).sin();
                [s, s]
            })
            .collect();
        let quiet_in = rms(&quiet[6_000..]);
        ott.process(&mut quiet);
        assert!(
            rms(&quiet[6_000..]) > quiet_in * 1.8,
            "OTT upward should boost quiet signal"
        );

        // 3. Loud signal (-3 dBFS) should receive Downward compression.
        ott.reset();
        let mut loud: Vec<StereoFrame> = (0..12_000)
            .map(|i| {
                let s = 0.7 * (std::f32::consts::TAU * 600.0 * i as f32 / 48_000.0).sin();
                [s, s]
            })
            .collect();
        let loud_in = rms(&loud[6_000..]);
        ott.process(&mut loud);
        assert!(
            rms(&loud[6_000..]) < loud_in * 0.5,
            "OTT downward should attenuate loud signal"
        );
    }

    #[test]
    fn ott_is_partition_invariant() {
        let spec = ProcessSpec::new(48_000.0).unwrap();
        let mut a = Ott::new(spec);
        let mut b = Ott::new(spec);
        for o in [&mut a, &mut b] {
            o.set_parameter(DEPTH, 80.0).unwrap();
            o.set_parameter(HIGH_GAIN, 3.0).unwrap();
        }
        let mut whole: Vec<StereoFrame> = (0..2048)
            .map(|i| {
                let t = i as f32 / 48_000.0;
                let s = 0.25 * (std::f32::consts::TAU * 90.0 * t).sin()
                    + 0.15 * (std::f32::consts::TAU * 4200.0 * t).sin();
                [s, s * 0.8]
            })
            .collect();
        let mut split = whole.clone();
        a.process(&mut whole);
        for chunk in split.chunks_mut(53) {
            b.process(chunk);
        }
        assert_eq!(whole, split);
    }

    #[test]
    fn ott_loud_transient_after_silence_does_not_explode_upward() {
        let spec = ProcessSpec::new(48_000.0).unwrap();
        let mut ott = Ott::new(spec);
        ott.set_parameter(DEPTH, 100.0).unwrap();
        // Silence followed by a 0 dBFS transient should not trigger +18 dB upward boost.
        let mut frames = vec![[0.0, 0.0]; 1024];
        frames.extend((0..1024).map(|i| {
            let s = 0.9 * (std::f32::consts::TAU * 120.0 * i as f32 / 48_000.0).sin();
            [s, s]
        }));
        ott.process(&mut frames);
        let peak = frames[1024..]
            .iter()
            .map(|f| f[0].abs().max(f[1].abs()))
            .fold(0.0_f32, f32::max);
        assert!(
            peak < 2.0,
            "OTT blasted loud onset with upward boost: peak={peak}"
        );
    }
}
