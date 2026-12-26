//! Stereo room with allpass diffusion, eight modulated feedback paths and freeze.
//! Processing uses preallocated buffers and never locks.
use crate::{
    ParameterId, Primitive, PrimitiveError, PrimitiveInfo, ProcessSpec, SignalProperty, StereoFrame,
};

mod controls;
pub use controls::*;

mod field;
use field::{Cut, Diffusion, Field, Losses};
mod reflections;
use reflections::Reflections;

fn pre_capacity(sr: f32) -> usize {
    // One eighth note at the minimum 20 BPM, including the write slot.
    (1.5 * sr.min(192_000.)).ceil() as usize + 2
}
const FDN_CHANNELS: usize = 8;
/// Base prime delay lengths (at 48 kHz) scaled by `Size` and `sample_rate`.
const BASE_FDN_LENGTHS_48K: [usize; FDN_CHANNELS] =
    [1499, 1789, 2111, 2437, 2791, 3163, 3557, 3967];
const MAX_FDN_LEN: usize = 20_000;
const DIFF_LEN_1: usize = 1024;
const DIFF_LEN_2: usize = 1536;

pub struct Reverb {
    sample_rate: f32,
    tempo_bpm: f64,
    v2: bool,
    v3: bool,
    v4: bool,
    v5: bool,
    field: Field,
    early_pct: f32,
    reflections: Reflections,
    bypassed: bool,
    freeze: bool,
    predelay_ms: f32,
    decay_s: f32,
    size_pct: f32,
    diffusion_pct: f32,
    low_cut_hz: f32,
    high_cut_hz: f32,
    damp_pct: f32,
    mix_pct: f32,
    sync: bool,
    pre_div: u8,
    decay_div: u8,

    // Stereo pre-delay
    pre_l: Box<[f32]>,
    pre_r: Box<[f32]>,
    pre_pos: usize,

    // Input filters (Low Cut + High Cut)
    in_hp_prev_in: [f32; 2],
    in_hp_prev_out: [f32; 2],
    in_lp_state: [f32; 2],

    // 2 allpass diffusers per channel
    diff1_l: Box<[f32]>,
    diff1_r: Box<[f32]>,
    diff2_l: Box<[f32]>,
    diff2_r: Box<[f32]>,
    diff1_pos: usize,
    diff2_pos: usize,

    // 8-line FDN network with per-line damping
    fdn_bufs: Vec<Box<[f32]>>,
    fdn_pos: [usize; FDN_CHANNELS],
    fdn_damp: [f32; FDN_CHANNELS],
    lfo_phase: f32,
    pending: usize,
}

impl Reverb {
    pub const INFO: &'static PrimitiveInfo = &PrimitiveInfo {
        id: "elevate.space.reverb",
        name: "Hay Reverb",
        properties: &[SignalProperty::Spatial, SignalProperty::Time],
        parameters: PARAMETERS,
    };

    pub fn new(specification: ProcessSpec) -> Self {
        let sr = specification.sample_rate().max(8_000.0) as f32;
        let fdn_bufs = (0..FDN_CHANNELS)
            .map(|_| vec![0.0; MAX_FDN_LEN].into_boxed_slice())
            .collect();
        Self {
            sample_rate: sr,
            tempo_bpm: 120.0,
            v2: false,
            v3: false,
            v4: false,
            v5: false,
            field: Field::new(),
            early_pct: 35.,
            reflections: Reflections::new(),
            bypassed: false,
            freeze: false,
            predelay_ms: 18.0,
            decay_s: 2.4,
            size_pct: 65.0,
            diffusion_pct: 75.0,
            low_cut_hz: 120.0,
            high_cut_hz: 10000.0,
            damp_pct: 40.0,
            mix_pct: 32.0,
            sync: false,
            pre_div: 2,
            decay_div: 2,
            pre_l: vec![0.0; pre_capacity(sr)].into_boxed_slice(),
            pre_r: vec![0.0; pre_capacity(sr)].into_boxed_slice(),
            pre_pos: 0,
            in_hp_prev_in: [0.0; 2],
            in_hp_prev_out: [0.0; 2],
            in_lp_state: [0.0; 2],
            diff1_l: vec![0.0; DIFF_LEN_1].into_boxed_slice(),
            diff1_r: vec![0.0; DIFF_LEN_1].into_boxed_slice(),
            diff2_l: vec![0.0; DIFF_LEN_2].into_boxed_slice(),
            diff2_r: vec![0.0; DIFF_LEN_2].into_boxed_slice(),
            diff1_pos: 0,
            diff2_pos: 0,
            fdn_bufs,
            fdn_pos: [0; FDN_CHANNELS],
            fdn_damp: [0.0; FDN_CHANNELS],
            lfo_phase: 0.0,
            pending: 0,
        }
    }

    /// Normalized orthogonal 8x8 Hadamard matrix (factor 1/sqrt(8) ≈ 0.35355338).
    #[inline]
    fn hadamard8(x: &mut [f32; 8]) {
        for step in [1usize, 2, 4] {
            let mut i = 0;
            while i < 8 {
                for j in 0..step {
                    let a = x[i + j];
                    let b = x[i + j + step];
                    x[i + j] = a + b;
                    x[i + j + step] = a - b;
                }
                i += step * 2;
            }
        }
        const INV_SQRT8: f32 = 0.353_553_38;
        for v in x.iter_mut() {
            *v *= INV_SQRT8;
        }
    }

    #[inline]
    fn allpass(buf: &mut [f32], pos: usize, delay: usize, g: f32, input: f32) -> f32 {
        let len = buf.len();
        let read_idx = (pos + len - delay.min(len - 1)) % len;
        let delayed = buf[read_idx];
        let v = input - g * delayed;
        let v = if v.abs() < 1e-24 { 0.0 } else { v };
        buf[pos] = v;
        let out = delayed + g * v;
        if out.abs() < 1e-24 { 0.0 } else { out }
    }
}

impl Primitive for Reverb {
    fn set_v2(&mut self, active: bool) {
        self.v2 = active;
    }
    fn set_v3(&mut self, active: bool) {
        self.v3 = active;
    }
    fn set_v4(&mut self, active: bool) {
        if self.v4 != active {
            self.field.reset();
            self.in_hp_prev_in = [0.; 2];
            self.in_hp_prev_out = [0.; 2];
            self.in_lp_state = [0.; 2];
            self.v4 = active;
        }
    }
    fn set_v5(&mut self, active: bool) {
        if self.v5 != active {
            self.field.clear_pickup();
            self.v5 = active;
        }
    }
    fn info(&self) -> &'static PrimitiveInfo {
        Self::INFO
    }

    fn parameter(&self, parameter: ParameterId) -> Result<f32, PrimitiveError> {
        Ok(match parameter {
            FREEZE => {
                if self.freeze {
                    1.0
                } else {
                    0.0
                }
            }
            PREDELAY_MS => self.predelay_ms,
            DECAY_S => self.decay_s,
            SIZE_PCT => self.size_pct,
            DIFFUSION_PCT => self.diffusion_pct,
            LOW_CUT_HZ => self.low_cut_hz,
            HIGH_CUT_HZ => self.high_cut_hz,
            DAMP_PCT => self.damp_pct,
            MIX_PCT => self.mix_pct,
            SYNC => {
                if self.sync {
                    1.0
                } else {
                    0.0
                }
            }
            PRE_DIV => f32::from(self.pre_div),
            DECAY_DIV => f32::from(self.decay_div),
            EARLY_PCT => self.early_pct,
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
            FREEZE => self.freeze = value >= 0.5,
            PREDELAY_MS => self.predelay_ms = value,
            DECAY_S => self.decay_s = value,
            SIZE_PCT => self.size_pct = value,
            DIFFUSION_PCT => self.diffusion_pct = value,
            LOW_CUT_HZ => self.low_cut_hz = value,
            HIGH_CUT_HZ => self.high_cut_hz = value,
            DAMP_PCT => self.damp_pct = value,
            MIX_PCT => self.mix_pct = value,
            SYNC => self.sync = value >= 0.5,
            PRE_DIV => self.pre_div = value.round().clamp(0.0, 4.0) as u8,
            DECAY_DIV => self.decay_div = value.round().clamp(0.0, 5.0) as u8,
            EARLY_PCT => self.early_pct = value,
            _ => unreachable!(),
        }
        Ok(())
    }

    fn prepare(&mut self, specification: ProcessSpec) {
        self.sample_rate = specification.sample_rate().max(8_000.0) as f32;
        let capacity = pre_capacity(self.sample_rate);
        if self.pre_l.len() != capacity {
            self.pre_l = vec![0.; capacity].into_boxed_slice();
            self.pre_r = vec![0.; capacity].into_boxed_slice();
        }
        self.reset();
    }

    fn set_tempo_bpm(&mut self, bpm: f64) {
        if bpm.is_finite() && bpm >= 20.0 {
            self.tempo_bpm = bpm.clamp(20.0, 360.0);
        }
    }

    fn process(&mut self, frames: &mut [StereoFrame]) {
        if self.bypassed || frames.is_empty() {
            return;
        }
        let sr = self.sample_rate.max(8_000.0);
        let rate_scale = sr / 48_000.0;
        let size_scale = 0.35 + (self.size_pct / 100.0).clamp(0.1, 1.0) * 0.95;

        let eff_predelay_ms = if self.sync {
            predelay_sync_ms(self.pre_div, self.tempo_bpm)
        } else {
            self.predelay_ms
        };
        let eff_decay_s = if self.sync {
            decay_sync_s(self.decay_div, self.tempo_bpm)
        } else {
            self.decay_s
        };

        let pre_len = self.pre_l.len();
        let predelay_samples = if self.v3 {
            ((f64::from(eff_predelay_ms) * f64::from(sr) / 1000.).round() as usize).min(pre_len - 2)
        } else {
            ((eff_predelay_ms.min(250.) * 0.001 * sr).round() as usize).min(47_998)
        };
        let early_paths = Reflections::paths(sr, size_scale);
        // The scattered first arrivals lose their isolated peak. Balance
        // their integrated energy against the late field, preserving Early 0.
        let early_gain = self.early_pct * if self.v4 { 0.022 } else { 0.01 };
        let early_enabled = self.v3 && !self.freeze;
        if !early_enabled {
            self.reflections.reset();
        }
        let diff_g = (self.diffusion_pct / 100.0).clamp(0.0, 1.0) * 0.68;
        let diff_d1 = ((211.0 * rate_scale).round() as usize).clamp(16, DIFF_LEN_1 - 2);
        let diff_d2 = ((379.0 * rate_scale).round() as usize).clamp(16, DIFF_LEN_2 - 2);

        let dt = 1.0 / sr;
        let hp_rc = 1.0 / (std::f32::consts::TAU * self.low_cut_hz.clamp(20.0, sr * 0.45));
        let hp_alpha = hp_rc / (hp_rc + dt);
        let lp_rc = 1.0 / (std::f32::consts::TAU * self.high_cut_hz.clamp(200.0, sr * 0.45));
        let lp_alpha = dt / (lp_rc + dt);

        let fdn_delays = BASE_FDN_LENGTHS_48K.map(|length| {
            ((length as f32 * rate_scale * size_scale).round() as usize).clamp(64, MAX_FDN_LEN - 16)
        });
        let decay = if self.v3 {
            eff_decay_s
        } else {
            eff_decay_s.clamp(0.2, 20.)
        };
        let Losses {
            gain: fdn_gains,
            low_pass: poles,
            injection,
        } = Losses::for_room(self, fdn_delays, sr, decay);
        let cuts = [
            Cut::new(self.low_cut_hz, sr),
            Cut::new(self.high_cut_hz, sr),
            Cut::new(95., sr),
        ];
        // Tame coherent sub-bass when Low Cut opens below 120 Hz.
        let bass = (0.5 + 0.005 * (self.low_cut_hz - 20.)).min(1.);
        let pickup = self.v5.then(|| field::Pickup::new(sr, decay, bass));
        let early_gain = pickup.as_ref().map_or(early_gain, |p| p.early(early_gain));
        let scattering = Diffusion::new(rate_scale, size_scale, self.diffusion_pct * 0.01);
        let wet = (self.mix_pct / 100.0).clamp(0.0, 1.0);
        let dry = 1.0 - wet;
        let lfo_inc = std::f32::consts::TAU * 0.42 / sr;
        let freeze = self.freeze;

        // Across a whole ring revolution every write must be zero, not
        // merely the sum at the output (cancellation, freeze, pre-delay).
        let mut writes = 0u32;
        for frame in frames.iter_mut() {
            let in_l = frame[0];
            let in_r = frame[1];

            writes |= in_l.to_bits() | in_r.to_bits();
            // 1. Pre-delay
            self.pre_l[self.pre_pos] = if self.v2 && freeze { 0. } else { in_l };
            self.pre_r[self.pre_pos] = if self.v2 && freeze { 0. } else { in_r };
            let pre_read = (self.pre_pos + pre_len - predelay_samples) % pre_len;
            let mut sig = [self.pre_l[pre_read], self.pre_r[pre_read]];
            self.pre_pos = (self.pre_pos + 1) % pre_len;

            // 2. Input filters (Low Cut + High Cut)
            if self.v4 {
                sig = self.field.filter(sig, &cuts, bass);
                if freeze {
                    sig = [0.; 2];
                }
                sig = self.field.scatter(sig, &scattering, &mut writes);
            } else {
                for ch in 0..2 {
                    let hp =
                        hp_alpha * (self.in_hp_prev_out[ch] + sig[ch] - self.in_hp_prev_in[ch]);
                    let hp = if hp.abs() < 1e-24 { 0.0 } else { hp };
                    self.in_hp_prev_in[ch] = sig[ch];
                    self.in_hp_prev_out[ch] = hp;
                    let lp = self.in_lp_state[ch] + lp_alpha * (hp - self.in_lp_state[ch]);
                    let lp = if lp.abs() < 1e-24 { 0.0 } else { lp };
                    self.in_lp_state[ch] = lp;
                    sig[ch] = if freeze { 0.0 } else { lp };
                }
            }
            // 3. 2-stage allpass diffusion
            let d_l = Self::allpass(&mut self.diff1_l, self.diff1_pos, diff_d1, diff_g, sig[0]);
            let d_r = Self::allpass(
                &mut self.diff1_r,
                self.diff1_pos,
                diff_d1 + 19,
                diff_g,
                sig[1],
            );
            let d_l = Self::allpass(&mut self.diff2_l, self.diff2_pos, diff_d2, diff_g, d_l);
            let d_r = Self::allpass(&mut self.diff2_r, self.diff2_pos, diff_d2 + 23, diff_g, d_r);
            writes |= self.diff1_l[self.diff1_pos].to_bits()
                | self.diff1_r[self.diff1_pos].to_bits()
                | self.diff2_l[self.diff2_pos].to_bits()
                | self.diff2_r[self.diff2_pos].to_bits();
            self.diff1_pos = (self.diff1_pos + 1) % DIFF_LEN_1;
            self.diff2_pos = (self.diff2_pos + 1) % DIFF_LEN_2;

            // 4. FDN readout with subtle modulation (avoids metallic ringing)
            self.lfo_phase += lfo_inc;
            if self.lfo_phase >= std::f32::consts::TAU {
                self.lfo_phase -= std::f32::consts::TAU;
            }
            let mod_a = self.lfo_phase.sin() * 3.5;
            let mod_b = (self.lfo_phase + 2.094).sin() * 3.5;

            let mut taps = [0.0_f32; FDN_CHANNELS];
            let mut arrivals = [0.0_f32; FDN_CHANNELS];
            for ch in 0..FDN_CHANNELS {
                // Spread the modulation phases across all eight lines. Keep
                // excursion in milliseconds consistent across sample rates.
                let jitter = if self.v2 {
                    let (a, b) = (mod_a, (mod_b + 0.5 * mod_a) * 1.1547005);
                    let m = match ch % 4 {
                        0 => a,
                        1 => (a + b) * 0.70710677,
                        2 => b,
                        _ => (b - a) * 0.70710677,
                    };
                    m * rate_scale * if ch < 4 { 1. } else { -1. }
                } else if ch % 2 == 0 {
                    mod_a
                } else {
                    mod_b
                };
                let d_f = (fdn_delays[ch] as f32 + if freeze { 0.0 } else { jitter })
                    .clamp(8.0, (MAX_FDN_LEN - 4) as f32);
                let int_d = d_f.floor() as usize;
                let frac = d_f - int_d as f32;
                let pos = self.fdn_pos[ch];
                let idx0 = (pos + MAX_FDN_LEN - int_d) % MAX_FDN_LEN;
                let idx1 = (pos + MAX_FDN_LEN - int_d - 1) % MAX_FDN_LEN;
                let raw = if self.v2 {
                    super::interpolation::read(&self.fdn_bufs[ch], pos, d_f)
                } else {
                    self.fdn_bufs[ch][idx0]
                        + (self.fdn_bufs[ch][idx1] - self.fdn_bufs[ch][idx0]) * frac
                };
                // Per-line HF damping
                arrivals[ch] = raw;
                let damped = raw * (1.0 - poles[ch]) + self.fdn_damp[ch] * poles[ch];
                let damped = if damped.abs() < 1e-24 { 0.0 } else { damped };
                self.fdn_damp[ch] = damped;
                taps[ch] = damped * fdn_gains[ch];
            }

            // 5. Orthogonal Hadamard mixing + balanced stereo injection
            let mut mixed = taps;
            Self::hadamard8(&mut mixed);

            for ch in 0..FDN_CHANNELS {
                let inject = if self.v2 && freeze {
                    0.
                } else if ch % 2 == 0 {
                    d_l
                } else {
                    d_r
                } * injection[ch];
                let val = mixed[ch] + inject;
                let pos = self.fdn_pos[ch];
                self.fdn_bufs[ch][pos] = if val.is_finite() && val.abs() >= 1e-24 {
                    val.clamp(-4.0, 4.0)
                } else {
                    0.0
                };
                writes |= self.fdn_bufs[ch][pos].to_bits();
                self.fdn_pos[ch] = (pos + 1) % MAX_FDN_LEN;
            }

            // 6. Decorrelated stereo output (musically balanced gain for Dry/Wet)
            if self.v4 {
                taps = arrivals;
            }
            let mut out_l = 0.65 * (taps[0] + taps[2] - taps[4] + taps[6]);
            let mut out_r = 0.65 * (taps[1] - taps[3] + taps[5] + taps[7]);
            if let Some(p) = &pickup {
                let [l, r] = self.field.body(&taps, p);
                out_l += l;
                out_r += r;
            }
            if early_enabled {
                let [l, r] = self.reflections.process(sig, early_paths);
                out_l += l * early_gain;
                out_r += r * early_gain;
            }

            let mix_l = in_l * dry + out_l * wet;
            let mix_r = in_r * dry + out_r * wet;
            frame[0] = if mix_l.abs() < 1e-24 { 0.0 } else { mix_l };
            frame[1] = if mix_r.abs() < 1e-24 { 0.0 } else { mix_r };
        }
        self.pending = if writes == 0 {
            self.pending.saturating_sub(frames.len())
        } else {
            pre_len.max(MAX_FDN_LEN).max(DIFF_LEN_1).max(DIFF_LEN_2)
        };
    }

    fn process_silence(&mut self, frames: usize) -> bool {
        if self.bypassed
            || frames == 0
            || self.pending != 0
            || self.in_hp_prev_in != [0.; 2]
            || self.in_hp_prev_out != [0.; 2]
            || self.in_lp_state != [0.; 2]
            || !self.field.silent()
            || self.fdn_damp != [0.; FDN_CHANNELS]
        {
            return false;
        }
        self.pre_pos = (self.pre_pos + frames) % self.pre_l.len();
        self.diff1_pos = (self.diff1_pos + frames) % DIFF_LEN_1;
        self.diff2_pos = (self.diff2_pos + frames) % DIFF_LEN_2;
        for pos in &mut self.fdn_pos {
            *pos = (*pos + frames) % MAX_FDN_LEN;
        }
        let inc = std::f32::consts::TAU * 0.42 / self.sample_rate.max(8_000.);
        for _ in 0..frames {
            self.lfo_phase += inc;
            if self.lfo_phase >= std::f32::consts::TAU {
                self.lfo_phase -= std::f32::consts::TAU;
            }
        }
        true
    }

    fn reset(&mut self) {
        self.reflections.reset();
        self.field.reset();
        self.pre_l.fill(0.0);
        self.pre_r.fill(0.0);
        self.pre_pos = 0;
        self.in_hp_prev_in = [0.0; 2];
        self.in_hp_prev_out = [0.0; 2];
        self.in_lp_state = [0.0; 2];
        self.diff1_l.fill(0.0);
        self.diff1_r.fill(0.0);
        self.diff2_l.fill(0.0);
        self.diff2_r.fill(0.0);
        self.diff1_pos = 0;
        self.diff2_pos = 0;
        for buf in &mut self.fdn_bufs {
            buf.fill(0.0);
        }
        self.fdn_pos = [0; FDN_CHANNELS];
        self.fdn_damp = [0.0; FDN_CHANNELS];
        self.lfo_phase = 0.0;
        self.pending = 0;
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
    fn reverb_generates_stereo_tail_and_freeze_sustains_energy() {
        let spec = ProcessSpec::new(48_000.0).unwrap();
        let mut rev = Reverb::new(spec);
        rev.set_parameter(PREDELAY_MS, 5.0).unwrap();
        rev.set_parameter(DECAY_S, 2.5).unwrap();
        rev.set_parameter(MIX_PCT, 100.0).unwrap();
        rev.reset();

        // Short impulse
        let mut block = vec![[0.0; 2]; 16_000];
        for f in block.iter_mut().take(64) {
            *f = [0.8, 0.8];
        }
        rev.process(&mut block);

        let tail_rms_l =
            (block[8000..12000].iter().map(|f| f[0] * f[0]).sum::<f32>() / 4000.0).sqrt();
        let tail_rms_r =
            (block[8000..12000].iter().map(|f| f[1] * f[1]).sum::<f32>() / 4000.0).sqrt();
        assert!(
            tail_rms_l > 0.02,
            "expected L tail > 0.02, got {tail_rms_l}"
        );
        assert!(
            tail_rms_r > 0.02,
            "expected R tail > 0.02, got {tail_rms_r}"
        );

        // Enable Freeze: after 2 seconds of silent input, energy is sustained.
        rev.set_parameter(FREEZE, 1.0).unwrap();
        let mut frozen = vec![[0.0; 2]; 48_000];
        rev.process(&mut frozen);
        let frozen_rms = (frozen[44_000..48_000]
            .iter()
            .map(|f| f[0] * f[0])
            .sum::<f32>()
            / 4000.0)
            .sqrt();
        assert!(
            frozen_rms > 0.015,
            "Freeze should sustain the tail without decaying, got {frozen_rms}"
        );
    }

    #[test]
    fn reverb_sync_scales_predelay_and_decay_with_daw_bpm() {
        // At 120 BPM: Pre 1/16 = 125 ms, Decay 1 bar (4 beats) = 2.0 s.
        assert!((predelay_sync_ms(3, 120.0) - 125.0).abs() < 0.1);
        assert!((decay_sync_s(2, 120.0) - 2.0).abs() < 0.01);
        // Doubling to 240 BPM halves both times exactly.
        assert!((predelay_sync_ms(3, 240.0) - 62.5).abs() < 0.1);
        assert!((decay_sync_s(2, 240.0) - 1.0).abs() < 0.01);
    }

    #[test]
    fn v3_predelay_times_first_reflection_and_size_only_spreads_later_paths() {
        let mut reverb = Reverb::new(ProcessSpec::new(48_000.).unwrap());
        reverb.set_v2(true);
        reverb.set_v3(true);
        for (key, val) in [(SYNC, 1.), (PRE_DIV, 4.), (MIX_PCT, 100.)] {
            reverb.set_parameter(key, val).unwrap();
        }
        for (bpm, size, sample) in [
            (100., 10., 14_400),
            (100., 100., 14_400),
            (20., 65., 72_000),
        ] {
            reverb.set_tempo_bpm(bpm);
            reverb.set_parameter(SIZE_PCT, size).unwrap();
            reverb.reset();
            let mut block = vec![[0., 0.]; sample + 800];
            block[0] = [1., 0.];
            for chunk in block.chunks_mut(239) {
                reverb.process(chunk);
            }
            assert_eq!(block.iter().position(|f| f[0].abs() > 0.001), Some(sample));
            assert!(block[sample..].iter().any(|f| f[1].abs() > 0.001));
        }
        assert_eq!(decay_sync_s(5, 20.), 96.);
        assert!((decay_sync_s(0, 360.) - 1. / 6.).abs() < 1e-6);
    }

    #[test]
    fn turning_off_early_preserves_the_late_field_and_freeze_rejects_live_input() {
        let spec = ProcessSpec::new(48_000.).unwrap();
        let render = |v3, early, freeze| {
            let mut rev = Reverb::new(spec);
            rev.set_v2(true);
            rev.set_v3(v3);
            for (key, val) in [
                (PREDELAY_MS, 0.),
                (MIX_PCT, 100.),
                (EARLY_PCT, early),
                (FREEZE, freeze),
            ] {
                rev.set_parameter(key, val).unwrap();
            }
            let mut block = vec![[0., 0.]; 10_000];
            block[0] = [1.; 2];
            rev.process(&mut block);
            block
        };
        let old = render(false, 35., 0.);
        let late_only = render(true, 0., 0.);
        assert_eq!(old, late_only);
        assert!(old[1000..].iter().flatten().any(|x| x.abs() > 0.001));
        assert!(render(true, 100., 1.).iter().flatten().all(|x| *x == 0.));
    }
}

#[cfg(test)]
mod v4_tests;
