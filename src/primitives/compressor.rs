//! Stereo compressor (Peak/RMS/Opto/Punch/Glue, Lookahead, Hold,
//! Auto-Release, Range, Dual-Filter Sidechain + Listen, Stereo Link, Auto-Gain, Drive).
//! Zero RT allocations; deterministic in live Play and offline Export.
mod control;
mod makeup;
mod parameters;
mod rms;
#[cfg(test)]
mod rms_tests;
mod styles;
use super::{
    ParameterId, ParameterSpec, Primitive, PrimitiveError, PrimitiveInfo, ProcessSpec,
    SignalProperty, StereoFrame,
};
pub use control::Path;

pub use parameters::*;

/// Supports up to 20 ms lookahead at 192 kHz (3840 frames) with zero RT allocations.
const MAX_LOOKAHEAD: usize = 4096;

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
    path: Path,
    window_ms: f32,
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
    v2: bool,
    v3: bool,
    v4: bool,
    styles: styles::Styles,
    makeup: makeup::Makeup,
    rms: rms::RmsWindow,
    bypassed: bool,
    // DSP state (zero RT allocations)
    delay: Box<[StereoFrame; MAX_LOOKAHEAD]>,
    key_delay: Box<[StereoFrame; MAX_LOOKAHEAD]>,
    write_pos: usize,
    // Flush the entire ring, including slots that a longer lookahead could expose.
    pending: usize,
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
            path: Path::Level,
            window_ms: 0.,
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
            v2: false,
            v3: false,
            v4: false,
            styles: styles::Styles::default(),
            makeup: makeup::Makeup::new(spec.sample_rate().max(8_000.) as f32),
            rms: rms::RmsWindow::new(spec.sample_rate().max(8_000.) as f32, 0.),
            bypassed: false,
            delay: Box::new([[0.0; 2]; MAX_LOOKAHEAD]),
            key_delay: Box::new([[0.0; 2]; MAX_LOOKAHEAD]),
            write_pos: 0,
            pending: 0,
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

    pub fn latency_frames(&self) -> usize {
        if self.bypassed || self.lookahead_ms <= 0.05 {
            0
        } else {
            ((self.sample_rate * self.lookahead_ms * 0.001).round() as usize)
                .clamp(1, MAX_LOOKAHEAD - 1)
        }
    }

    fn reset_style(&mut self) {
        self.styles = styles::Styles::default();
        self.hold_left = [0; 3];
        self.auto_rel_gr = [0.; 3];
        self.rms_sq = [0.; 3];
    }

    fn run_block(&mut self, frames: &mut [StereoFrame], sidechain: Option<&[StereoFrame]>) {
        if self.bypassed || frames.is_empty() {
            self.last_gr_db = 0.0;
            return;
        }
        let sr = self.sample_rate.max(8_000.0);
        if self.v4 && self.style >= 2 {
            self.styles.prepare(
                self.style,
                sr,
                self.attack_ms,
                self.release_ms,
                self.window_ms,
            );
        }
        if self.auto_makeup && self.makeup.fast_start() {
            self.makeup.prepare_onset(
                sidechain.is_none(),
                self.threshold_db,
                self.ratio,
                self.range_db,
                self.attack_ms,
            );
        }
        let pending_key = if self.v3 && self.style == 1 {
            // Start attack at the lower edge of the knee after a rest.
            self.rms.floor = 10f32.powf((self.threshold_db - 0.5 * self.knee_db) / 20.);
            MAX_LOOKAHEAD.max(2 * self.rms.len())
        } else {
            MAX_LOOKAHEAD
        };
        self.pending = if frames.iter().any(|[l, r]| (l.to_bits() | r.to_bits()) != 0) {
            pending_key
        } else {
            self.pending.saturating_sub(frames.len())
        };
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
            _ if self.window_ms > 0. => self.window_ms * 0.001,
            2 => 0.025,
            3 => 0.003,
            _ => 0.010,
        };
        let rms_coeff = (-1.0 / (rms_window * sr)).exp();
        let hold_limit = (self.hold_ms * 0.001 * sr).round().max(0.0) as usize;
        let sc_gain = 10.0_f32.powf(self.sc_gain_db / 20.0);
        let auto_db = if self.auto_makeup && !self.v4 {
            Self::auto_makeup_db(self.threshold_db, self.ratio, self.range_db)
        } else {
            0.0
        };
        let makeup_lin = 10.0_f32.powf((self.makeup_db + auto_db) / 20.0);
        let wet = (self.mix_pct * 0.01).clamp(0.0, 1.0);
        let dry = 1.0 - wet;
        let link = (self.link_pct * 0.01).clamp(0.0, 1.0);
        let delay_frames = self.latency_frames();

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
            let write = self.write_pos;
            let read = (write + MAX_LOOKAHEAD - delay_frames) % MAX_LOOKAHEAD;
            self.delay[write] = *frame;
            let proc_frame = self.delay[read];
            self.write_pos = (write + 1) % MAX_LOOKAHEAD;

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

            // Listen switches the monitored source, never the host latency.
            // Keep both rings warm. The detector itself still sees the live key.
            self.key_delay[write] = det;
            if (det[0].to_bits() | det[1].to_bits()) != 0 {
                self.pending = pending_key;
            }
            let [level_l, level_r, level_link] = self.detect(det, rms_coeff);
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

            if self.sc_listen && !(self.v4 && (self.auto_makeup || !self.makeup.silent())) {
                *frame = self.key_delay[read];
            } else {
                let gain_l = 10.0_f32.powf(-gr_l / 20.0);
                let gain_r = 10.0_f32.powf(-gr_r / 20.0);
                let [wet_l, wet_r] = if self.v4 {
                    // Compare the delayed program to the processed return, never
                    // the external key. Manual Output stays an intentional trim.
                    let shaped = [
                        self.saturate(proc_frame[0] * gain_l),
                        self.saturate(proc_frame[1] * gain_r),
                    ];
                    let gain = if self.auto_makeup || !self.makeup.silent() {
                        self.makeup.apply(proc_frame, shaped, self.key_delay[read]) * makeup_lin
                    } else {
                        makeup_lin
                    };
                    [shaped[0] * gain, shaped[1] * gain]
                } else {
                    // Retain the order of gain, rounding and drive for saved mixes.
                    [
                        self.saturate(proc_frame[0] * (gain_l * makeup_lin)),
                        self.saturate(proc_frame[1] * (gain_r * makeup_lin)),
                    ]
                };
                *frame = if self.sc_listen {
                    self.key_delay[read]
                } else {
                    [
                        dry * proc_frame[0] + wet * wet_l,
                        dry * proc_frame[1] + wet * wet_r,
                    ]
                };
            }
        }
        self.last_gr_db = block_gr;
    }
}

impl Primitive for Compressor {
    fn set_v2(&mut self, active: bool) {
        // Convert detector memory when switching, leaving the lookahead ring intact.
        if self.v2 != active && self.path == Path::Level {
            for e in &mut self.env_db {
                *e = if active {
                    10f32.powf(*e / 20.)
                } else {
                    20. * e.max(1e-5).log10()
                };
            }
        }
        self.v2 = active;
    }
    fn set_v3(&mut self, active: bool) {
        if self.v3 != active {
            self.rms.reset();
            if self.style == 1 {
                self.rms_sq = [0.; 3];
            }
            self.v3 = active;
        }
    }
    fn set_v4(&mut self, active: bool) {
        if self.v4 == active {
            return;
        }
        self.v4 = active;
        if self.style >= 2 {
            self.reset_style();
        }
        self.makeup.set_enabled(active && self.auto_makeup);
        self.makeup.reset();
    }
    fn set_v5(&mut self, active: bool) {
        self.makeup.set_fast_start(active);
    }
    fn set_v6(&mut self, active: bool) {
        self.makeup.set_repeats(active);
    }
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
            MODE => {
                let mode = value.round() as u8;
                if self.v4 && mode != self.style {
                    self.reset_style();
                }
                if self.v3 && mode != self.style && (mode == 1 || self.style == 1) {
                    self.rms.reset();
                    self.rms_sq = [0.; 3];
                }
                self.style = mode;
            }
            SC_GAIN => self.sc_gain_db = value,
            SC_HP => self.sc_hp_hz = value,
            LOOKAHEAD => self.lookahead_ms = value,
            HOLD => self.hold_ms = value,
            RANGE => self.range_db = value,
            AUTO_RELEASE => self.auto_release = value.round() >= 1.0,
            SC_LP => self.sc_lp_hz = value,
            SC_LISTEN => self.sc_listen = value.round() >= 1.0,
            LINK => self.link_pct = value,
            AUTO_MAKEUP => {
                let enabled = value.round() >= 1.;
                if self.v4 && self.auto_makeup != enabled {
                    self.makeup.set_enabled(enabled);
                }
                self.auto_makeup = enabled;
            }
            DRIVE => self.drive_pct = value,
            _ => unreachable!(),
        }
        Ok(())
    }

    fn prepare(&mut self, specification: ProcessSpec) {
        self.sample_rate = specification.sample_rate().max(8_000.0) as f32;
        let fast_start = self.makeup.fast_start();
        let repeats = self.makeup.repeats();
        self.makeup = makeup::Makeup::new(self.sample_rate);
        self.makeup.set_fast_start(fast_start);
        self.makeup.set_repeats(repeats);
        self.makeup.set_enabled(self.v4 && self.auto_makeup);
        self.rms = rms::RmsWindow::new(self.sample_rate, self.window_ms);
        self.reset();
    }

    fn process(&mut self, frames: &mut [StereoFrame]) {
        self.run_block(frames, None);
    }

    fn process_sidechain(&mut self, frames: &mut [StereoFrame], sidechain: Option<&[StereoFrame]>) {
        self.run_block(frames, sidechain);
    }

    fn process_silence(&mut self, frames: usize) -> bool {
        if self.v4 && !self.makeup.silent() {
            return false;
        }
        self.advance_silent_detector(frames)
    }

    fn gain_reduction_db(&self) -> f32 {
        self.last_gr_db
    }

    fn reset(&mut self) {
        self.styles = styles::Styles::default();
        self.makeup.reset();
        self.rms.reset();
        self.delay.fill([0.0; 2]);
        self.key_delay.fill([0.0; 2]);
        self.write_pos = 0;
        self.pending = 0;
        self.env_db = if self.path == Path::Level && !self.v2 {
            [-96.; 3]
        } else {
            [0.; 3]
        };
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
    fn listen_keeps_key_and_program_on_the_same_delayed_timeline() {
        let mut comp = Compressor::new(ProcessSpec::new(48_000.).unwrap());
        comp.set_parameter(LOOKAHEAD, 10.).unwrap();
        comp.set_parameter(MIX, 0.).unwrap();
        let mut program = [[0.; 2]; 128];
        program[1] = [0.25; 2];
        let mut key = [[0.; 2]; 128];
        key[0] = [0.75, -0.5];
        comp.process_sidechain(&mut program, Some(&key));
        assert_eq!(program, [[0.; 2]; 128]);
        comp.set_parameter(SC_LISTEN, 1.).unwrap();
        assert_eq!(comp.latency_frames(), 480);
        let mut output = [[0.; 2]; 353];
        comp.process(&mut output);
        assert!(output[..352].iter().all(|x| *x == [0.; 2]));
        assert_eq!(output[352], key[0]);
        comp.set_parameter(SC_LISTEN, 0.).unwrap();
        comp.process(&mut output);
        assert_eq!(output[0], [0.25; 2]);
        comp.reset();
        comp.set_parameter(SC_LISTEN, 1.).unwrap();
        comp.process_sidechain(&mut [[0.; 2]; 128], Some(&key));
        assert!(
            !comp.process_silence(353),
            "a pending external key must not sleep"
        );
    }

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
