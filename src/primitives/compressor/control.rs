//! Independent detector, smoothing and static transfer stages.
use super::Compressor;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum Path {
    #[default]
    Level = 0,
    Reduction = 1,
    Instant = 2,
}

impl Compressor {
    // Probe the exact zero-input fixed point using the normal detector. On
    // release or hold we decline the shortcut and run the unmodified block.
    pub(super) fn advance_silent_detector(&mut self, frames: usize) -> bool {
        let rms = self.v3 && self.style == 1;
        let colored = self.v4 && self.style >= 2;
        if self.bypassed
            || frames == 0
            || (rms && !self.rms.full)
            || self.pending != 0
            || self.hp_prev_in != [0.; 2]
            || self.hp_prev_out != [0.; 2]
            || self.lp_prev_out != [0.; 2]
            || self.rms_sq != [0.; 3]
            || (colored && !self.styles.idle(self.link_pct * 0.01 >= 0.999))
            || self.hold_left != [0; 3]
        {
            return false;
        }
        let styles = self.styles;
        let env = self.env_db;
        let auto = self.auto_rel_gr;
        let meter = self.last_gr_db;
        let pos = self.write_pos;
        // Once pending has elapsed the window contains only zeros. Restore
        // its cursor after the probe to keep future sum rebases sample-exact.
        let rms_pos = self.rms.pos;
        self.run_block(&mut [[0.; 2]], None);
        self.rms.pos = rms_pos;
        // Only the release history can still be moving when the envelope is
        // stable. In manual, non-Opto mode it cannot feed back into the detector.
        let advance_auto = auto != self.auto_rel_gr;
        if env != self.env_db
            || self.hold_left != [0; 3]
            || (advance_auto && (self.style == 2 || self.auto_release || self.last_gr_db != 0.))
        {
            self.styles = styles;
            self.env_db = env;
            self.auto_rel_gr = auto;
            self.last_gr_db = meter;
            self.hold_left = [0; 3];
            self.write_pos = pos;
            return false;
        }
        if advance_auto {
            let coeff = (-1. / (0.350 * self.sample_rate)).exp();
            let first = if self.link_pct * 0.01 >= 0.999 { 2 } else { 0 };
            for v in &mut self.auto_rel_gr[first..] {
                for _ in 1..frames {
                    let next = *v * coeff;
                    if next == *v {
                        break;
                    }
                    *v = next;
                }
            }
        }
        self.write_pos = (pos + frames) % super::MAX_LOOKAHEAD;
        if rms {
            self.rms.pos = (rms_pos + frames) % self.rms.len();
        }
        true
    }

    /// Called while preparing the graph, outside the audio callback.
    pub fn configure_detector(&mut self, path: Path, window_ms: f32) {
        if self.path != path {
            self.env_db = if path == Path::Level && !self.v2 {
                [-96.; 3]
            } else {
                [0.; 3]
            };
            self.hold_left = [0; 3];
            self.auto_rel_gr = [0.; 3];
            self.styles = super::styles::Styles::default();
        }
        self.path = path;
        let window_ms = if window_ms.is_finite() && window_ms > 0. {
            window_ms.clamp(0.1, 200.)
        } else {
            0.
        };
        if self.window_ms != window_ms {
            self.window_ms = window_ms;
            self.rms = super::rms::RmsWindow::new(self.sample_rate, window_ms);
        }
    }

    pub(super) fn detect(&mut self, det: [f32; 2], rms_coeff: f32) -> [f32; 3] {
        if self.v4 && self.style >= 2 {
            return self.styles.detect(det);
        }
        if self.v3 && self.style == 1 {
            return self.rms.push(det);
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

        [level_l, level_r, level_link]
    }

    fn envelope(
        &mut self,
        idx: usize,
        level_db: f32,
        attack_coeff: f32,
        base_release_ms: f32,
        hold_limit: usize,
        sr: f32,
    ) -> f32 {
        if self.v4 && self.style >= 2 {
            return self.styles.envelope(
                idx,
                level_db,
                &mut self.env_db[idx],
                &mut self.hold_left[idx],
                hold_limit,
                self.auto_release.then_some(self.auto_rel_gr[idx]),
            );
        }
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

        self.env_db[idx]
    }

    fn reduction(&self, db: f32) -> f32 {
        (db - Self::transfer_db(db, self.threshold_db, self.ratio, self.knee_db))
            .clamp(0., self.range_db.max(0.))
    }
    pub(super) fn update_channel_gr(
        &mut self,
        idx: usize,
        level_lin: f32,
        attack_coeff: f32,
        base_release_ms: f32,
        hold_limit: usize,
        sr: f32,
    ) -> f32 {
        // V2 follows amplitude before conversion. In log space the arbitrary
        // -100 dB silence floor was delaying the attack after every rest.
        let linear = self.v2 && self.path == Path::Level;
        let level_lin = if linear {
            if self.v3 && self.style == 1 {
                self.env_db[idx] = self.env_db[idx].max(self.rms.floor);
            }
            let x = self.envelope(
                idx,
                level_lin,
                attack_coeff,
                base_release_ms,
                hold_limit,
                sr,
            );
            if x < 1e-22 {
                self.env_db[idx] = 0.;
            }
            x
        } else {
            level_lin
        };
        let level_db = if level_lin <= 1e-5 {
            -100.0
        } else {
            20.0 * level_lin.log10()
        };

        let gr_db = match self.path {
            Path::Level if linear => self.reduction(level_db),
            Path::Level => {
                let env =
                    self.envelope(idx, level_db, attack_coeff, base_release_ms, hold_limit, sr);
                self.reduction(env)
            }
            Path::Reduction => {
                let target = self.reduction(level_db);
                self.envelope(idx, target, attack_coeff, base_release_ms, hold_limit, sr)
                    .clamp(0., self.range_db.max(0.))
            }
            Path::Instant => self.reduction(level_db),
        };
        if self.v4 && self.style >= 2 && !self.auto_release {
            self.auto_rel_gr[idx] = 0.;
            return gr_db;
        }
        let auto_coeff = (-1.0 / (0.350 * sr)).exp();
        self.auto_rel_gr[idx] = gr_db + (self.auto_rel_gr[idx] - gr_db) * auto_coeff;
        if self.v4 && self.style >= 2 && self.auto_rel_gr[idx] < 1e-8 {
            self.auto_rel_gr[idx] = 0.;
        }
        gr_db
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::primitives::compressor::{ATTACK, MODE, THRESHOLD};
    use crate::{Primitive, ProcessSpec};
    fn render(path: Path, window: f32, external: bool) -> Vec<[f32; 2]> {
        let mut comp = Compressor::new(ProcessSpec::new(48_000.).unwrap());
        comp.configure_detector(path, window);
        comp.set_parameter(ATTACK, 10.).unwrap();
        comp.set_parameter(THRESHOLD, -24.).unwrap();
        comp.set_parameter(MODE, 1.).unwrap();
        comp.reset();
        let mut data = vec![[0.01; 2]; 4096];
        let key = vec![[0.9; 2]; 4096];
        comp.process_sidechain(&mut data, external.then_some(&key[..]));
        data
    }
    #[test]
    fn control_order_changes_transients_and_preserves_main_audio_source() {
        let level = render(Path::Level, 0., true);
        let gain = render(Path::Reduction, 0., true);
        let direct = render(Path::Instant, 0., true);
        assert!(level[180][0] > gain[180][0] && gain[180][0] > direct[180][0]);
        assert_eq!(render(Path::Reduction, 0., false)[4095], [0.01; 2]);
        assert!(render(Path::Instant, 50., true)[180][0] > direct[180][0]);
        assert!(
            level
                .iter()
                .chain(&gain)
                .chain(&direct)
                .flatten()
                .all(|&v| v.is_finite() && (0.0..=0.01).contains(&v))
        );
    }
}
