use super::Plan;
use crate::audio::vst3::TransportContext;
use elevate::musical::fx::FxId;

// History belongs to the stream. Publishing a new rack preserves crossover filter
// state by ID. Bounce and live monitoring maintain independent histories.
#[derive(Clone, Copy, Default)]
struct BiquadSvf {
    ic1eq: f64,
    ic2eq: f64,
}

impl BiquadSvf {
    #[inline]
    fn butterworth_coeffs(hz: f64, rate: u32) -> (f64, f64, f64) {
        let ratio = (hz / f64::from(rate.max(1))).clamp(1e-4, 0.49);
        let g = (std::f64::consts::PI * ratio).tan();
        let a1 = 1.0 / (1.0 + g * (g + std::f64::consts::SQRT_2));
        let a2 = g * a1;
        let a3 = g * a2;
        (a1, a2, a3)
    }

    #[inline]
    fn lp(&mut self, x: f64, a1: f64, a2: f64, a3: f64) -> f64 {
        let v3 = x - self.ic2eq;
        let v1 = a1 * self.ic1eq + a2 * v3;
        let v2 = self.ic2eq + a2 * self.ic1eq + a3 * v3;
        self.ic1eq = 2.0 * v1 - self.ic1eq;
        self.ic2eq = 2.0 * v2 - self.ic2eq;
        v2
    }

    #[inline]
    fn hp(&mut self, x: f64, a1: f64, a2: f64, a3: f64) -> f64 {
        let v3 = x - self.ic2eq;
        let v1 = a1 * self.ic1eq + a2 * v3;
        let v2 = self.ic2eq + a2 * self.ic1eq + a3 * v3;
        self.ic1eq = 2.0 * v1 - self.ic1eq;
        self.ic2eq = 2.0 * v2 - self.ic2eq;
        x - std::f64::consts::SQRT_2 * v1 - v2
    }
}

/// Phase-coherent 24 dB/oct Linkwitz-Riley (LR4) state for one stereo crossover node.
#[derive(Clone, Copy)]
struct CrossoverState {
    lp: [[BiquadSvf; 2]; 2],
    hp: [[BiquadSvf; 2]; 2],
    cur_hz: f64,
    rate: u32,
    mix: [f32; 2],
}

impl CrossoverState {
    fn new(hz: u16, rate: u32) -> Self {
        Self {
            lp: [[BiquadSvf::default(); 2]; 2],
            hp: [[BiquadSvf::default(); 2]; 2],
            cur_hz: f64::from(hz.max(20)),
            rate,
            mix: [1.; 2],
        }
    }
}
pub(crate) struct CrossoverHistory {
    filters: Vec<(FxId, CrossoverState)>,
    branch_levels: Vec<(FxId, f32)>,
    output_levels: Vec<(FxId, f32)>,
}
impl CrossoverHistory {
    pub fn new() -> Self {
        Self {
            filters: Vec::with_capacity(256),
            branch_levels: Vec::with_capacity(256),
            output_levels: Vec::with_capacity(256),
        }
    }
    pub(super) fn apply_branch_gain(
        &mut self,
        id: FxId,
        target: f32,
        frames: &mut [[f32; 2]],
        rate: u32,
    ) {
        Self::ramp(&mut self.branch_levels, id, target, frames, rate)
    }
    // Independent state: a parallel branch can have both a fader and a matched effect.
    pub(super) fn apply_output_trim(
        &mut self,
        id: FxId,
        target: f32,
        frames: &mut [[f32; 2]],
        rate: u32,
    ) {
        Self::ramp(&mut self.output_levels, id, target, frames, rate)
    }
    fn ramp(
        levels: &mut Vec<(FxId, f32)>,
        id: FxId,
        target: f32,
        frames: &mut [[f32; 2]],
        rate: u32,
    ) {
        let index = levels
            .iter()
            .position(|(key, _)| *key == id)
            .unwrap_or_else(|| {
                if levels.len() == 256 {
                    levels.remove(0);
                }
                levels.push((id, target));
                levels.len() - 1
            });
        let gain = &mut levels[index].1;
        if *gain == target {
            if target != 1. {
                for f in frames {
                    f[0] *= target;
                    f[1] *= target;
                }
            }
            return;
        }
        let step = 1. / (rate.max(1) as f32 * 0.005).max(1.);
        for sample in frames {
            *gain += (target - *gain).clamp(-step, step);
            sample[0] *= *gain;
            sample[1] *= *gain;
        }
    }
    fn filter(&mut self, id: FxId, initial_hz: u16, rate: u32) -> &mut CrossoverState {
        let i = if let Some(i) = self.filters.iter().position(|s| s.0 == id) {
            i
        } else {
            // A chain has at most 256 nodes. Evict an old ID when rotating projects.
            if self.filters.len() == 256 {
                self.filters.remove(0);
            }
            self.filters
                .push((id, CrossoverState::new(initial_hz, rate)));
            self.filters.len() - 1
        };
        let state = &mut self.filters[i].1;
        if state.rate != rate {
            *state = CrossoverState {
                mix: state.mix,
                ..CrossoverState::new(initial_hz, rate)
            };
        }
        state
    }
    pub(super) fn process(
        &mut self,
        id: FxId,
        hz: u16,
        side: u32,
        low_fx: &Plan,
        high_fx: &Plan,
        frames: &mut [[f32; 2]],
        rate: u32,
        time: Option<TransportContext>,
        delays: &super::convolver::StreamDsp,
        automation: Option<super::FxAutomation<'_>>,
        sidechain: Option<super::SidechainInputs<'_>>,
    ) {
        let sr = rate.max(1);
        let target_hz = f64::from(hz.max(20));
        let hz_slew = 1.0 - (-1.0 / (f64::from(sr) * 0.005)).exp();
        let target = [
            if side == 2 { 0. } else { 1. },
            if side == 1 { 0. } else { 1. },
        ];
        let step = 1. / (sr as f32 * 0.005).max(1.);
        for (n, block) in frames.chunks_mut(128).enumerate() {
            let mut low = [[0.; 2]; 128];
            let mut high = low;
            let mut snapshot = *self.filter(id, hz, sr);
            let steady = (target_hz - snapshot.cur_hz).abs() <= 1e-2;
            let mut coeffs = if steady {
                snapshot.cur_hz = target_hz;
                BiquadSvf::butterworth_coeffs(target_hz, sr)
            } else {
                BiquadSvf::butterworth_coeffs(snapshot.cur_hz, sr)
            };
            for (i, sample) in block.iter().enumerate() {
                if !steady {
                    snapshot.cur_hz += (target_hz - snapshot.cur_hz) * hz_slew;
                    coeffs = BiquadSvf::butterworth_coeffs(snapshot.cur_hz, sr);
                }
                let (a1, a2, a3) = coeffs;
                for ch in 0..2 {
                    let x = f64::from(sample[ch]);
                    let lp1 = snapshot.lp[ch][0].lp(x, a1, a2, a3);
                    let lp2 = snapshot.lp[ch][1].lp(lp1, a1, a2, a3);
                    let hp1 = snapshot.hp[ch][0].hp(x, a1, a2, a3);
                    let hp2 = snapshot.hp[ch][1].hp(hp1, a1, a2, a3);
                    low[i][ch] = lp2 as f32;
                    high[i][ch] = hp2 as f32;
                }
            }
            if !steady && (target_hz - snapshot.cur_hz).abs() <= 1e-2 {
                snapshot.cur_hz = target_hz;
            }
            let mut mix = snapshot.mix;
            *self.filter(id, hz, sr) = snapshot;

            let time = time.map(|t| t.offset(n * 128));
            let sc = sidechain.map(|s| s.subslice(n * 128, block.len()));
            low_fx.process_timed_automated(
                &mut low[..block.len()],
                rate,
                time,
                self,
                delays,
                automation,
                sc,
            );
            high_fx.process_timed_automated(
                &mut high[..block.len()],
                rate,
                time,
                self,
                delays,
                automation,
                sc,
            );
            for (i, frame) in block.iter_mut().enumerate() {
                for (gain, target) in mix.iter_mut().zip(target) {
                    *gain += (target - *gain).clamp(-step, step);
                }
                for ch in 0..2 {
                    frame[ch] = mix[0] * low[i][ch] + mix[1] * high[i][ch];
                }
            }
            self.filter(id, hz, sr).mix = mix;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lr4_crossover_sums_unity_flat_across_spectrum() {
        let rate = 48_000u32;
        let xover_hz = 1_000u16;
        let neutral = Plan::Gain(1.0);
        for &freq in &[125.0_f32, 500.0, 1_000.0, 2_000.0, 8_000.0] {
            let mut history = CrossoverHistory::new();
            let mut frames: Vec<[f32; 2]> = (0..4096)
                .map(|i| {
                    let s = 0.5 * (std::f32::consts::TAU * freq * i as f32 / rate as f32).sin();
                    [s, -s]
                })
                .collect();
            let dummy_plan = Plan::Gain(1.0);
            let delays = super::super::convolver::StreamDsp::prepare(&dummy_plan, None, rate);
            history.process(
                FxId(42),
                xover_hz,
                0,
                &neutral,
                &neutral,
                &mut frames,
                rate,
                None,
                &delays,
                None,
                None,
            );
            let peak = frames[2048..]
                .iter()
                .map(|f| f[0].abs())
                .fold(0.0_f32, f32::max);
            assert!(
                (peak - 0.5).abs() < 0.015,
                "freq {freq} Hz deviated from unity: peak={peak}"
            );
        }
    }

    #[test]
    fn lr4_crossover_isolates_bands_at_24_db_per_octave() {
        let rate = 48_000u32;
        let mut history = CrossoverHistory::new();
        let low_only_plan = Plan::Gain(1.0);
        let high_muted = Plan::Gain(0.0);
        let delays = super::super::convolver::StreamDsp::prepare(&low_only_plan, None, rate);
        // 4 kHz is two octaves above 1 kHz crossover -> LR4 attenuates by ~48 dB (< 0.005 linear).
        let mut frames: Vec<[f32; 2]> = (0..4096)
            .map(|i| {
                let s = (std::f32::consts::TAU * 4_000.0 * i as f32 / rate as f32).sin();
                [s, s]
            })
            .collect();
        history.process(
            FxId(43),
            1_000,
            0,
            &low_only_plan,
            &high_muted,
            &mut frames,
            rate,
            None,
            &delays,
            None,
            None,
        );
        let leaked = frames[2048..]
            .iter()
            .map(|f| f[0].abs())
            .fold(0.0_f32, f32::max);
        assert!(
            leaked < 0.008,
            "4 kHz leaked into 1 kHz low band: leaked={leaked}"
        );
    }
}
