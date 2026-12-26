//! Hay Utility Pro: Gain (dB), Mid/Side Width (0–200%), LR4 Bass Mono, Balance, L/R Phase, and DC Filter.
//! Zero RT allocations; deterministic in live Play and offline Export.
use super::{
    ParameterId, ParameterSpec, Primitive, PrimitiveError, PrimitiveInfo, ProcessSpec,
    SignalProperty, StereoFrame,
};

pub const GAIN: ParameterId = ParameterId(0);
pub const WIDTH: ParameterId = ParameterId(1);
pub const BASS_MONO: ParameterId = ParameterId(2);
pub const BASS_FREQ: ParameterId = ParameterId(3);
pub const BALANCE: ParameterId = ParameterId(4);
pub const PHASE: ParameterId = ParameterId(5);
pub const DC_FILTER: ParameterId = ParameterId(6);

const PARAMETERS: [ParameterSpec; 7] = [
    ParameterSpec {
        id: GAIN,
        key: "gain",
        name: "Gain",
        unit: "dB",
        min: -60.0,
        max: 24.0,
        default: 0.0,
    },
    ParameterSpec {
        id: WIDTH,
        key: "width",
        name: "Width",
        unit: "%",
        min: 0.0,
        max: 200.0,
        default: 100.0,
    },
    ParameterSpec {
        id: BASS_MONO,
        key: "bass_mono",
        name: "Bass Mono",
        unit: "mode",
        min: 0.0,
        max: 1.0,
        default: 0.0,
    },
    ParameterSpec {
        id: BASS_FREQ,
        key: "bass_freq",
        name: "Bass Freq",
        unit: "Hz",
        min: 50.0,
        max: 300.0,
        default: 120.0,
    },
    ParameterSpec {
        id: BALANCE,
        key: "balance",
        name: "Balance",
        unit: "%",
        min: -100.0,
        max: 100.0,
        default: 0.0,
    },
    ParameterSpec {
        id: PHASE,
        key: "phase",
        name: "Phase",
        unit: "mode",
        min: 0.0,
        max: 3.0,
        default: 0.0,
    },
    ParameterSpec {
        id: DC_FILTER,
        key: "dc_filter",
        name: "DC Filter",
        unit: "mode",
        min: 0.0,
        max: 1.0,
        default: 1.0,
    },
];

static INFO: PrimitiveInfo = PrimitiveInfo {
    id: "elevate.spatial.utility_pro",
    name: "Utility Pro",
    properties: &[
        SignalProperty::Amplitude,
        SignalProperty::Spatial,
        SignalProperty::Phase,
    ],
    parameters: &PARAMETERS,
};

#[derive(Clone, Copy, Default, PartialEq)]
struct HpBiquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1: f32,
    z2: f32,
}

impl HpBiquad {
    fn update(&mut self, fc: f32, sr: f32) {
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
pub struct UtilityPro {
    sample_rate: f32,
    gain_db: f32,
    width_pct: f32,
    bass_mono: bool,
    bass_freq_hz: f32,
    balance_pct: f32,
    phase_mode: u8,
    dc_filter: bool,
    mono_mix: f32,
    polarity: [f32; 2],
    v2: bool,
    v3: bool,
    bypassed: bool,
    // DSP state (zero RT allocations)
    smooth_gain: f32,
    smooth_width: f32,
    smooth_bal_l: f32,
    smooth_bal_r: f32,
    mid_ap: HpBiquad,
    side_hp1: HpBiquad,
    side_hp2: HpBiquad,
    coeff_freq_hz: f32,
    dc_x1: [f32; 2],
    dc_y1: [f32; 2],
}

impl UtilityPro {
    pub const INFO: &'static PrimitiveInfo = &INFO;

    pub fn new(spec: ProcessSpec) -> Self {
        let sr = spec.sample_rate().max(8_000.0) as f32;
        let mut u = Self {
            sample_rate: sr,
            gain_db: 0.0,
            width_pct: 100.0,
            bass_mono: false,
            bass_freq_hz: 120.0,
            balance_pct: 0.0,
            phase_mode: 0,
            dc_filter: true,
            mono_mix: 0.,
            polarity: [1.; 2],
            v2: false,
            v3: false,
            bypassed: false,
            smooth_gain: 1.0,
            smooth_width: 1.0,
            smooth_bal_l: 1.0,
            smooth_bal_r: 1.0,
            mid_ap: HpBiquad::default(),
            side_hp1: HpBiquad::default(),
            side_hp2: HpBiquad::default(),
            coeff_freq_hz: 0.0,
            dc_x1: [0.0; 2],
            dc_y1: [0.0; 2],
        };
        u.sync_bass_mono_coeffs();
        u
    }

    fn sync_bass_mono_coeffs(&mut self) {
        if (self.coeff_freq_hz - self.bass_freq_hz).abs() > 0.05 {
            self.side_hp1.update(self.bass_freq_hz, self.sample_rate);
            self.side_hp2.update(self.bass_freq_hz, self.sample_rate);
            // The LR4 high-pass has the phase of a second-order all-pass.
            // Match it in Mid to prevent a hard-panned source crossing sides.
            self.mid_ap.a1 = self.side_hp1.a1;
            self.mid_ap.a2 = self.side_hp1.a2;
            self.mid_ap.b0 = self.mid_ap.a2;
            self.mid_ap.b1 = self.mid_ap.a1;
            self.mid_ap.b2 = 1.;
            self.coeff_freq_hz = self.bass_freq_hz;
        }
    }

    fn run_block(&mut self, frames: &mut [StereoFrame]) {
        if self.bypassed || frames.is_empty() {
            return;
        }
        self.sync_bass_mono_coeffs();
        let sr = self.sample_rate.max(8_000.0);
        let target_gain = if self.gain_db <= -59.9 {
            0.0
        } else {
            10.0_f32.powf(self.gain_db / 20.0)
        };
        let target_width = (self.width_pct / 100.0).clamp(0.0, 2.0);
        let smooth = (-1.0 / (0.004 * sr)).exp();
        let dc_r = 1.0 - (std::f32::consts::TAU * 5.0 / sr).min(0.1);

        let bal = (self.balance_pct / 100.0).clamp(-1.0, 1.0);
        let bal_l = if bal > 0.0 { 1.0 - bal } else { 1.0 };
        let bal_r = if bal < 0.0 { 1.0 + bal } else { 1.0 };
        let inv_l = if matches!(self.phase_mode, 1 | 3) {
            -1.0
        } else {
            1.0
        };
        let inv_r = if matches!(self.phase_mode, 2 | 3) {
            -1.0
        } else {
            1.0
        };

        for frame in frames.iter_mut() {
            self.smooth_gain = target_gain + (self.smooth_gain - target_gain) * smooth;
            self.smooth_width = target_width + (self.smooth_width - target_width) * smooth;
            self.smooth_bal_l = bal_l + (self.smooth_bal_l - bal_l) * smooth;
            self.smooth_bal_r = bal_r + (self.smooth_bal_r - bal_r) * smooth;

            let mut l = frame[0];
            let mut r = frame[1];

            if self.dc_filter {
                let yl = l - self.dc_x1[0] + dc_r * self.dc_y1[0];
                let yr = r - self.dc_x1[1] + dc_r * self.dc_y1[1];
                self.dc_x1 = [l, r];
                self.dc_y1 = [
                    if yl.abs() < 1e-24 { 0.0 } else { yl },
                    if yr.abs() < 1e-24 { 0.0 } else { yr },
                ];
                l = yl;
                r = yr;
            }

            // Phase inversion before the Mid/Side matrix (useful for fixing mics/samples).
            if self.v2 {
                for (p, t) in self.polarity.iter_mut().zip([inv_l, inv_r]) {
                    *p = t + (*p - t) * smooth;
                    if (*p - t).abs() < 1e-5 {
                        *p = t;
                    }
                }
                l *= self.polarity[0];
                r *= self.polarity[1];
            } else {
                l *= inv_l;
                r *= inv_r;
            }

            // Exact Mid/Side matrix.
            let mut mid = 0.5 * (l + r);
            let mut side = 0.5 * (l - r);
            // Keep Bass Mono filters continuously excited for click-free toggling.
            let side_hp = self.side_hp2.process(self.side_hp1.process(side));
            if self.v2 {
                let goal = if self.bass_mono { 1. } else { 0. };
                self.mono_mix = goal + (self.mono_mix - goal) * smooth;
                if (self.mono_mix - goal).abs() < 1e-5 {
                    self.mono_mix = goal;
                }
                if self.v3 {
                    mid += self.mono_mix * (self.mid_ap.process(mid) - mid);
                }
                side += self.mono_mix * (side_hp - side);
            } else if self.bass_mono {
                side = side_hp;
            }
            side *= self.smooth_width;

            frame[0] = (mid + side) * self.smooth_gain * self.smooth_bal_l;
            frame[1] = (mid - side) * self.smooth_gain * self.smooth_bal_r;
        }
    }
}

impl Primitive for UtilityPro {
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
            GAIN => self.gain_db,
            WIDTH => self.width_pct,
            BASS_MONO => {
                if self.bass_mono {
                    1.0
                } else {
                    0.0
                }
            }
            BASS_FREQ => self.bass_freq_hz,
            BALANCE => self.balance_pct,
            PHASE => f32::from(self.phase_mode),
            DC_FILTER => {
                if self.dc_filter {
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
            GAIN => self.gain_db = value,
            WIDTH => self.width_pct = value,
            BASS_MONO => self.bass_mono = value.round() >= 1.0,
            BASS_FREQ => self.bass_freq_hz = value,
            BALANCE => self.balance_pct = value,
            PHASE => self.phase_mode = value.round().clamp(0.0, 3.0) as u8,
            DC_FILTER => self.dc_filter = value.round() >= 1.0,
            _ => unreachable!(),
        }
        Ok(())
    }

    fn prepare(&mut self, specification: ProcessSpec) {
        self.sample_rate = specification.sample_rate().max(8_000.0) as f32;
        self.coeff_freq_hz = 0.0;
        self.sync_bass_mono_coeffs();
        self.reset();
    }

    fn process_silence(&mut self, _frames: usize) -> bool {
        super::silent_fixed_point(self)
    }

    fn process(&mut self, frames: &mut [StereoFrame]) {
        self.run_block(frames);
    }

    fn reset(&mut self) {
        self.smooth_gain = if self.gain_db <= -59.9 {
            0.0
        } else {
            10.0_f32.powf(self.gain_db / 20.0)
        };
        self.smooth_width = (self.width_pct / 100.0).clamp(0.0, 2.0);
        let bal = (self.balance_pct / 100.0).clamp(-1.0, 1.0);
        self.smooth_bal_l = if bal > 0.0 { 1.0 - bal } else { 1.0 };
        self.smooth_bal_r = if bal < 0.0 { 1.0 + bal } else { 1.0 };
        self.mid_ap.reset();
        self.side_hp1.reset();
        self.side_hp2.reset();
        self.mono_mix = if self.bass_mono { 1. } else { 0. };
        self.polarity = std::array::from_fn(|i| {
            if self.phase_mode & (1 << i) != 0 {
                -1.
            } else {
                1.
            }
        });
        self.dc_x1 = [0.0; 2];
        self.dc_y1 = [0.0; 2];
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

    fn side_rms(frames: &[StereoFrame]) -> f32 {
        let s: f32 = frames
            .iter()
            .map(|f| {
                let side = 0.5 * (f[0] - f[1]);
                side * side
            })
            .sum();
        (s / frames.len().max(1) as f32).sqrt()
    }

    #[test]
    fn width_zero_is_exact_mono_and_bass_mono_collapses_sub_only() {
        let spec = ProcessSpec::new(48_000.0).unwrap();

        // Width = 0% → exact L == R after the smoother settles.
        let mut mono = UtilityPro::new(spec);
        mono.set_parameter(WIDTH, 0.0).unwrap();
        mono.reset();
        let mut stereo: Vec<StereoFrame> =
            (0..1024).map(|i| [0.5, -0.3 + i as f32 * 0.0]).collect();
        mono.process(&mut stereo);
        assert!(side_rms(&stereo[256..]) < 1e-6);

        // Bass Mono @ 150 Hz: stereo sub at 55 Hz collapses; stereo treble at 3 kHz is preserved.
        let mut bm = UtilityPro::new(spec);
        bm.set_parameter(BASS_MONO, 1.0).unwrap();
        bm.set_parameter(BASS_FREQ, 150.0).unwrap();
        bm.set_parameter(DC_FILTER, 0.0).unwrap();
        bm.reset();

        let mut sub: Vec<StereoFrame> = (0..16_000)
            .map(|i| {
                let s = 0.6 * (std::f32::consts::TAU * 55.0 * i as f32 / 48_000.0).sin();
                [s, -s]
            })
            .collect();
        let sub_side_in = side_rms(&sub[8_000..]);
        bm.process(&mut sub);
        assert!(
            side_rms(&sub[8_000..]) < sub_side_in * 0.15,
            "Bass Mono should collapse the Side channel at 55 Hz"
        );

        bm.reset();
        let mut air: Vec<StereoFrame> = (0..16_000)
            .map(|i| {
                let s = 0.6 * (std::f32::consts::TAU * 3_000.0 * i as f32 / 48_000.0).sin();
                [s, -s]
            })
            .collect();
        let air_side_in = side_rms(&air[8_000..]);
        bm.process(&mut air);
        assert!(
            side_rms(&air[8_000..]) > air_side_in * 0.96,
            "Bass Mono must preserve stereo at 3 kHz"
        );
    }

    #[test]
    fn phase_invert_and_dc_blocker_work_and_are_partition_invariant() {
        let spec = ProcessSpec::new(48_000.0).unwrap();
        let mut inv = UtilityPro::new(spec);
        inv.set_parameter(PHASE, 1.0).unwrap(); // Inv L
        inv.set_parameter(DC_FILTER, 0.0).unwrap();
        inv.reset();
        let mut one = vec![[0.4, 0.2]; 64];
        inv.process(&mut one);
        assert!((one[32][0] + 0.4).abs() < 1e-5);
        assert!((one[32][1] - 0.2).abs() < 1e-5);

        let mut a = UtilityPro::new(spec);
        let mut b = UtilityPro::new(spec);
        for u in [&mut a, &mut b] {
            u.set_parameter(BASS_MONO, 1.0).unwrap();
            u.set_parameter(WIDTH, 140.0).unwrap();
            u.set_parameter(DC_FILTER, 1.0).unwrap();
        }
        let mut whole: Vec<StereoFrame> = (0..2048)
            .map(|i| {
                let s = 0.3 * (std::f32::consts::TAU * 200.0 * i as f32 / 48_000.0).sin() + 0.2;
                [s, -s * 0.5]
            })
            .collect();
        let mut split = whole.clone();
        a.process(&mut whole);
        for chunk in split.chunks_mut(47) {
            b.process(chunk);
        }
        assert_eq!(whole, split);
    }
}
