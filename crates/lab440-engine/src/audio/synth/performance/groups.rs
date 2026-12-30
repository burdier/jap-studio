//! Voices can finish inside a block, but new notes always begin at a block
//! boundary. Walk active slots in their original order for stereo summation.
pub(in crate::audio::synth) mod overlap;
use super::super::{MAX_VOICES, lab440::QuadPlan};
use super::{COPIES, EnvStage, Expression, LabPatch, Member, Voice, position, stereo_position};

pub(super) struct Render<'a> {
    patch: &'a LabPatch,
    active: u32,
    plan: Option<QuadPlan>,
    manager: Member,
    bend: f32,
    wheel: f32,
    slew: f32,
    fade: f32,
    touch: f32,
}

impl<'a> Render<'a> {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn new(
        patch: &'a LabPatch,
        plan: Option<QuadPlan>,
        voices: &[Voice],
        manager: Member,
        bend: f32,
        wheel: f32,
        slew: f32,
        fade: f32,
        touch: f32,
    ) -> Self {
        const {
            assert!(MAX_VOICES <= 32);
        }
        let mut active = 0u32;
        for (i, v) in voices.iter().enumerate() {
            if v.active {
                active |= 1 << i;
            }
        }
        Self {
            patch,
            active,
            plan,
            manager,
            bend,
            wheel,
            slew,
            fade,
            touch,
        }
    }

    #[inline]
    fn begin(&self, v: &mut Voice) -> (Expression, f32, bool) {
        v.advance_mpe();
        if v.stage == EnvStage::StealFade {
            v.env = (v.env - self.fade).max(0.);
        }
        let mut pressure = v.mpe_pressure;
        let mut slide = v.mpe_slide;
        if v.channel != 0 || v.note_id.is_some() {
            pressure += self.manager.pressure;
            slide += self.manager.slide;
        }
        let expr = Expression {
            pressure: pressure.clamp(0., 1.),
            slide: slide.clamp(-1., 1.),
            velocity: v.velocity,
            wheel: self.wheel,
        };
        (
            expr,
            self.bend + v.mpe_cents * 0.01,
            v.stage == EnvStage::Release,
        )
    }

    #[inline]
    fn mix(&mut self, i: usize, v: &mut Voice, (x, y): (f32, f32), out: &mut (f32, f32)) {
        if v.circuit.units[0].finished() || v.env <= 0. {
            v.active = false;
            v.stage = EnvStage::Off;
            v.env = 0.;
            self.active &= !(1 << i);
            return;
        }
        // Give medium strikes more body without remapping the raw velocity
        // sent to the modulation matrix or changing either endpoint.
        let strike = v.velocity + 0.4 * v.velocity * (1. - v.velocity);
        let trim = v.env * (1. - self.touch * (1. - strike));
        out.0 += x * trim;
        out.1 += y * trim;
    }
    #[inline]
    fn one(&mut self, i: usize, v: &mut Voice, out: &mut (f32, f32)) {
        let controls = self.begin(v);
        if self.patch.unison == COPIES
            && ready(v, COPIES)
            && let Some(plan) = &self.plan
            && let Ok(units) = <&mut [_; COPIES]>::try_from(&mut *v.circuit.units)
        {
            let (expr, bend, release) = controls;
            let pitch =
                std::array::from_fn(|j| bend + position(j, COPIES) * self.patch.detune * 0.01);
            let y = plan.tick(
                units.each_mut(),
                self.patch,
                pitch,
                [release; COPIES],
                [expr; COPIES],
            );
            let mut xy = (0., 0.);
            for (j, sample) in y.into_iter().enumerate() {
                self.pan(v, j, stereo_position(j, COPIES), sample, &mut xy);
            }
            self.mix(i, v, (xy.0 * 0.25, xy.1 * 0.25), out);
            return;
        }
        if let Some(plan) = self
            .plan
            .as_ref()
            .filter(|_| self.patch.unison == 2 && ready(v, 2))
        {
            let (expr, bend, release) = controls;
            let p = self.patch;
            let detune = p.detune * 0.01;
            let (lo, hi) = v.circuit.units.split_at_mut(1);
            let pair = plan.tick_two(
                [&mut lo[0], &mut hi[0]],
                p,
                [bend - detune, bend + detune],
                [release; 2],
                [expr; 2],
            );
            let mut xy = (0., 0.);
            for (j, y) in pair.into_iter().enumerate() {
                self.pan(v, j, position(j, 2), y, &mut xy);
            }
            self.mix(i, v, (xy.0 * 0.5, xy.1 * 0.5), out);
            return;
        }
        let xy = v.circuit.tick(
            self.patch,
            controls,
            v.pan,
            self.slew,
            self.plan.as_ref().filter(|q| q.dual()),
        );
        self.mix(i, v, xy, out);
    }

    pub(super) fn sample(&mut self, voices: &mut [Voice]) -> (f32, f32) {
        self.accumulate(voices, (0., 0.))
    }
    fn accumulate(&mut self, voices: &mut [Voice], mut out: (f32, f32)) -> (f32, f32) {
        let mut mask = self.active;
        // Four copies fill a vector within a single note, including odd chords.
        // Keep this path independent of which other notes are on a worker.
        if self.patch.unison == COPIES {
            while mask != 0 {
                let i = pop(&mut mask);
                self.one(i, &mut voices[i], &mut out);
            }
            return out;
        }
        if mask.is_power_of_two() {
            let i = mask.trailing_zeros() as usize;
            self.one(i, &mut voices[i], &mut out);
            return out;
        }
        if let Some(plan) = self.plan {
            if self.patch.unison == 2 {
                while mask.count_ones() >= 2 {
                    let indices = [pop(&mut mask), pop(&mut mask)];
                    if let Ok([a, b]) = voices.get_disjoint_mut(indices) {
                        if !ready(a, 2) || !ready(b, 2) {
                            self.one(indices[0], a, &mut out);
                            self.one(indices[1], b, &mut out);
                            continue;
                        }
                        let xy = self.duo(&plan, a, b);
                        self.mix(indices[0], a, xy[0], &mut out);
                        self.mix(indices[1], b, xy[1], &mut out);
                    }
                }
            } else {
                while mask.count_ones() >= 4 {
                    let indices: [usize; 4] = std::array::from_fn(|_| pop(&mut mask));
                    if let Ok(group) = voices.get_disjoint_mut(indices) {
                        let xy = self.quad(&plan, group);
                        for i in 0..4 {
                            let index = indices[i];
                            self.mix(index, &mut voices[index], xy[i], &mut out);
                        }
                    }
                }
                if mask.count_ones() >= 2 {
                    let ids = [pop(&mut mask), pop(&mut mask)];
                    let Ok([a, b]) = voices.get_disjoint_mut(ids) else {
                        return out;
                    };
                    let n = self.patch.unison.clamp(1, COPIES);
                    if ready(a, n) && ready(b, n) {
                        let xy = self.pair(&plan, a, b);
                        self.mix(ids[0], a, xy[0], &mut out);
                        self.mix(ids[1], b, xy[1], &mut out);
                    } else {
                        self.one(ids[0], a, &mut out);
                        self.one(ids[1], b, &mut out);
                    }
                }
            }
        }
        while mask != 0 {
            let i = pop(&mut mask);
            self.one(i, &mut voices[i], &mut out);
        }
        out
    }

    // Two keys can run the same layer in parallel, even with three copies
    // per key. Mix the layers in their original order before summing notes.
    fn pair(&self, plan: &QuadPlan, a: &mut Voice, b: &mut Voice) -> [(f32, f32); 2] {
        let n = self.patch.unison.clamp(1, COPIES);
        let args = [self.begin(a), self.begin(b)];
        let mut xy = [(0., 0.); 2];
        for j in 0..n {
            let pos = position(j, n);
            let samples = plan.tick_two(
                [&mut a.circuit.units[j], &mut b.circuit.units[j]],
                self.patch,
                args.map(|v| v.1 + pos * self.patch.detune * 0.01),
                args.map(|v| v.2),
                args.map(|v| v.0),
            );
            self.pan(a, j, stereo_position(j, n), samples[0], &mut xy[0]);
            self.pan(b, j, stereo_position(j, n), samples[1], &mut xy[1]);
        }
        xy.map(|(l, r)| (l / n as f32, r / n as f32))
    }

    // Two detuned copies of two notes fill all four SIMD lanes. Keep
    // each note's own MIDI channel, age, pressure and pan smoothing.
    fn duo(&self, plan: &QuadPlan, a: &mut Voice, b: &mut Voice) -> [(f32, f32); 2] {
        let p = self.patch;
        let (e0, b0, r0) = self.begin(a);
        let (e1, b1, r1) = self.begin(b);
        let detune = p.detune * 0.01;
        let bend = [b0 - detune, b0 + detune, b1 - detune, b1 + detune];
        let (a0, a1) = a.circuit.units.split_at_mut(1);
        let (b_low, b_high) = b.circuit.units.split_at_mut(1);
        let y = plan.tick(
            [&mut a0[0], &mut a1[0], &mut b_low[0], &mut b_high[0]],
            p,
            bend,
            [r0, r0, r1, r1],
            [e0, e0, e1, e1],
        );
        let mut out = [(0., 0.); 2];
        for (i, v) in [a, b].into_iter().enumerate() {
            for j in 0..2 {
                self.pan(v, j, position(j, 2), y[2 * i + j], &mut out[i]);
            }
            out[i].0 *= 0.5;
            out[i].1 *= 0.5;
        }
        out
    }
    #[inline]
    fn pan(&self, v: &mut Voice, layer: usize, pos: f32, sample: f32, out: &mut (f32, f32)) {
        let pan = &mut v.circuit.pan[layer];
        *pan += (pos * self.patch.spread - *pan) * self.slew;
        let balance = v.pan + *pan * (1. - v.pan.abs());
        out.0 += sample * (1. - balance).max(0.).sqrt();
        out.1 += sample * (1. + balance).max(0.).sqrt();
    }

    fn quad(&self, plan: &QuadPlan, mut group: [&mut Voice; 4]) -> [(f32, f32); 4] {
        let p = self.patch;
        let n = p.unison.clamp(1, COPIES);
        let controls = group.each_mut().map(|v| self.begin(v));
        // A newly enabled unison copy clones the primary after its tick.
        // Preserve this order through layer fades and their individual tails.
        if group.iter().any(|v| !ready(v, n)) {
            return std::array::from_fn(|i| {
                let v = &mut group[i];
                v.circuit.tick(p, controls[i], v.pan, self.slew, None)
            });
        }
        let mut sums = [(0., 0.); 4];
        for layer in 0..n {
            let pos = position(layer, n);
            let bend = controls.map(|(_, b, _)| b + pos * p.detune * 0.01);
            let samples = plan.tick(
                group.each_mut().map(|v| &mut v.circuit.units[layer]),
                p,
                bend,
                controls.map(|c| c.2),
                controls.map(|c| c.0),
            );
            for i in 0..4 {
                self.pan(
                    group[i],
                    layer,
                    stereo_position(layer, n),
                    samples[i],
                    &mut sums[i],
                );
            }
        }
        sums.map(|(l, r)| (l / n as f32, r / n as f32))
    }
}
#[inline]
fn pop(mask: &mut u32) -> usize {
    let i = mask.trailing_zeros() as usize;
    *mask &= *mask - 1;
    i
}
fn ready(v: &Voice, n: usize) -> bool {
    let s = &v.circuit;
    s.levels[..n].iter().all(|&x| x == 1.)
        && s.levels[n..].iter().all(|&x| x == 0.)
        && s.units[..n].iter().all(|l| !l.finished())
}

#[cfg(test)]
mod tests;
