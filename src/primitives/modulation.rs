//! Hay Mod: 3-in-1 stereo Chorus, Flanger, and Phaser with Tempo Sync, quadrature L/R phase,
//! bipolar feedback, and analog damping. Zero RT allocations, denormal-free, block-size invariant.
use super::{
    ParameterId, ParameterSpec, Primitive, PrimitiveError, PrimitiveInfo, ProcessSpec,
    SignalProperty, StereoFrame,
};

pub const MODE: ParameterId = ParameterId(0);
pub const SYNC: ParameterId = ParameterId(1);
pub const RATE_HZ: ParameterId = ParameterId(2);
pub const RATE_DIV: ParameterId = ParameterId(3);
pub const DEPTH: ParameterId = ParameterId(4);
pub const FEEDBACK: ParameterId = ParameterId(5);
pub const STEREO: ParameterId = ParameterId(6);
pub const WARMTH: ParameterId = ParameterId(7);
pub const MIX: ParameterId = ParameterId(8);

pub const MODE_CHORUS: u8 = 0;
pub const MODE_FLANGER: u8 = 1;
pub const MODE_PHASER: u8 = 2;

/// Musical divisions for Tempo Sync mode (`4 bars` .. `1/32`).
pub const MOD_DIVISIONS: [(&str, f64); 8] = [
    ("4 bars", 16.0),
    ("2 bars", 8.0),
    ("1 bar", 4.0),
    ("1/2", 2.0),
    ("1/4", 1.0),
    ("1/8", 0.5),
    ("1/16", 0.25),
    ("1/32", 0.125),
];

pub fn division_beats(index: u8) -> f64 {
    MOD_DIVISIONS
        .get(usize::from(index))
        .map_or(4.0, |&(_, b)| b)
}

pub fn division_label(index: u8) -> &'static str {
    MOD_DIVISIONS
        .get(usize::from(index))
        .map_or("1 bar", |&(l, _)| l)
}

/// 50 ms at 192 kHz = 9600 samples (sufficient for Chorus + Flanger at any SR).
const MAX_MOD_DELAY: usize = 12_288;
const PHASER_STAGES: usize = 6;

const PARAMETERS: [ParameterSpec; 9] = [
    ParameterSpec {
        id: MODE,
        key: "mode",
        name: "Mode",
        unit: "type",
        min: 0.0,
        max: 2.0,
        default: 0.0,
    },
    ParameterSpec {
        id: SYNC,
        key: "sync",
        name: "Tempo",
        unit: "type",
        min: 0.0,
        max: 1.0,
        default: 0.0,
    },
    ParameterSpec {
        id: RATE_HZ,
        key: "rate_hz",
        name: "Rate",
        unit: "Hz",
        min: 0.05,
        max: 12.0,
        default: 0.8,
    },
    ParameterSpec {
        id: RATE_DIV,
        key: "rate_div",
        name: "Sync",
        unit: "type",
        min: 0.0,
        max: 7.0,
        default: 2.0,
    },
    ParameterSpec {
        id: DEPTH,
        key: "depth",
        name: "Depth",
        unit: "%",
        min: 0.0,
        max: 100.0,
        default: 55.0,
    },
    ParameterSpec {
        id: FEEDBACK,
        key: "feedback",
        name: "Feedback",
        unit: "%",
        min: -90.0,
        max: 90.0,
        default: 25.0,
    },
    ParameterSpec {
        id: STEREO,
        key: "stereo",
        name: "Stereo",
        unit: "°",
        min: 0.0,
        max: 180.0,
        default: 90.0,
    },
    ParameterSpec {
        id: WARMTH,
        key: "warmth",
        name: "Warmth",
        unit: "%",
        min: 0.0,
        max: 100.0,
        default: 25.0,
    },
    ParameterSpec {
        id: MIX,
        key: "mix",
        name: "Dry/Wet",
        unit: "%",
        min: 0.0,
        max: 100.0,
        default: 50.0,
    },
];

static INFO: PrimitiveInfo = PrimitiveInfo {
    id: "elevate.modulation.chorus",
    name: "Hay Mod",
    properties: &[
        SignalProperty::Spatial,
        SignalProperty::Time,
        SignalProperty::Phase,
    ],
    parameters: &PARAMETERS,
};

#[derive(Clone, Copy, Default)]
struct AllPass1 {
    zm1: f32,
}

impl AllPass1 {
    #[inline]
    fn process(&mut self, x: f32, a: f32) -> f32 {
        let y = x * (-a) + self.zm1;
        let mut next = y * a + x;
        if next.abs() < 1e-24 {
            next = 0.0;
        }
        self.zm1 = next;
        if y.abs() < 1e-24 { 0.0 } else { y }
    }
}

pub struct ModulationFx {
    sample_rate: f32,
    tempo_bpm: f64,
    transport_beat: Option<f64>,
    internal_beat: f64,
    lfo_phase: f64,
    v2: bool,
    v3: bool,
    bypassed: bool,

    mode: u8,
    sync: bool,
    rate_hz: f32,
    rate_div: u8,
    depth_pct: f32,
    feedback_pct: f32,
    stereo_deg: f32,
    warmth_pct: f32,
    mix_pct: f32,

    // Preallocated DSP state
    buf_l: Box<[f32]>,
    buf_r: Box<[f32]>,
    write_pos: usize,
    ap_l: [AllPass1; PHASER_STAGES],
    ap_r: [AllPass1; PHASER_STAGES],
    fb_state: [f32; 2],
    lp_state: [f32; 2],
    smooth_wet: f32,
    smooth_depth: f32,
}

impl ModulationFx {
    pub const INFO: &'static PrimitiveInfo = &INFO;

    pub fn new(spec: ProcessSpec) -> Self {
        let sr = spec.sample_rate().max(8_000.0) as f32;
        Self {
            sample_rate: sr,
            tempo_bpm: 120.0,
            transport_beat: None,
            internal_beat: 0.0,
            lfo_phase: 0.0,
            v2: false,
            v3: false,
            bypassed: false,
            mode: MODE_CHORUS,
            sync: false,
            rate_hz: 0.8,
            rate_div: 2,
            depth_pct: 55.0,
            feedback_pct: 25.0,
            stereo_deg: 90.0,
            warmth_pct: 25.0,
            mix_pct: 50.0,
            buf_l: vec![0.0; MAX_MOD_DELAY].into_boxed_slice(),
            buf_r: vec![0.0; MAX_MOD_DELAY].into_boxed_slice(),
            write_pos: 0,
            ap_l: [AllPass1::default(); PHASER_STAGES],
            ap_r: [AllPass1::default(); PHASER_STAGES],
            fb_state: [0.0; 2],
            lp_state: [0.0; 2],
            smooth_wet: 0.5,
            smooth_depth: 0.55,
        }
    }

    #[inline]
    fn read_linear(buf: &[f32], write_pos: usize, delay_samples: f32) -> f32 {
        let len = buf.len();
        let d = delay_samples.clamp(1.0, (len - 2) as f32);
        let int_part = d.floor() as usize;
        let frac = d - int_part as f32;
        let idx0 = (write_pos + len - int_part) % len;
        let idx1 = (write_pos + len - int_part - 1) % len;
        buf[idx0] + (buf[idx1] - buf[idx0]) * frac
    }
}

impl Primitive for ModulationFx {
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
            MODE => f32::from(self.mode),
            SYNC => {
                if self.sync {
                    1.0
                } else {
                    0.0
                }
            }
            RATE_HZ => self.rate_hz,
            RATE_DIV => f32::from(self.rate_div),
            DEPTH => self.depth_pct,
            FEEDBACK => self.feedback_pct,
            STEREO => self.stereo_deg,
            WARMTH => self.warmth_pct,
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
            MODE => self.mode = value.round().clamp(0.0, 2.0) as u8,
            SYNC => self.sync = value >= 0.5,
            RATE_HZ => self.rate_hz = value,
            RATE_DIV => self.rate_div = value.round().clamp(0.0, 7.0) as u8,
            DEPTH => self.depth_pct = value,
            FEEDBACK => self.feedback_pct = value,
            STEREO => self.stereo_deg = value,
            WARMTH => self.warmth_pct = value,
            MIX => self.mix_pct = value,
            _ => unreachable!(),
        }
        Ok(())
    }

    fn prepare(&mut self, specification: ProcessSpec) {
        self.sample_rate = specification.sample_rate().max(8_000.0) as f32;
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
        if self.bypassed || frames.is_empty() {
            return;
        }
        let read = if self.v2 {
            super::interpolation::read
        } else {
            Self::read_linear
        };
        let sr = self.sample_rate.max(8_000.0);
        let bpm = self.tempo_bpm.clamp(20.0, 360.0);
        let beats_per_sample = (bpm / 60.0) / f64::from(sr);
        let cycle_beats = division_beats(self.rate_div).max(0.125);
        let lfo_inc_hz = f64::from(self.rate_hz) / f64::from(sr);
        let stereo_off = f64::from(self.stereo_deg.clamp(0.0, 180.0)) / 360.0;
        let fb = (self.feedback_pct / 100.0).clamp(-0.9, 0.9);
        // Upper bound on the sum of the chorus returns beyond the first
        // delayed copy, for a coherent tone. Reserve room for that sum.
        let loop_gain = fb.abs() * 0.55;
        let returns = loop_gain / (1. - loop_gain);
        let target_depth = (self.depth_pct / 100.0).clamp(0.0, 1.0);
        let target_wet = (self.mix_pct / 100.0).clamp(0.0, 1.0);
        let smooth = (-1.0 / (0.005 * sr)).exp();

        // Warmth LP cutoff (18 kHz at 0% -> 2.8 kHz at 100%).
        let lp_hz =
            18_000.0 * (2_800.0_f32 / 18_000.0).powf((self.warmth_pct / 100.0).clamp(0.0, 1.0));
        let lp_a = (-std::f32::consts::TAU * (lp_hz / sr).clamp(1e-4, 0.45)).exp();
        let max_d = (MAX_MOD_DELAY - 4) as f32;
        let base_beat = self.transport_beat.unwrap_or(self.internal_beat);
        let len = self.buf_l.len();

        for (i, frame) in frames.iter_mut().enumerate() {
            self.smooth_wet = target_wet + (self.smooth_wet - target_wet) * smooth;
            self.smooth_depth = target_depth + (self.smooth_depth - target_depth) * smooth;

            let phase_l = if self.sync {
                let beat = base_beat + i as f64 * beats_per_sample;
                (beat / cycle_beats).rem_euclid(1.0)
            } else {
                let p = self.lfo_phase;
                self.lfo_phase = (self.lfo_phase + lfo_inc_hz).rem_euclid(1.0);
                p
            };
            let phase_r = (phase_l + stereo_off).rem_euclid(1.0);

            let lfo_l = 0.5 + 0.5 * (phase_l * std::f64::consts::TAU).sin() as f32;
            let lfo_r = 0.5 + 0.5 * (phase_r * std::f64::consts::TAU).sin() as f32;
            let in_l = frame[0];
            let in_r = frame[1];

            let (raw_wl, raw_wr) = match self.mode {
                MODE_PHASER => {
                    // Exponential sweep from 140 Hz to 5.5 kHz across 6 1st-order all-pass stages.
                    let min_f = 140.0_f32;
                    let max_f = (5_500.0_f32).min(sr * 0.4);
                    let f_l = min_f * (max_f / min_f).powf(lfo_l * self.smooth_depth);
                    let f_r = min_f * (max_f / min_f).powf(lfo_r * self.smooth_depth);
                    let tan_l = (std::f32::consts::PI * (f_l / sr).clamp(1e-4, 0.42)).tan();
                    let tan_r = (std::f32::consts::PI * (f_r / sr).clamp(1e-4, 0.42)).tan();
                    let a_l = (1.0 - tan_l) / (1.0 + tan_l);
                    let a_r = (1.0 - tan_r) / (1.0 + tan_r);

                    let mut sl = (in_l + self.fb_state[0] * fb * 0.78).clamp(-4.0, 4.0);
                    let mut sr_s = (in_r + self.fb_state[1] * fb * 0.78).clamp(-4.0, 4.0);
                    for st in 0..PHASER_STAGES {
                        sl = self.ap_l[st].process(sl, a_l);
                        sr_s = self.ap_r[st].process(sr_s, a_r);
                    }
                    self.fb_state[0] = if sl.abs() < 1e-24 { 0.0 } else { sl };
                    self.fb_state[1] = if sr_s.abs() < 1e-24 { 0.0 } else { sr_s };
                    (sl, sr_s)
                }
                MODE_FLANGER => {
                    let min_ms = 0.35_f32;
                    let span_ms = 6.5 * self.smooth_depth;
                    let dl = ((min_ms + lfo_l * span_ms) * 0.001 * sr).clamp(1.0, max_d);
                    let dr = ((min_ms + lfo_r * span_ms) * 0.001 * sr).clamp(1.0, max_d);
                    let tap_l = read(&self.buf_l, self.write_pos, dl);
                    let tap_r = read(&self.buf_r, self.write_pos, dr);
                    let wl = (in_l + tap_l * fb).clamp(-4.0, 4.0);
                    let wr = (in_r + tap_r * fb).clamp(-4.0, 4.0);
                    self.buf_l[self.write_pos] = if wl.abs() < 1e-24 { 0.0 } else { wl };
                    self.buf_r[self.write_pos] = if wr.abs() < 1e-24 { 0.0 } else { wr };
                    self.write_pos = (self.write_pos + 1) % len;
                    (tap_l, tap_r)
                }
                _ => {
                    // MODE_CHORUS: musical 7..22 ms delay with gentle feedback.
                    let base_ms = 7.0_f32;
                    let span_ms = 14.0 * self.smooth_depth;
                    let dl = ((base_ms + lfo_l * span_ms) * 0.001 * sr).clamp(1.0, max_d);
                    let dr = ((base_ms + lfo_r * span_ms) * 0.001 * sr).clamp(1.0, max_d);
                    let tap_l = read(&self.buf_l, self.write_pos, dl);
                    let tap_r = read(&self.buf_r, self.write_pos, dr);
                    let wl = (in_l + tap_l * fb * 0.55).clamp(-4.0, 4.0);
                    let wr = (in_r + tap_r * fb * 0.55).clamp(-4.0, 4.0);
                    self.buf_l[self.write_pos] = if wl.abs() < 1e-24 { 0.0 } else { wl };
                    self.buf_r[self.write_pos] = if wr.abs() < 1e-24 { 0.0 } else { wr };
                    self.write_pos = (self.write_pos + 1) % len;
                    (tap_l, tap_r)
                }
            };

            let lp_l = (1.0 - lp_a) * raw_wl + lp_a * self.lp_state[0];
            let lp_r = (1.0 - lp_a) * raw_wr + lp_a * self.lp_state[1];
            self.lp_state[0] = if lp_l.abs() < 1e-24 { 0.0 } else { lp_l };
            self.lp_state[1] = if lp_r.abs() < 1e-24 { 0.0 } else { lp_r };

            let wet = self.smooth_wet;
            let dry = 1.0 - wet;
            // A moving chorus tap is typically decorrelated from the source.
            // Preserve the mix ratio and both endpoints while restoring the
            // middle of the crossfade. Flanger and phaser rely on cancellation.
            let gain = if self.v3 && self.mode == MODE_CHORUS {
                // At center, half the return enters the mix. Taper this
                // allowance to zero at either endpoint.
                let reserve = 1. + 2. * dry * wet * returns;
                ((dry * dry + wet * wet).sqrt() * reserve).recip().max(1.)
            } else {
                1.
            };
            let out_l = (in_l * dry + self.lp_state[0] * wet) * gain;
            let out_r = (in_r * dry + self.lp_state[1] * wet) * gain;
            frame[0] = if out_l.abs() < 1e-24 { 0.0 } else { out_l };
            frame[1] = if out_r.abs() < 1e-24 { 0.0 } else { out_r };
        }

        let end_beat = base_beat + frames.len() as f64 * beats_per_sample;
        self.internal_beat = end_beat;
        if let Some(ref mut tb) = self.transport_beat {
            *tb = end_beat;
        }
    }

    fn reset(&mut self) {
        self.internal_beat = 0.0;
        self.transport_beat = None;
        self.lfo_phase = 0.0;
        self.buf_l.fill(0.0);
        self.buf_r.fill(0.0);
        self.write_pos = 0;
        self.ap_l = [AllPass1::default(); PHASER_STAGES];
        self.ap_r = [AllPass1::default(); PHASER_STAGES];
        self.fb_state = [0.0; 2];
        self.lp_state = [0.0; 2];
        self.smooth_wet = (self.mix_pct / 100.0).clamp(0.0, 1.0);
        self.smooth_depth = (self.depth_pct / 100.0).clamp(0.0, 1.0);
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
    fn chorus_flanger_and_phaser_process_cleanly_and_widen_mono_source() {
        let spec = ProcessSpec::new(48_000.0).unwrap();
        for mode in [MODE_CHORUS, MODE_FLANGER, MODE_PHASER] {
            let mut m = ModulationFx::new(spec);
            m.set_parameter(MODE, f32::from(mode)).unwrap();
            m.set_parameter(DEPTH, 80.0).unwrap();
            m.set_parameter(STEREO, 90.0).unwrap();
            m.set_parameter(MIX, 50.0).unwrap();
            let mut buf: Vec<StereoFrame> = (0..4096)
                .map(|i| {
                    let s = 0.4 * (std::f32::consts::TAU * 330.0 * i as f32 / 48_000.0).sin();
                    [s, s]
                })
                .collect();
            m.process(&mut buf);
            assert!(buf.iter().flatten().all(|v| v.is_finite()));
            let side_energy: f32 = buf[1024..].iter().map(|f| (f[0] - f[1]).powi(2)).sum();
            assert!(
                side_energy > 0.01,
                "Mode {mode} should create stereo width (L != R)"
            );
        }
    }

    #[test]
    fn chorus_restores_the_center_mix_without_boosting_endpoints_or_other_modes() {
        let render = |v3, mode, mix, feedback| {
            let mut m = ModulationFx::new(ProcessSpec::new(48_000.).unwrap());
            m.set_v2(true);
            m.set_v3(v3);
            m.set_parameter(MODE, mode).unwrap();
            m.set_parameter(MIX, mix).unwrap();
            m.set_parameter(FEEDBACK, feedback).unwrap();
            m.reset();
            let mut frames = vec![[0.; 2]; 4096];
            frames[0] = [0.4, 0.6];
            m.process(&mut frames);
            frames
        };
        for (mode, mix) in [(0., 0.), (0., 100.), (1., 50.), (2., 50.)] {
            assert_eq!(render(true, mode, mix, 25.), render(false, mode, mix, 25.));
        }
        let power = |v3, fb| {
            render(v3, 0., 50., fb)
                .iter()
                .flatten()
                .map(|x| x * x)
                .sum::<f32>()
        };
        let lift = |fb| 10. * (power(true, fb) / power(false, fb)).log10();
        assert!((lift(0.) - 3.01).abs() < 0.01);
        assert!((2.0..2.5).contains(&lift(25.)));
        assert!(lift(80.) < lift(25.));
    }
}
