//! Ableton Live Echo-style stereo delay: Stereo / Ping-Pong / Mid-Side, HP/LP filter in
//! the feedback loop, warm tape saturation (`drive`), and subtle modulation (`wobble`).
//! No allocations or locks in `process`; buffers are preallocated on construction.
use crate::{
    ParameterId, Primitive, PrimitiveError, PrimitiveInfo, ProcessSpec, SignalProperty, StereoFrame,
};

mod controls;
pub use controls::*;

// Allocate at prepare time for one whole note at 20 BPM plus the 4.5 ms
// modulation range. Cap allocation at the highest supported sample rate.
fn delay_capacity(sr: f32) -> usize {
    (sr.min(192_000.) * 12.005).ceil() as usize + 4
}

const LEGACY_DELAY_SAMPLES: usize = 384_000;

pub struct Echo {
    sample_rate: f32,
    tempo_bpm: f64,
    v2: bool,
    v3: bool,
    bypassed: bool,
    mode: u8,
    time_l_ms: f32,
    time_r_ms: f32,
    feedback_pct: f32,
    hp_hz: f32,
    lp_hz: f32,
    drive_pct: f32,
    wobble_pct: f32,
    mix_pct: f32,
    sync: bool,
    div_l: u8,
    div_r: u8,

    // Preallocated internal state
    buf_l: Box<[f32]>,
    buf_r: Box<[f32]>,
    write_pos: usize,
    smooth_delay_l: f64,
    smooth_delay_r: f64,
    delay_initialized: bool,
    hp_prev_in: [f32; 2],
    hp_prev_out: [f32; 2],
    lp_state: [f32; 2],
    lfo_phase: f32,
    pending: usize,
}

impl Echo {
    pub const INFO: &'static PrimitiveInfo = &PrimitiveInfo {
        id: "elevate.time.echo",
        name: "Hay Echo",
        properties: &[SignalProperty::Time, SignalProperty::Spatial],
        parameters: PARAMETERS,
    };

    pub fn new(specification: ProcessSpec) -> Self {
        let sr = specification.sample_rate().max(8_000.0) as f32;
        let capacity = delay_capacity(sr);
        let init_delay = f64::from(375.0 * 0.001 * sr);
        Self {
            sample_rate: sr,
            tempo_bpm: 120.0,
            v2: false,
            v3: false,
            bypassed: false,
            mode: MODE_STEREO,
            time_l_ms: 375.0,
            time_r_ms: 375.0,
            feedback_pct: 42.0,
            hp_hz: 120.0,
            lp_hz: 6500.0,
            drive_pct: 15.0,
            wobble_pct: 12.0,
            mix_pct: 30.0,
            sync: false,
            div_l: 3,
            div_r: 3,
            buf_l: vec![0.0; capacity].into_boxed_slice(),
            buf_r: vec![0.0; capacity].into_boxed_slice(),
            write_pos: 0,
            smooth_delay_l: init_delay,
            smooth_delay_r: init_delay,
            delay_initialized: false,
            hp_prev_in: [0.0; 2],
            hp_prev_out: [0.0; 2],
            lp_state: [0.0; 2],
            lfo_phase: 0.0,
            pending: 0,
        }
    }

    fn max_delay(&self) -> f32 {
        let capacity = self.buf_l.len();
        let len = if self.v3 {
            capacity
        } else {
            capacity.min(LEGACY_DELAY_SAMPLES)
        };
        (len - 4) as f32
    }

    fn delay_targets(&self, sr: f32) -> (f32, f32, f32) {
        let max_d = self.max_delay();
        let eff_l_ms = if self.sync {
            division_ms(self.div_l, self.tempo_bpm)
        } else {
            self.time_l_ms
        };
        let eff_r_ms = if self.sync {
            division_ms(self.div_r, self.tempo_bpm)
        } else {
            self.time_r_ms
        };
        let samples = |ms: f32| {
            let value = if self.v3 {
                (f64::from(ms) * f64::from(sr) / 1000.) as f32
            } else {
                ms.min(2000.) * 0.001 * sr
            };
            value.clamp(1., max_d)
        };
        let target_l = samples(eff_l_ms);
        let target_r = samples(eff_r_ms);
        let delay_smooth = (-1.0 / (0.025 * sr)).exp();

        (target_l, target_r, delay_smooth)
    }

    // Long delays in f32 can stall hundreds of samples short after a tempo
    // change. Keep the legacy recurrence in f32 for existing sessions.
    #[inline]
    fn advance_delays(&mut self, left: f32, right: f32, smooth: f32) {
        if !self.delay_initialized {
            self.smooth_delay_l = f64::from(left);
            self.smooth_delay_r = f64::from(right);
            self.delay_initialized = true;
            return;
        }
        let advance = |current: f64, target: f32| {
            if self.v3 {
                let t = f64::from(target);
                t + (current - t) * f64::from(smooth)
            } else {
                f64::from(target + (current as f32 - target) * smooth)
            }
        };
        self.smooth_delay_l = advance(self.smooth_delay_l, left);
        self.smooth_delay_r = advance(self.smooth_delay_r, right);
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

    #[inline]
    fn saturate(sample: f32, drive: f32) -> f32 {
        if drive <= 0.001 {
            return sample.clamp(-4.0, 4.0);
        }
        let g = 1.0 + drive * 3.5;
        (sample * g).tanh() / g.tanh().max(0.1)
    }
}

impl Primitive for Echo {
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
            TIME_L => self.time_l_ms,
            TIME_R => self.time_r_ms,
            FEEDBACK => self.feedback_pct,
            HP_HZ => self.hp_hz,
            LP_HZ => self.lp_hz,
            DRIVE => self.drive_pct,
            WOBBLE => self.wobble_pct,
            MIX => self.mix_pct,
            SYNC => {
                if self.sync {
                    1.0
                } else {
                    0.0
                }
            }
            DIV_L => f32::from(self.div_l),
            DIV_R => f32::from(self.div_r),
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
            TIME_L => self.time_l_ms = value,
            TIME_R => self.time_r_ms = value,
            FEEDBACK => self.feedback_pct = value,
            HP_HZ => self.hp_hz = value,
            LP_HZ => self.lp_hz = value,
            DRIVE => self.drive_pct = value,
            WOBBLE => self.wobble_pct = value,
            MIX => self.mix_pct = value,
            SYNC => self.sync = value >= 0.5,
            DIV_L => self.div_l = value.round().clamp(0.0, 8.0) as u8,
            DIV_R => self.div_r = value.round().clamp(0.0, 8.0) as u8,
            _ => unreachable!(),
        }
        Ok(())
    }

    fn prepare(&mut self, specification: ProcessSpec) {
        self.sample_rate = specification.sample_rate().max(8_000.0) as f32;
        let capacity = delay_capacity(self.sample_rate);
        if self.buf_l.len() != capacity {
            self.buf_l = vec![0.; capacity].into_boxed_slice();
            self.buf_r = vec![0.; capacity].into_boxed_slice();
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
        let read = if self.v2 {
            super::interpolation::read
        } else {
            Self::read_linear
        };
        let sr = self.sample_rate.max(8_000.0);
        let max_d = self.max_delay();
        let (target_l, target_r, delay_smooth) = self.delay_targets(sr);
        let fb = (self.feedback_pct / 100.0).clamp(0.0, 0.95);
        let drive = (self.drive_pct / 100.0).clamp(0.0, 1.0);
        let wobble_depth_samples = (self.wobble_pct / 100.0).clamp(0.0, 1.0) * 0.0045 * sr;
        let lfo_inc = std::f32::consts::TAU * 0.65 / sr;
        let wet = (self.mix_pct / 100.0).clamp(0.0, 1.0);
        let dry = 1.0 - wet;

        let dt = 1.0 / sr;
        let hp_rc = 1.0 / (std::f32::consts::TAU * self.hp_hz.clamp(20.0, sr * 0.45));
        let hp_alpha = hp_rc / (hp_rc + dt);
        let lp_rc = 1.0 / (std::f32::consts::TAU * self.lp_hz.clamp(100.0, sr * 0.45));
        let lp_alpha = dt / (lp_rc + dt);

        let len = self.buf_l.len();

        let mut writes = 0u32;
        for frame in frames.iter_mut() {
            self.advance_delays(target_l, target_r, delay_smooth);

            self.lfo_phase += lfo_inc;
            if self.lfo_phase >= std::f32::consts::TAU {
                self.lfo_phase -= std::f32::consts::TAU;
            }
            let mod_l = self.lfo_phase.sin() * wobble_depth_samples;
            let mod_r = (self.lfo_phase + 1.570_796_4).sin() * wobble_depth_samples;

            let dl = (self.smooth_delay_l as f32 + mod_l).clamp(1.0, max_d);
            let dr = (self.smooth_delay_r as f32 + mod_r).clamp(1.0, max_d);

            let tap_l = read(&self.buf_l, self.write_pos, dl);
            let tap_r = read(&self.buf_r, self.write_pos, dr);

            // HP + LP filter + Drive inside the feedback loop (analog tone).
            let mut proc = [tap_l, tap_r];
            for ch in 0..2 {
                let hp = hp_alpha * (self.hp_prev_out[ch] + proc[ch] - self.hp_prev_in[ch]);
                let hp = if hp.abs() < 1e-24 { 0.0 } else { hp };
                self.hp_prev_in[ch] = proc[ch];
                self.hp_prev_out[ch] = hp;
                let lp = self.lp_state[ch] + lp_alpha * (hp - self.lp_state[ch]);
                let lp = if lp.abs() < 1e-24 { 0.0 } else { lp };
                self.lp_state[ch] = lp;
                // In V1 normalizing by tanh(g) made the low-level loop gain
                // exceed one even at modest feedback. Unity slope at rest.
                let sat = if self.v2 && drive > 0.001 {
                    let g = 1. + 3.5 * drive;
                    (lp * g).tanh() / g
                } else {
                    Self::saturate(lp, drive)
                };
                proc[ch] = if sat.abs() < 1e-24 { 0.0 } else { sat };
            }

            let in_l = frame[0];
            let in_r = frame[1];

            let (write_l, write_r, out_l, out_r) = match self.mode {
                MODE_PING_PONG => {
                    // Input summed to mono into L with cross-channel L <-> R bounce.
                    let mono = 0.5 * (in_l + in_r);
                    let wl = mono + proc[1] * fb;
                    let wr = proc[0] * fb;
                    (wl, wr, proc[0], proc[1])
                }
                MODE_MID_SIDE => {
                    let mid = 0.5 * (in_l + in_r);
                    let side = 0.5 * (in_l - in_r);
                    let wl = mid + proc[0] * fb;
                    let wr = side + proc[1] * fb;
                    let ol = proc[0] + proc[1];
                    let or = proc[0] - proc[1];
                    (wl, wr, ol, or)
                }
                _ => {
                    // Independent L / R stereo
                    let wl = in_l + proc[0] * fb;
                    let wr = in_r + proc[1] * fb;
                    (wl, wr, proc[0], proc[1])
                }
            };

            self.buf_l[self.write_pos] = if write_l.is_finite() && write_l.abs() >= 1e-24 {
                write_l.clamp(-4.0, 4.0)
            } else {
                0.0
            };
            self.buf_r[self.write_pos] = if write_r.is_finite() && write_r.abs() >= 1e-24 {
                write_r.clamp(-4.0, 4.0)
            } else {
                0.0
            };
            writes |= self.buf_l[self.write_pos].to_bits() | self.buf_r[self.write_pos].to_bits();
            self.write_pos = (self.write_pos + 1) % len;

            let mix_l = in_l * dry + out_l * wet;
            let mix_r = in_r * dry + out_r * wet;
            frame[0] = if mix_l.abs() < 1e-24 { 0.0 } else { mix_l };
            frame[1] = if mix_r.abs() < 1e-24 { 0.0 } else { mix_r };
        }
        // Count writes, not audible repeats. Changing tempo can expose any
        // previously written sample, even after a long silent gap.
        self.pending = if writes == 0 {
            self.pending.saturating_sub(frames.len())
        } else {
            len
        };
    }

    fn process_silence(&mut self, frames: usize) -> bool {
        if self.bypassed
            || frames == 0
            || self.hp_prev_in != [0.; 2]
            || self.hp_prev_out != [0.; 2]
            || self.lp_state != [0.; 2]
        {
            return false;
        }
        let sr = self.sample_rate.max(8_000.);
        let (left, right, smooth) = self.delay_targets(sr);
        let len = self.buf_l.len();
        // A smoothed delay stays between the current tap and its target.
        // Include modulation and interpolation neighbours, and recheck on
        // every block in case a new tempo brings older audio back into range.
        let oldest = left
            .max(right)
            .max(self.smooth_delay_l as f32)
            .max(self.smooth_delay_r as f32);
        let horizon = (oldest + sr * 0.0045).ceil() as usize + 4;
        if self.pending > len.saturating_sub(horizon) {
            return false;
        }
        let inc = std::f32::consts::TAU * 0.65 / sr;
        // Repeated f32 additions preserve the exact modulation phase.
        for _ in 0..frames {
            self.advance_delays(left, right, smooth);
            self.lfo_phase += inc;
            if self.lfo_phase >= std::f32::consts::TAU {
                self.lfo_phase -= std::f32::consts::TAU;
            }
        }
        if self.pending > 0 {
            let count = frames.min(len);
            let first = count.min(len - self.write_pos);
            for buf in [&mut self.buf_l, &mut self.buf_r] {
                buf[self.write_pos..self.write_pos + first].fill(0.);
                buf[..count - first].fill(0.);
            }
            self.pending = self.pending.saturating_sub(frames);
        }
        self.write_pos = (self.write_pos + frames) % len;
        true
    }

    fn reset(&mut self) {
        self.buf_l.fill(0.0);
        self.buf_r.fill(0.0);
        self.write_pos = 0;
        let max_d = self.max_delay();
        self.smooth_delay_l =
            f64::from((self.time_l_ms * 0.001 * self.sample_rate).clamp(1.0, max_d));
        self.smooth_delay_r =
            f64::from((self.time_r_ms * 0.001 * self.sample_rate).clamp(1.0, max_d));
        self.delay_initialized = false;
        self.hp_prev_in = [0.0; 2];
        self.hp_prev_out = [0.0; 2];
        self.lp_state = [0.0; 2];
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
    fn echo_produces_delayed_repeats_and_ping_pong_alternates_channels() {
        let spec = ProcessSpec::new(48_000.0).unwrap();
        let mut echo = Echo::new(spec);
        echo.set_parameter(MODE, f32::from(MODE_PING_PONG)).unwrap();
        echo.set_parameter(TIME_L, 10.0).unwrap(); // 480 samples
        echo.set_parameter(TIME_R, 10.0).unwrap(); // 480 samples
        echo.set_parameter(FEEDBACK, 60.0).unwrap();
        echo.set_parameter(WOBBLE, 0.0).unwrap();
        echo.set_parameter(MIX, 100.0).unwrap();
        echo.reset();

        let mut frames = vec![[0.0; 2]; 2000];
        frames[0] = [1.0, 1.0];
        echo.process(&mut frames);

        // First echo (~480) appears on L, second (~960) appears on R.
        let l1 = frames[475..486]
            .iter()
            .map(|f| f[0].abs())
            .fold(0.0_f32, f32::max);
        let r1 = frames[475..486]
            .iter()
            .map(|f| f[1].abs())
            .fold(0.0_f32, f32::max);
        let r2 = frames[955..966]
            .iter()
            .map(|f| f[1].abs())
            .fold(0.0_f32, f32::max);
        assert!(l1 > 0.25, "expected first ping-pong echo on L, got {l1}");
        assert!(
            r1 < 0.02,
            "R should remain nearly silent on tap 1, got {r1}"
        );
        assert!(r2 > 0.10, "expected second ping-pong echo on R, got {r2}");
    }

    #[test]
    fn echo_sync_mode_tracks_daw_bpm_divisions_accurately() {
        let spec = ProcessSpec::new(48_000.0).unwrap();
        let mut echo = Echo::new(spec);
        echo.set_parameter(SYNC, 1.0).unwrap();
        echo.set_parameter(DIV_L, 0.0).unwrap(); // 1/16 = 0.25 beats
        echo.set_parameter(DIV_R, 0.0).unwrap();
        echo.set_parameter(WOBBLE, 0.0).unwrap();
        echo.set_parameter(MIX, 100.0).unwrap();
        // At 300 BPM, 1/16 = 0.25 * 60000 / 300 = 50 ms = 2400 samples @ 48 kHz.
        echo.set_tempo_bpm(300.0);
        echo.reset();

        let mut frames = vec![[0.0; 2]; 3000];
        frames[0] = [1.0, 1.0];
        echo.process(&mut frames);

        let peak_at_50ms = frames[2395..2406]
            .iter()
            .map(|f| f[0].abs())
            .fold(0.0_f32, f32::max);
        assert!(
            peak_at_50ms > 0.25,
            "expected Sync 1/16 @ 300 BPM echo at sample 2400, got {peak_at_50ms}"
        );
    }

    #[test]
    fn whole_note_respects_slow_project_tempos_and_legacy_recall() {
        let mut echo = Echo::new(ProcessSpec::new(48_000.).unwrap());
        echo.set_v2(true);
        for (key, val) in [
            (SYNC, 1.),
            (DIV_L, 8.),
            (DIV_R, 8.),
            (WOBBLE, 0.),
            (MIX, 100.),
            (FEEDBACK, 0.),
        ] {
            echo.set_parameter(key, val).unwrap();
        }
        for (v3, bpm, rate, sample) in [
            (false, 100., 48_000., 96_000),
            (true, 100., 48_000., 115_200),
            (true, 20., 8_000., 96_000),
            (true, 100., 96_000., 230_400),
        ] {
            echo.set_v3(v3);
            echo.set_tempo_bpm(bpm);
            echo.prepare(ProcessSpec::new(rate).unwrap());
            let mut block = vec![[0., 0.]; sample + 1];
            block[0] = [0.6; 2];
            for chunk in block.chunks_mut(237) {
                echo.process(chunk);
            }
            assert!(block[..sample].iter().flatten().all(|x| *x == 0.));
            assert!(block[sample].iter().all(|x| *x > 0.1));
        }
    }

    #[test]
    fn ping_pong_crosses_only_after_one_full_trip_through_each_delay() {
        let mut echo = Echo::new(ProcessSpec::new(48_000.).unwrap());
        echo.set_v2(true);
        echo.set_v3(true);
        for (key, val) in [
            (MODE, 1.),
            (TIME_L, 250.),
            (TIME_R, 375.),
            (MIX, 100.),
            (WOBBLE, 0.),
            (DRIVE, 0.),
        ] {
            echo.set_parameter(key, val).unwrap();
        }
        for feedback in [0., 50.] {
            echo.set_parameter(FEEDBACK, feedback).unwrap();
            echo.reset();
            let mut block = vec![[0., 0.]; 48_000];
            block[0] = [1.; 2];
            echo.process(&mut block);
            let onset = |ch: usize| block.iter().position(|f| f[ch].abs() > 0.001);
            assert_eq!(onset(0), Some(12_000));
            assert_eq!(onset(1), (feedback > 0.).then_some(30_000));
        }
    }

    #[test]
    fn a_longer_tempo_tap_can_recover_older_history_after_an_idle_block() {
        let render = |sleep| {
            let mut echo = Echo::new(ProcessSpec::new(8_000.).unwrap());
            echo.set_v2(true);
            echo.set_v3(true);
            for (key, value) in [
                (SYNC, 1.),
                (DIV_L, 0.),
                (DIV_R, 0.),
                (WOBBLE, 0.),
                (FEEDBACK, 0.),
                (MIX, 100.),
            ] {
                echo.set_parameter(key, value).unwrap();
            }
            echo.set_tempo_bpm(300.);
            let mut start = vec![[0.; 2]; 3200];
            start[0] = [1.; 2];
            for chunk in start.chunks_mut(256) {
                echo.process(chunk);
            }
            if sleep {
                assert!(echo.process_silence(2000));
            } else {
                echo.process(&mut vec![[0.; 2]; 2000]);
            }
            echo.set_parameter(DIV_L, 8.).unwrap();
            echo.set_tempo_bpm(120.);
            let mut tail = vec![[0.; 2]; 12_000];
            for frames in tail.chunks_mut(157) {
                if !sleep || !echo.process_silence(frames.len()) {
                    echo.process(frames);
                }
            }
            tail
        };
        let reference = render(false);
        assert!(reference[10_800][0] > 0.1);
        assert_eq!(render(true), reference);
    }
}
