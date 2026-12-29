//! Hay Comp V4 program-dependent detectors and recovery. The transfer
//! curve, signal routing, lookahead and sidechain filters remain shared.
#[derive(Clone, Copy, Default, PartialEq)]
pub(super) struct Styles {
    mode: u8,
    peak: [f32; 2],
    peak_decay: f32,
    fast: f32,
    body: f32,
    attack: f32,
    release: f32,
    store: f32,
    drain: f32,
    fast_sq: [f32; 2],
    body_sq: [f32; 2],
    trapped: [f32; 3],
}

fn follow(state: &mut f32, target: f32, step: f32) -> f32 {
    let next = *state + step * (target - *state);
    *state = if next < 1e-20 { 0. } else { next };
    *state
}

impl Styles {
    pub(super) fn prepare(&mut self, mode: u8, sr: f32, attack: f32, release: f32, window: f32) {
        // Use expm1 for small increments at high sample rates. All the time
        // constants are in ms and coefficients are calculated once per block.
        let step = |ms: f32| -(-1000. / (sr * ms)).exp_m1();
        let (fast, body) = match mode {
            2 => (9., 0.),
            3 => (1.5, 18.),
            _ => (10., 55.),
        };
        self.mode = mode;
        self.peak_decay = 1. - step(9.00);
        self.fast = step(if window > 0. { window } else { fast });
        self.body = if body > 0. { step(body) } else { 0. };
        self.attack = step(attack);
        self.release = step(if mode == 2 { release * 0.55 } else { release });
        self.store = step(150.);
        self.drain = step((release * 6.).clamp(180., 2000.));
    }

    pub(super) fn detect(&mut self, key: [f32; 2]) -> [f32; 3] {
        for (ch, x) in key.into_iter().enumerate() {
            let power = x * x;
            if self.mode == 3 {
                let pk = x.abs().max(self.peak[ch] * self.peak_decay);
                self.peak[ch] = if pk < 1e-10 { 0. } else { pk };
            }
            follow(&mut self.fast_sq[ch], power, self.fast);
            if self.mode != 2 {
                follow(&mut self.body_sq[ch], power, self.body);
            }
        }
        let [l, r] = self.fast_sq;
        if self.mode == 2 {
            return [l.sqrt(), r.sqrt(), (0.5 * (l + r)).sqrt()];
        }
        let [bl, br] = self.body_sq;
        if self.mode == 3 {
            // A sudden increase in energy buys the attack some headroom.
            // As the body catches up the detector returns to its full level.
            // Use the louder channel for linked hits, even in hard pan.
            let punch = |short: f32, body: f32, peak: f32| {
                let onset = ((short / (body + 1e-18) - 1.5) / 4.5).clamp(0., 1.);
                (short.sqrt() * 0.300 + peak * 0.700)
                    * (1. - 0.80 * onset * onset * (3. - 2. * onset))
            };
            let left = punch(l, bl, self.peak[0]);
            let right = punch(r, br, self.peak[1]);
            return [left, right, left.max(right)];
        }
        // Glue averages *power* over the beat and its attacks. The stereo
        // detector includes the stronger side without cancelling opposite phase.
        let left = 0.60 * l + 0.40 * bl;
        let right = 0.60 * r + 0.40 * br;
        let linked = 0.4 * (left + right) + 0.2 * left.max(right);
        [left.sqrt(), right.sqrt(), linked.sqrt()]
    }

    pub(super) fn envelope(
        &mut self,
        ch: usize,
        target: f32,
        fast: &mut f32,
        hold: &mut usize,
        hold_limit: usize,
        auto_gr: Option<f32>,
    ) -> f32 {
        if target > *fast {
            *hold = hold_limit;
            follow(fast, target, self.attack);
        } else if *hold > 0 {
            *hold -= 1;
        } else {
            let scale = auto_gr.map_or(1., |gr| 0.45 + 1.15 * (gr / 12.).min(1.5));
            follow(fast, target, self.release / scale);
            if *fast < 1e-8 {
                *fast = 0.;
            }
        }
        if self.mode != 2 {
            return *fast;
        }
        // Opto has a slow charge reservoir in each detector. Sustained
        // exposure leaves a longer recovery than a brief hit at the same peak.
        let memory = &mut self.trapped[ch];
        let step = if *memory < *fast {
            self.store
        } else {
            self.drain
        };
        follow(memory, *fast, step);
        if *memory < 1e-8 {
            *memory = 0.;
        }
        *fast + 0.42 * (*memory - *fast).max(0.)
    }

    pub(super) fn idle(&self, linked: bool) -> bool {
        self.peak == [0.; 2]
            && self.fast_sq == [0.; 2]
            && self.body_sq == [0.; 2]
            && self.trapped[2] == 0.
            && (linked || self.trapped[..2] == [0.; 2])
    }
}

#[cfg(test)]
mod tests {
    use super::super::*;

    fn comp(mode: f32, sr: f64) -> Compressor {
        let mut c = Compressor::new(ProcessSpec::new(sr).unwrap());
        c.set_v2(true);
        c.set_v3(true);
        c.set_v4(true);
        for (id, value) in [(MODE, mode), (THRESHOLD, -24.), (RATIO, 4.), (KNEE, 0.)] {
            c.set_parameter(id, value).unwrap();
        }
        c.reset();
        c
    }

    #[test]
    fn opto_remembers_a_sustained_note_longer_than_a_short_one() {
        let recover = |duration_ms: usize| {
            let mut c = comp(2., 48_000.);
            let active = duration_ms * 48;
            let mut key = vec![[0.; 2]; active + 4800];
            key[..active].fill([0.8; 2]);
            let mut audio = vec![[0.25; 2]; key.len()];
            c.process_sidechain(&mut audio, Some(&key));
            (audio[active - 1][0], audio[active + 3840][0])
        };
        let (short, after_short) = recover(60);
        let (long, after_long) = recover(600);
        assert!((short - long).abs() < 0.001);
        assert!(after_short > 1.5 * after_long && after_long > long);
    }

    #[test]
    fn punch_lets_the_front_through_and_controls_the_body() {
        let hit = |v4| {
            let mut c = comp(3., 48_000.);
            c.set_v4(v4);
            let mut audio = vec![[0.9; 2]; 4800];
            c.process(&mut audio);
            audio
        };
        let old = hit(false);
        let new = hit(true);
        assert!(new[95][0] > 2. * old[95][0]);
        assert!(new[4799][0] < 0.2);
        assert!((old[4799][0] - new[4799][0]).abs() < 0.001);
    }

    #[test]
    fn glue_keeps_the_image_stable_and_smooths_bass_cycles() {
        let ripple = |style| {
            let mut c = comp(style, 48_000.);
            c.set_parameter(RELEASE, 3.).unwrap();
            let key: Vec<_> = (0..24_000)
                .map(|n| {
                    let x = 0.8 * (n as f32 * std::f32::consts::TAU * 50. / 48_000.).sin();
                    [x, -x]
                })
                .collect();
            let mut audio = vec![[0.2, -0.1]; key.len()];
            c.process_sidechain(&mut audio, Some(&key));
            let (mut min, mut max) = (1_f32, 0_f32);
            for [l, r] in &audio[12_000..] {
                assert_eq!(*l, -2. * *r);
                min = min.min(*l);
                max = max.max(*l);
            }
            assert!(max < 0.1);
            max / min
        };
        assert!(ripple(4.) < 1.05 && ripple(0.) > 1.25);
    }

    #[test]
    fn colored_modes_are_bounded_and_partition_invariant() {
        for sr in [8_000., 44_100., 192_000.] {
            for mode in [2., 3., 4.] {
                let mut c = comp(mode, sr);
                for (id, x) in [
                    (ATTACK, 0.01),
                    (RELEASE, 1.),
                    (THRESHOLD, -60.),
                    (RANGE, 12.),
                    (HOLD, 2.),
                    (AUTO_RELEASE, 1.),
                    (LINK, 37.),
                ] {
                    c.set_parameter(id, x).unwrap();
                }
                let dry: Vec<_> = (0..8000)
                    .map(|i| [(i as f32 * 0.11).sin(), if i % 370 < 32 { 0.8 } else { 0. }])
                    .collect();
                let mut full = dry.clone();
                c.process(&mut full);
                c.reset();
                let mut chunks = dry.clone();
                for block in chunks.chunks_mut(131) {
                    c.process(block);
                }
                assert!(full == chunks);
                for (&x, &y) in dry.iter().flatten().zip(full.iter().flatten()) {
                    assert!(y.abs() <= x.abs() && y.abs() >= 0.25 * x.abs());
                }
            }
        }
    }
}
