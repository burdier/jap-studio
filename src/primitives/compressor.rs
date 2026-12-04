//! Ableton/Pro-C-style stereo compressor (Peak/RMS/Opto/Punch, Lookahead, Hold,
//! Auto-Release, Range, Dual-Filter Sidechain + Listen, Stereo Link, Auto-Gain, Drive).
//! Zero RT allocations; deterministic in live Play and offline Export.
use super::{
    ParameterId, ParameterSpec, Primitive, PrimitiveError, PrimitiveInfo, ProcessSpec,
    SignalProperty, StereoFrame,
};

pub const THRESHOLD: ParameterId = ParameterId(0);
pub const RATIO: ParameterId = ParameterId(1);
pub const ATTACK: ParameterId = ParameterId(2);
pub const RELEASE: ParameterId = ParameterId(3);
pub const KNEE: ParameterId = ParameterId(4);
pub const MAKEUP: ParameterId = ParameterId(5);
pub const MIX: ParameterId = ParameterId(6);
pub const MODE: ParameterId = ParameterId(7);
pub const SC_GAIN: ParameterId = ParameterId(8);
pub const SC_HP: ParameterId = ParameterId(9);
pub const LOOKAHEAD: ParameterId = ParameterId(10);
pub const HOLD: ParameterId = ParameterId(11);
pub const RANGE: ParameterId = ParameterId(12);
pub const AUTO_RELEASE: ParameterId = ParameterId(13);
pub const SC_LP: ParameterId = ParameterId(14);
pub const SC_LISTEN: ParameterId = ParameterId(15);
pub const LINK: ParameterId = ParameterId(16);
pub const AUTO_MAKEUP: ParameterId = ParameterId(17);
pub const DRIVE: ParameterId = ParameterId(18);

/// Supports up to 20 ms lookahead at 192 kHz (3840 frames) with zero RT allocations.
const MAX_LOOKAHEAD: usize = 4096;

const fn spec(
    id: ParameterId,
    key: &'static str,
    name: &'static str,
    unit: &'static str,
    min: f32,
    max: f32,
    default: f32,
) -> ParameterSpec {
    ParameterSpec {
        id,
        key,
        name,
        unit,
        min,
        max,
        default,
    }
}

const PARAMETERS: [ParameterSpec; 19] = [
    spec(THRESHOLD, "threshold", "Threshold", "dB", -60.0, 0.0, -18.0),
    spec(RATIO, "ratio", "Ratio", ":1", 1.0, 20.0, 2.0),
    spec(ATTACK, "attack", "Attack", "ms", 0.01, 1000.0, 2.0),
    spec(RELEASE, "release", "Release", "ms", 1.0, 3000.0, 50.0),
    spec(KNEE, "knee", "Knee", "dB", 0.0, 18.0, 6.0),
    spec(MAKEUP, "makeup", "Output", "dB", -18.0, 24.0, 0.0),
    spec(MIX, "mix", "Dry/Wet", "%", 0.0, 100.0, 100.0),
    spec(MODE, "mode", "Style", "type", 0.0, 3.0, 0.0),
    spec(SC_GAIN, "sc_gain", "SC Gain", "dB", -24.0, 24.0, 0.0),
    spec(SC_HP, "sc_hp", "SC EQ HP", "Hz", 20.0, 2000.0, 20.0),
    spec(LOOKAHEAD, "lookahead", "Lookahead", "ms", 0.0, 20.0, 0.0),
    spec(HOLD, "hold", "Hold", "ms", 0.0, 500.0, 0.0),
    spec(RANGE, "range", "Range", "dB", 0.0, 60.0, 60.0),
    spec(
        AUTO_RELEASE,
        "auto_release",
        "Auto Rel",
        "type",
        0.0,
        1.0,
        0.0,
    ),
    spec(SC_LP, "sc_lp", "SC EQ LP", "Hz", 800.0, 20000.0, 20000.0),
    spec(SC_LISTEN, "sc_listen", "SC Listen", "type", 0.0, 1.0, 0.0),
    spec(LINK, "link", "Stereo Link", "%", 0.0, 100.0, 100.0),
    spec(
        AUTO_MAKEUP,
        "auto_makeup",
        "Auto Gain",
        "type",
        0.0,
        1.0,
        0.0,
    ),
    spec(DRIVE, "drive", "Drive", "%", 0.0, 100.0, 0.0),
];

static INFO: PrimitiveInfo = PrimitiveInfo {
    id: "elevate.dynamics.compressor",
    name: "Compressor",
    properties: &[SignalProperty::Amplitude],
    parameters: &PARAMETERS,
};

pub struct Compressor {
    sample_rate: f32,
    threshold_db: f32,
    ratio: f32,
    attack_ms: f32,
    release_ms: f32,
    knee_db: f32,
    makeup_db: f32,
    mix_pct: f32,
    style: u8,
    sc_gain_db: f32,
    sc_hp_hz: f32,
    lookahead_ms: f32,
    hold_ms: f32,
    range_db: f32,
    auto_release: bool,
    sc_lp_hz: f32,
    sc_listen: bool,
    link_pct: f32,
    auto_makeup: bool,
    drive_pct: f32,
    bypassed: bool,
    // DSP state (zero RT allocations)
    delay: Box<[StereoFrame; MAX_LOOKAHEAD]>,
    write_pos: usize,
    env_db: [f32; 3], // 0: L, 1: R, 2: Linked stereo
    rms_sq: [f32; 3],
    hold_left: [usize; 3],
    auto_rel_gr: [f32; 3],
    hp_prev_in: [f32; 2],
    hp_prev_out: [f32; 2],
    lp_prev_out: [f32; 2],
    last_gr_db: f32,
}

impl Compressor {
    pub const INFO: &'static PrimitiveInfo = &INFO;

    pub fn new(spec: ProcessSpec) -> Self {
        Self {
            sample_rate: spec.sample_rate().max(8_000.0) as f32,
            threshold_db: -18.0,
            ratio: 2.0,
            attack_ms: 2.0,
            release_ms: 50.0,
            knee_db: 6.0,
            makeup_db: 0.0,
            mix_pct: 100.0,
            style: 0,
            sc_gain_db: 0.0,
            sc_hp_hz: 20.0,
            lookahead_ms: 0.0,
            hold_ms: 0.0,
            range_db: 60.0,
            auto_release: false,
            sc_lp_hz: 20_000.0,
            sc_listen: false,
            link_pct: 100.0,
            auto_makeup: false,
            drive_pct: 0.0,
            bypassed: false,
            delay: Box::new([[0.0; 2]; MAX_LOOKAHEAD]),
            write_pos: 0,
            env_db: [-96.0; 3],
            rms_sq: [0.0; 3],
            hold_left: [0; 3],
            auto_rel_gr: [0.0; 3],
            hp_prev_in: [0.0; 2],
            hp_prev_out: [0.0; 2],
            lp_prev_out: [0.0; 2],
            last_gr_db: 0.0,
        }
    }

    /// Static transfer curve Input dB -> Output dB (quadratic soft knee + Range cap).
    pub fn transfer_db(input_db: f32, threshold_db: f32, ratio: f32, knee_db: f32) -> f32 {
        let r = ratio.max(1.0);
        let w = knee_db.max(0.0);
        let diff = input_db - threshold_db;
        if w <= 0.01 {
            if diff <= 0.0 {
                input_db
            } else {
                threshold_db + diff / r
            }
        } else if 2.0 * diff < -w {
            input_db
        } else if 2.0 * diff.abs() <= w {
            let x = diff + w * 0.5;
            input_db + (1.0 / r - 1.0) * (x * x) / (2.0 * w)
        } else {
            threshold_db + diff / r
        }
    }

    /// Automatic makeup compensation estimate based on Threshold, Ratio, and Range.
    pub fn auto_makeup_db(threshold_db: f32, ratio: f32, range_db: f32) -> f32 {
        let over = (-threshold_db).max(0.0);
        let raw_gr = over * (1.0 - 1.0 / ratio.max(1.0));
        (0.5 * raw_gr.min(range_db.max(0.0))).clamp(0.0, 24.0)
    }

    fn update_channel_gr(
        &mut self,
        idx: usize,
        level_lin: f32,
        attack_coeff: f32,
        base_release_ms: f32,
        hold_limit: usize,
        sr: f32,
    ) -> f32 {
        let level_db = if level_lin <= 1e-5 {
            -100.0
        } else {
            20.0 * level_lin.log10()
        };
        if level_db > self.env_db[idx] {
            self.env_db[idx] = level_db + (self.env_db[idx] - level_db) * attack_coeff;
            self.hold_left[idx] = hold_limit;
        } else if self.hold_left[idx] > 0 {
            self.hold_left[idx] -= 1;
        } else {
            let mut rel_ms = base_release_ms;
            if self.style == 2 {
                // Opto style adds gentle optical tail when recovering from heavy compression.
                rel_ms *= 1.0 + (self.auto_rel_gr[idx] / 14.0).clamp(0.0, 1.3);
            }
            if self.auto_release {
                let norm = (self.auto_rel_gr[idx] / 12.0).clamp(0.0, 1.5);
                rel_ms *= 0.45 + norm * 1.15;
            }
            let rel_coeff = (-1.0 / (rel_ms.max(1.0) * 0.001 * sr)).exp();
            self.env_db[idx] = level_db + (self.env_db[idx] - level_db) * rel_coeff;
        }
        let out_db = Self::transfer_db(
            self.env_db[idx],
            self.threshold_db,
            self.ratio,
            self.knee_db,
        );
        let gr_db = (self.env_db[idx] - out_db).clamp(0.0, self.range_db.max(0.0));
        let auto_coeff = (-1.0 / (0.350 * sr)).exp();
        self.auto_rel_gr[idx] = gr_db + (self.auto_rel_gr[idx] - gr_db) * auto_coeff;
        gr_db
    }

    fn saturate(&self, x: f32) -> f32 {
        let drive = (self.drive_pct * 0.01).clamp(0.0, 1.0);
        if drive <= 0.001 {
            return x;
        }
        let g = 1.0 + 3.0 * drive;
        let shaped = if self.style == 2 {
            // Subtle asymmetric warmth in Opto mode.
            let asym = x + 0.08 * drive * x * x;
            (asym * g).tanh() / g
        } else {
            (x * g).tanh() / g
        };
        x + drive * (shaped - x)
    }

    fn run_block(&mut self, frames: &mut [StereoFrame], sidechain: Option<&[StereoFrame]>) {
        if self.bypassed || frames.is_empty() {
            self.last_gr_db = 0.0;
            return;
        }
        let sr = self.sample_rate.max(8_000.0);
        let eff_attack = match self.style {
            2 => (self.attack_ms * 1.35).max(0.01),
            3 => (self.attack_ms * 0.60).max(0.01),
            _ => self.attack_ms.max(0.01),
        };
        let eff_release = match self.style {
            3 => (self.release_ms * 0.80).max(1.0),
            _ => self.release_ms.max(1.0),
        };
        let attack_coeff = (-1.0 / (eff_attack * 0.001 * sr)).exp();
        let rms_window = match self.style {
            2 => 0.025,
            3 => 0.003,
            _ => 0.010,
        };
        let rms_coeff = (-1.0 / (rms_window * sr)).exp();
        let hold_limit = (self.hold_ms * 0.001 * sr).round().max(0.0) as usize;
        let sc_gain = 10.0_f32.powf(self.sc_gain_db / 20.0);
        let auto_db = if self.auto_makeup {
            Self::auto_makeup_db(self.threshold_db, self.ratio, self.range_db)
        } else {
            0.0
        };
        let makeup_lin = 10.0_f32.powf((self.makeup_db + auto_db) / 20.0);
        let wet = (self.mix_pct * 0.01).clamp(0.0, 1.0);
        let dry = 1.0 - wet;
        let link = (self.link_pct * 0.01).clamp(0.0, 1.0);
        let delay_frames = if self.lookahead_ms <= 0.05 {
            0
        } else {
            ((sr * self.lookahead_ms * 0.001).round() as usize).clamp(1, MAX_LOOKAHEAD - 1)
        };

        let use_hp = self.sc_hp_hz > 22.0;
        let hp_alpha = if use_hp {
            let rc = 1.0 / (std::f32::consts::TAU * self.sc_hp_hz);
            let dt = 1.0 / sr;
            rc / (rc + dt)
        } else {
            0.0
        };
        let use_lp = self.sc_lp_hz < 19_500.0;
        let lp_alpha = if use_lp {
            let rc = 1.0 / (std::f32::consts::TAU * self.sc_lp_hz);
            let dt = 1.0 / sr;
            dt / (rc + dt)
        } else {
            0.0
        };

        let mut block_gr = 0.0_f32;
        for (i, frame) in frames.iter_mut().enumerate() {
            let src = sidechain
                .and_then(|sc| sc.get(i).copied())
                .unwrap_or(*frame);
            self.delay[self.write_pos] = *frame;
            let proc_frame = if delay_frames == 0 {
                *frame
            } else {
                let read_pos = (self.write_pos + MAX_LOOKAHEAD - delay_frames) % MAX_LOOKAHEAD;
                self.delay[read_pos]
            };
            self.write_pos = (self.write_pos + 1) % MAX_LOOKAHEAD;

            let mut det = [src[0] * sc_gain, src[1] * sc_gain];
            if use_hp {
                for ch in 0..2 {
                    let out = hp_alpha * (self.hp_prev_out[ch] + det[ch] - self.hp_prev_in[ch]);
                    let out = if out.abs() < 1e-24 { 0.0 } else { out };
                    self.hp_prev_in[ch] = det[ch];
                    self.hp_prev_out[ch] = out;
                    det[ch] = out;
                }
            }
            if use_lp {
                for ch in 0..2 {
                    let out = self.lp_prev_out[ch] + lp_alpha * (det[ch] - self.lp_prev_out[ch]);
                    let out = if out.abs() < 1e-24 { 0.0 } else { out };
                    self.lp_prev_out[ch] = out;
                    det[ch] = out;
                }
            }

            let level_l;
            let level_r;
            let level_link;
            if self.style == 1 || self.style == 2 {
                let sq_l = det[0] * det[0];
                let sq_r = det[1] * det[1];
                let sq_link = 0.5 * (sq_l + sq_r);
                let sqs = [sq_l, sq_r, sq_link];
                for ch in 0..3 {
                    self.rms_sq[ch] = sqs[ch] + (self.rms_sq[ch] - sqs[ch]) * rms_coeff;
                    if self.rms_sq[ch] < 1e-24 {
                        self.rms_sq[ch] = 0.0;
                    }
                }
                level_l = self.rms_sq[0].sqrt();
                level_r = self.rms_sq[1].sqrt();
                level_link = self.rms_sq[2].sqrt();
            } else if self.style == 3 {
                let sq_l = det[0] * det[0];
                let sq_r = det[1] * det[1];
                let sq_link = 0.5 * (sq_l + sq_r);
                let sqs = [sq_l, sq_r, sq_link];
                for ch in 0..3 {
                    self.rms_sq[ch] = sqs[ch] + (self.rms_sq[ch] - sqs[ch]) * rms_coeff;
                    if self.rms_sq[ch] < 1e-24 {
                        self.rms_sq[ch] = 0.0;
                    }
                }
                level_l = 0.7 * det[0].abs() + 0.3 * self.rms_sq[0].sqrt();
                level_r = 0.7 * det[1].abs() + 0.3 * self.rms_sq[1].sqrt();
                level_link = 0.7 * det[0].abs().max(det[1].abs()) + 0.3 * self.rms_sq[2].sqrt();
            } else {
                level_l = det[0].abs();
                level_r = det[1].abs();
                level_link = level_l.max(level_r);
            }

            let gr_link =
                self.update_channel_gr(2, level_link, attack_coeff, eff_release, hold_limit, sr);
            let (gr_l, gr_r) = if link >= 0.999 {
                (gr_link, gr_link)
            } else {
                let l =
                    self.update_channel_gr(0, level_l, attack_coeff, eff_release, hold_limit, sr);
                let r =
                    self.update_channel_gr(1, level_r, attack_coeff, eff_release, hold_limit, sr);
                (l + (gr_link - l) * link, r + (gr_link - r) * link)
            };
            block_gr = block_gr.max(gr_l.max(gr_r));

            if self.sc_listen {
                *frame = det;
            } else {
                let gain_l = 10.0_f32.powf(-gr_l / 20.0) * makeup_lin;
                let gain_r = 10.0_f32.powf(-gr_r / 20.0) * makeup_lin;
                let wet_l = self.saturate(proc_frame[0] * gain_l);
                let wet_r = self.saturate(proc_frame[1] * gain_r);
                frame[0] = dry * proc_frame[0] + wet * wet_l;
                frame[1] = dry * proc_frame[1] + wet * wet_r;
            }
        }
        self.last_gr_db = block_gr;
    }
}

impl Primitive for Compressor {
    fn info(&self) -> &'static PrimitiveInfo {
        Self::INFO
    }

    fn parameter(&self, parameter: ParameterId) -> Result<f32, PrimitiveError> {
        Ok(match parameter {
            THRESHOLD => self.threshold_db,
            RATIO => self.ratio,
            ATTACK => self.attack_ms,
            RELEASE => self.release_ms,
            KNEE => self.knee_db,
            MAKEUP => self.makeup_db,
            MIX => self.mix_pct,
            MODE => f32::from(self.style),
            SC_GAIN => self.sc_gain_db,
            SC_HP => self.sc_hp_hz,
            LOOKAHEAD => self.lookahead_ms,
            HOLD => self.hold_ms,
            RANGE => self.range_db,
            AUTO_RELEASE => {
                if self.auto_release {
                    1.0
                } else {
                    0.0
                }
            }
            SC_LP => self.sc_lp_hz,
            SC_LISTEN => {
                if self.sc_listen {
                    1.0
                } else {
                    0.0
                }
            }
            LINK => self.link_pct,
            AUTO_MAKEUP => {
                if self.auto_makeup {
                    1.0
                } else {
                    0.0
                }
            }
            DRIVE => self.drive_pct,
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
            THRESHOLD => self.threshold_db = value,
            RATIO => self.ratio = value,
            ATTACK => self.attack_ms = value,
            RELEASE => self.release_ms = value,
            KNEE => self.knee_db = value,
            MAKEUP => self.makeup_db = value,
            MIX => self.mix_pct = value,
            MODE => self.style = value.round().clamp(0.0, 3.0) as u8,
            SC_GAIN => self.sc_gain_db = value,
            SC_HP => self.sc_hp_hz = value,
            LOOKAHEAD => self.lookahead_ms = value,
            HOLD => self.hold_ms = value,
            RANGE => self.range_db = value,
            AUTO_RELEASE => self.auto_release = value.round() >= 1.0,
            SC_LP => self.sc_lp_hz = value,
            SC_LISTEN => self.sc_listen = value.round() >= 1.0,
            LINK => self.link_pct = value,
            AUTO_MAKEUP => self.auto_makeup = value.round() >= 1.0,
            DRIVE => self.drive_pct = value,
            _ => unreachable!(),
        }
        Ok(())
    }

    fn prepare(&mut self, specification: ProcessSpec) {
        self.sample_rate = specification.sample_rate().max(8_000.0) as f32;
        self.reset();
    }

    fn process(&mut self, frames: &mut [StereoFrame]) {
        self.run_block(frames, None);
    }

    fn process_sidechain(&mut self, frames: &mut [StereoFrame], sidechain: Option<&[StereoFrame]>) {
        self.run_block(frames, sidechain);
    }

    fn gain_reduction_db(&self) -> f32 {
        self.last_gr_db
    }

    fn reset(&mut self) {
        self.delay.fill([0.0; 2]);
        self.write_pos = 0;
        self.env_db = [-96.0; 3];
        self.rms_sq = [0.0; 3];
        self.hold_left = [0; 3];
        self.auto_rel_gr = [0.0; 3];
        self.hp_prev_in = [0.0; 2];
        self.hp_prev_out = [0.0; 2];
        self.lp_prev_out = [0.0; 2];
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
    fn compressor_attenuates_above_threshold_and_responds_to_external_sidechain() {
        let spec = ProcessSpec::new(48_000.0).unwrap();
        let mut comp = Compressor::new(spec);
        comp.set_parameter(THRESHOLD, -20.0).unwrap();
        comp.set_parameter(RATIO, 8.0).unwrap();
        comp.set_parameter(ATTACK, 0.5).unwrap();
        comp.set_parameter(RELEASE, 50.0).unwrap();
        comp.set_parameter(KNEE, 0.0).unwrap();

        let mut audio = vec![[0.5, 0.5]; 2048];
        comp.process(&mut audio);
        assert!(
            audio[2047][0] < 0.22,
            "expected compression: {}",
            audio[2047][0]
        );
        assert!(comp.gain_reduction_db() > 8.0);

        comp.reset();
        let mut bass = vec![[0.03, 0.03]; 2048];
        let kick = vec![[0.9, 0.9]; 2048];
        comp.process_sidechain(&mut bass, Some(&kick));
        assert!(
            bass[2047][0] < 0.01,
            "kick sidechain should duck the bass: {}",
            bass[2047][0]
        );
    }

    #[test]
    fn range_hold_link_lookahead_and_sc_listen_work_deterministically() {
        let spec = ProcessSpec::new(48_000.0).unwrap();
        let mut comp = Compressor::new(spec);
        comp.set_parameter(THRESHOLD, -30.0).unwrap();
        comp.set_parameter(RATIO, 20.0).unwrap();
        comp.set_parameter(ATTACK, 0.05).unwrap();
        comp.set_parameter(KNEE, 0.0).unwrap();
        comp.set_parameter(RANGE, 6.0).unwrap();
        let mut loud = vec![[0.8, 0.8]; 2048];
        comp.process(&mut loud);
        assert!(comp.gain_reduction_db() <= 6.05);

        // Dual-mono (0% link) leaves quiet right channel uncompressed when left peaks.
        comp.reset();
        comp.set_parameter(RANGE, 60.0).unwrap();
        comp.set_parameter(LINK, 0.0).unwrap();
        let mut unlinked = vec![[0.8, 0.01]; 2048];
        comp.process(&mut unlinked);
        assert!(
            unlinked[2047][1] > 0.009,
            "right channel should stay unattenuated"
        );

        // Lookahead pre-delays wet/dry cohesively and catches immediate transients.
        comp.reset();
        comp.set_parameter(LINK, 100.0).unwrap();
        comp.set_parameter(LOOKAHEAD, 5.0).unwrap();
        comp.set_parameter(HOLD, 20.0).unwrap();
        comp.set_parameter(AUTO_RELEASE, 1.0).unwrap();
        comp.set_parameter(AUTO_MAKEUP, 1.0).unwrap();
        comp.set_parameter(DRIVE, 40.0).unwrap();
        let mut impulse = vec![[0.0; 2]; 512];
        impulse[0] = [0.9, 0.9];
        comp.process(&mut impulse);
        assert!(impulse.iter().all(|f| f[0].is_finite() && f[1].is_finite()));

        // SC Listen auditions filtered sidechain directly.
        comp.reset();
        comp.set_parameter(LOOKAHEAD, 0.0).unwrap();
        comp.set_parameter(SC_LISTEN, 1.0).unwrap();
        comp.set_parameter(SC_HP, 100.0).unwrap();
        comp.set_parameter(SC_LP, 6000.0).unwrap();
        let mut target = vec![[0.0; 2]; 256];
        let sc = vec![[0.25, -0.25]; 256];
        comp.process_sidechain(&mut target, Some(&sc));
        assert!(target[10][0].abs() > 0.01);
    }
}
