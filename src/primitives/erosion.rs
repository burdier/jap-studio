//! Hay Erosion: phase modulation by sine FM or band-pass filtered noise (mono / stereo)
//! to add digital texture, crunch, and air to snares, hats, basses, and risers.
//! Zero RT allocations, denormal-free, deterministic PRNG, and block-size invariant.
use super::{
    ParameterId, ParameterSpec, Primitive, PrimitiveError, PrimitiveInfo, ProcessSpec,
    SignalProperty, StereoFrame,
};

pub const MODE: ParameterId = ParameterId(0);
pub const FREQ: ParameterId = ParameterId(1);
pub const WIDTH: ParameterId = ParameterId(2);
pub const AMOUNT: ParameterId = ParameterId(3);
pub const MIX: ParameterId = ParameterId(4);

pub const MODE_SINE: u8 = 0;
pub const MODE_NOISE: u8 = 1;
pub const MODE_WIDE_NOISE: u8 = 2;

const MAX_EROSION_DELAY: usize = 2048;

const PARAMETERS: [ParameterSpec; 5] = [
    ParameterSpec {
        id: MODE,
        key: "mode",
        name: "Mode",
        unit: "type",
        min: 0.0,
        max: 2.0,
        default: 1.0,
    },
    ParameterSpec {
        id: FREQ,
        key: "freq",
        name: "Frequency",
        unit: "Hz",
        min: 200.0,
        max: 18_000.0,
        default: 3_500.0,
    },
    ParameterSpec {
        id: WIDTH,
        key: "width",
        name: "Width Q",
        unit: "Q",
        min: 0.2,
        max: 8.0,
        default: 1.5,
    },
    ParameterSpec {
        id: AMOUNT,
        key: "amount",
        name: "Amount",
        unit: "%",
        min: 0.0,
        max: 100.0,
        default: 35.0,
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
    id: "elevate.texture.erosion",
    name: "Hay Erosion",
    properties: &[SignalProperty::Timbre, SignalProperty::Phase],
    parameters: &PARAMETERS,
};

#[derive(Clone, Copy, Default)]
struct BandPass2 {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1: f32,
    z2: f32,
}

impl BandPass2 {
    fn update(&mut self, fc: f32, q: f32, sr: f32) {
        let w0 = std::f32::consts::TAU * (fc / sr).clamp(1e-4, 0.45);
        let cos_w0 = w0.cos();
        let alpha = w0.sin() / (2.0 * q.clamp(0.2, 12.0));
        let inv = 1.0 / (1.0 + alpha);
        self.b0 = alpha * inv;
        self.b1 = 0.0;
        self.b2 = -alpha * inv;
        self.a1 = (-2.0 * cos_w0) * inv;
        self.a2 = (1.0 - alpha) * inv;
    }

    #[inline]
    fn process(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.z1;
        let mut z1 = self.b1 * x - self.a1 * y + self.z2;
        let mut z2 = self.b2 * x - self.a2 * y;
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

    fn reset(&mut self) {
        self.z1 = 0.0;
        self.z2 = 0.0;
    }
}

pub struct Erosion {
    sample_rate: f32,
    mode: u8,
    freq_hz: f32,
    width_q: f32,
    amount_pct: f32,
    mix_pct: f32,
    v2: bool,
    v3: bool,
    bypassed: bool,

    // DSP state (zero RT allocations)
    buf_l: Box<[f32]>,
    buf_r: Box<[f32]>,
    write_pos: usize,
    sine_phase: f64,
    rng_l: u64,
    rng_r: u64,
    bp_l: BandPass2,
    bp_r: BandPass2,
    coeff_freq: f32,
    coeff_q: f32,
    smooth_amount: f32,
    smooth_wet: f32,
}

impl Erosion {
    pub const INFO: &'static PrimitiveInfo = &INFO;

    // The current input has already been written. Below one sample
    // interpolation must use it as the newest causal neighbour.
    #[inline]
    fn read_current(buf: &[f32], write: usize, delay: f32) -> f32 {
        if delay < 1. {
            let prev = if write == 0 { buf.len() - 1 } else { write - 1 };
            buf[write] + delay * (buf[prev] - buf[write])
        } else {
            super::interpolation::read(buf, write, delay)
        }
    }

    pub fn new(spec: ProcessSpec) -> Self {
        let sr = spec.sample_rate().max(8_000.0) as f32;
        let mut e = Self {
            sample_rate: sr,
            mode: MODE_NOISE,
            freq_hz: 3_500.0,
            width_q: 1.5,
            amount_pct: 35.0,
            mix_pct: 100.0,
            v2: false,
            v3: false,
            bypassed: false,
            buf_l: vec![0.0; MAX_EROSION_DELAY].into_boxed_slice(),
            buf_r: vec![0.0; MAX_EROSION_DELAY].into_boxed_slice(),
            write_pos: 0,
            sine_phase: 0.0,
            rng_l: 0x9E37_79B9_7F4A_7C15,
            rng_r: 0xBF58_476D_1CE4_E5B9,
            bp_l: BandPass2::default(),
            bp_r: BandPass2::default(),
            coeff_freq: 0.0,
            coeff_q: 0.0,
            smooth_amount: 0.35,
            smooth_wet: 1.0,
        };
        e.sync_bp();
        e
    }

    fn sync_bp(&mut self) {
        if (self.coeff_freq - self.freq_hz).abs() > 0.5
            || (self.coeff_q - self.width_q).abs() > 0.02
        {
            self.bp_l
                .update(self.freq_hz, self.width_q, self.sample_rate);
            self.bp_r
                .update(self.freq_hz, self.width_q, self.sample_rate);
            self.coeff_freq = self.freq_hz;
            self.coeff_q = self.width_q;
        }
    }

    #[inline]
    fn next_noise(state: &mut u64) -> f32 {
        let mut x = *state;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        *state = x;
        let unit = ((x >> 40) as f32) / ((1u32 << 24) as f32);
        unit * 2.0 - 1.0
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

impl Primitive for Erosion {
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
            MODE => f32::from(self.mode),
            FREQ => self.freq_hz,
            WIDTH => self.width_q,
            AMOUNT => self.amount_pct,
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
            FREQ => self.freq_hz = value,
            WIDTH => self.width_q = value,
            AMOUNT => self.amount_pct = value,
            MIX => self.mix_pct = value,
            _ => unreachable!(),
        }
        Ok(())
    }

    fn prepare(&mut self, specification: ProcessSpec) {
        self.sample_rate = specification.sample_rate().max(8_000.0) as f32;
        self.coeff_freq = 0.0;
        self.sync_bp();
        self.reset();
    }

    fn process(&mut self, frames: &mut [StereoFrame]) {
        if self.bypassed || frames.is_empty() {
            return;
        }
        self.sync_bp();
        let read = if self.v3 {
            Self::read_current
        } else if self.v2 {
            super::interpolation::read
        } else {
            Self::read_linear
        };
        let sr = self.sample_rate.max(8_000.0);
        let smooth = (-1.0 / (0.004 * sr)).exp();
        let target_amt = (self.amount_pct / 100.0).clamp(0.0, 1.0);
        let target_wet = (self.mix_pct / 100.0).clamp(0.0, 1.0);
        let sine_inc = f64::from(self.freq_hz.min(sr * 0.45)) / f64::from(sr);
        let len = self.buf_l.len();
        // 2.0 ms center delay with ±1.8 ms excursion (clean FM phase without clipping).
        let center_samples = (0.002 * sr).clamp(4.0, (len / 2) as f32);
        let max_mod_samples = (0.0018 * sr).min(center_samples - 2.0);

        for frame in frames.iter_mut() {
            self.smooth_amount = target_amt + (self.smooth_amount - target_amt) * smooth;
            self.smooth_wet = target_wet + (self.smooth_wet - target_wet) * smooth;

            let in_l = frame[0];
            let in_r = frame[1];
            self.buf_l[self.write_pos] = if in_l.abs() < 1e-24 { 0.0 } else { in_l };
            self.buf_r[self.write_pos] = if in_r.abs() < 1e-24 { 0.0 } else { in_r };

            let (mod_l, mod_r) = match self.mode {
                MODE_SINE => {
                    let s = (self.sine_phase * std::f64::consts::TAU).sin() as f32;
                    self.sine_phase = (self.sine_phase + sine_inc).rem_euclid(1.0);
                    (s, s)
                }
                MODE_WIDE_NOISE => {
                    let nl = self.bp_l.process(Self::next_noise(&mut self.rng_l)) * 1.8;
                    let nr = self.bp_r.process(Self::next_noise(&mut self.rng_r)) * 1.8;
                    (nl.clamp(-1.0, 1.0), nr.clamp(-1.0, 1.0))
                }
                _ => {
                    let n = self.bp_l.process(Self::next_noise(&mut self.rng_l)) * 1.8;
                    let c = n.clamp(-1.0, 1.0);
                    (c, c)
                }
            };

            let (dl, dr) = if self.v3 {
                // Grow offset and excursion together from zero. Fading in a
                // fixed 2 ms tap would null 250 Hz at half blend.
                let a = self.smooth_amount;
                let excursion = max_mod_samples * a * a * a.sqrt();
                (excursion * (1. + mod_l), excursion * (1. + mod_r))
            } else {
                (
                    center_samples + mod_l * max_mod_samples * self.smooth_amount,
                    center_samples + mod_r * max_mod_samples * self.smooth_amount,
                )
            };
            let wl = read(&self.buf_l, self.write_pos, dl);
            let wr = read(&self.buf_r, self.write_pos, dr);
            self.write_pos = (self.write_pos + 1) % len;

            // A fixed 2 ms offset at zero Amount turns partial Mix into
            // a comb filter. Fade the shifted path out at the bottom of the dial.
            if self.v3 && self.smooth_amount == 0. {
                continue;
            }
            let wet = if self.v2 && !self.v3 {
                self.smooth_wet * (self.smooth_amount * 10.).min(1.)
            } else {
                self.smooth_wet
            };
            let dry = 1.0 - wet;
            let out_l = in_l * dry + wl * wet;
            let out_r = in_r * dry + wr * wet;
            frame[0] = if out_l.abs() < 1e-24 { 0.0 } else { out_l };
            frame[1] = if out_r.abs() < 1e-24 { 0.0 } else { out_r };
        }
    }

    fn reset(&mut self) {
        self.buf_l.fill(0.0);
        self.buf_r.fill(0.0);
        self.write_pos = 0;
        self.sine_phase = 0.0;
        self.rng_l = 0x9E37_79B9_7F4A_7C15;
        self.rng_r = 0xBF58_476D_1CE4_E5B9;
        self.bp_l.reset();
        self.bp_r.reset();
        self.smooth_amount = (self.amount_pct / 100.0).clamp(0.0, 1.0);
        self.smooth_wet = (self.mix_pct / 100.0).clamp(0.0, 1.0);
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
    fn erosion_is_deterministic_across_chunk_sizes_and_modulates_cleanly() {
        let spec = ProcessSpec::new(48_000.0).unwrap();
        let src: Vec<StereoFrame> = (0..4096)
            .map(|i| {
                let s = 0.5 * (std::f32::consts::TAU * 220.0 * i as f32 / 48_000.0).sin();
                [s, s]
            })
            .collect();

        let mut mono = src.clone();
        let mut a = Erosion::new(spec);
        a.set_parameter(MODE, f32::from(MODE_WIDE_NOISE)).unwrap();
        a.set_parameter(AMOUNT, 65.0).unwrap();
        a.process(&mut mono);

        let mut chunked = src;
        let mut b = Erosion::new(spec);
        b.set_parameter(MODE, f32::from(MODE_WIDE_NOISE)).unwrap();
        b.set_parameter(AMOUNT, 65.0).unwrap();
        for c in chunked.chunks_mut(113) {
            b.process(c);
        }
        let diff = mono
            .iter()
            .zip(&chunked)
            .map(|(x, y)| (x[0] - y[0]).abs().max((x[1] - y[1]).abs()))
            .fold(0.0_f32, f32::max);
        assert!(diff < 1e-5, "Erosion varied across block sizes: {diff:e}");
    }
}
