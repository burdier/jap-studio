//! One Lab 440 voice. The RC state advances in volts and seconds. The monitor
//! blends both probes, removes DC, then feeds the patch's VCF, drive and VCA.
mod character;
pub(crate) mod halfband;
use crate::primitives::lab440::{ladder, oscillator};
pub(super) use ladder::prepare_ladder;
mod ota;
use crate::devices::lab440::LabPatch;
mod filter;
mod lfo;
mod modules;

mod poly;
mod routing;
mod sends;
use modules::Modules;
use oscillator::Oscillator;
pub(super) use poly::QuadPlan;
use std::f64::consts::PI;

#[derive(Clone, Copy, Default)]
pub(super) struct Expression {
    pub(super) pressure: f32,
    pub(super) slide: f32,
    pub(super) velocity: f32,
    pub(super) wheel: f32,
}

#[derive(Clone, Copy, Default)]
struct Filter {
    u: f64,
    v: f64,
}
impl Filter {
    fn step(&mut self, x: f64, g: f64, denominator: f64) -> (f64, f64) {
        let band = (self.u + g * (x - self.v)) / denominator;
        let low = self.v + g * band;
        self.u = 2. * band - self.u;
        self.v = 2. * low - self.v;
        (low, band)
    }
}

#[derive(Default, Clone, Copy)]
struct ClassicCoefficients {
    phase: f64,
    g: f64,
    drive: f32,
    drive_scale: f64,
    drive_norm: f64,
}

impl ClassicCoefficients {
    // The two 2× filter steps use one CV and one drive setting.
    #[inline]
    fn saturate(&self, x: f64) -> f64 {
        if self.drive > 0. {
            0.35 * (self.drive_scale * x).tanh() / self.drive_norm
        } else {
            x
        }
    }
    fn update(&mut self, cutoff: f64, rate: f64, drive: f32) {
        let phase = PI * cutoff.clamp(18., rate * 0.45) / rate;
        if self.phase != phase {
            self.phase = phase;
            self.g = phase.tan();
        }
        if self.drive != drive {
            self.drive = drive;
            self.drive_scale = 1. + 10. * drive as f64;
            self.drive_norm = (0.35 * self.drive_scale).tanh();
        }
    }
}

#[derive(Clone, Copy, Default)]
pub(super) struct LabVoice {
    rate: f64,
    note: f64,
    glide_offset: f32,
    glide_decay: f32,
    time: f64,
    env_time: f64,
    env: f64,
    level: f64,
    pulse_duration: f32,
    released: bool,
    done: bool,
    primary: Oscillator,
    color: character::Character,
    first_level: f64,
    modules: Modules,
    routing: routing::Plan,
    last_sample: f64,
    cable_step: f64,
    cable_tail: f64,
    layers: [Oscillator; 3],
    levels: [f64; 3],
    ladder_vca_rate: f64,
    vcf_a: filter::Vcf,
    vcf_b: filter::Vcf,
    align: routing::Alignment,
    sends: sends::Sends,
}

impl LabVoice {
    #[cfg(test)]
    pub(super) fn start(&mut self, note: u8, sample_rate: f32, patch: &LabPatch) {
        self.strike(note, sample_rate, patch, 0)
    }
    pub(super) fn probe_lfo(&self) -> Option<[f32; 2]> {
        self.routing.uses_lfo().then_some(self.modules.osc.sample)
    }
    pub(super) fn strike(&mut self, note: u8, sample_rate: f32, patch: &LabPatch, id: u32) {
        let rate = sample_rate.clamp(8000., 768000.) as f64;
        *self = Self {
            rate,
            note: note as f64,
            // Changing Mod ENV attack cannot retrigger a held one-shot.
            pulse_duration: patch.mod_attack,
            color: character::Character::new(rate, id, patch),
            vcf_a: filter::Vcf::new(note as f64, rate, patch, false),
            vcf_b: filter::Vcf::new(note as f64, rate, patch, true),
            ladder_vca_rate: 1. - 0.9_f64.powf(44100. / rate),
            first_level: patch.first_level as f64,
            modules: Modules::with_card(note, rate, id),
            routing: routing::Plan::new(&patch.graph),
            sends: sends::Sends::new(rate, &patch.graph, note as f64),
            levels: patch.layers().map(|v| f64::from(v.level)),
            ..Self::default()
        };
        // Charge the pitch envelope before the first sample, including stacked VCOs.
        self.prime_pitch(patch, patch.pitch_drop);
    }

    pub(super) fn fresh(&self) -> bool {
        self.time == 0.
    }

    pub(super) fn glide_pitch(&self) -> f32 {
        self.note as f32 + self.glide_offset
    }

    pub(super) fn glide_from(&mut self, patch: &LabPatch, offset: f32, decay: f32) {
        self.glide_offset = offset;
        self.glide_decay = decay;
        // Charge at the source pitch before oscillator smoothing starts.
        self.prime_pitch(patch, patch.pitch_drop + offset);
    }

    fn prime_pitch(&mut self, patch: &LabPatch, bend: f32) {
        self.primary.start(
            self.note,
            self.rate,
            patch,
            bend,
            [patch.shape, patch.mix],
            self.color.phase[0],
        );
    }

    fn vco(&mut self, index: usize, patch: &LabPatch, bend: f32, fm: f32) -> f64 {
        let level = self.prepare_vco(index, patch, bend);
        if index == 0 {
            return self.primary.oscillator(fm, patch.saw, self.color.pitch[0]) * level;
        }
        if self.layers[index - 1].rate == 0. {
            return 0.;
        }
        level * self.layers[index - 1].oscillator(fm, patch.saw, self.color.pitch[index])
    }
    fn vco_pair(&mut self, patch: &LabPatch, bend: f32, fm: [f32; 2]) -> [f64; 2] {
        let a = self.prepare_vco(0, patch, bend);
        let b = self.prepare_vco(1, patch, bend);
        if self.layers[0].rate == 0. {
            return [
                self.primary
                    .oscillator(fm[0], patch.saw, self.color.pitch[0])
                    * a,
                0.,
            ];
        }
        let [x, y] = Oscillator::pair(
            &mut self.primary,
            &mut self.layers[0],
            fm,
            patch.saw,
            self.color.pitch,
        );
        [x * a, b * y]
    }
    #[inline(always)]
    fn prepare_vco(&mut self, index: usize, patch: &LabPatch, bend: f32) -> f64 {
        if index == 0 {
            self.first_level +=
                (patch.first_level as f64 - self.first_level) * self.primary.blend_rate;
            self.primary.set_goal(patch, bend, [patch.shape, patch.mix]);
            return self.first_level;
        }
        let i = index - 1;
        let layer = patch.layers()[i];
        let osc = &mut self.layers[i];
        let level = &mut self.levels[i];
        if layer.level == 0. && level.abs() < 1e-7 {
            *level = 0.;
            osc.rate = 0.;
            return 0.;
        }
        let note = self.note + f64::from(layer.interval);
        let probes = [layer.shape, layer.mix];
        if osc.rate == 0. {
            osc.start(
                note,
                self.rate,
                patch,
                bend,
                probes,
                self.color.phase[index],
            );
        }
        *level += (f64::from(layer.level) - *level) * self.primary.blend_rate;
        osc.set_goal(patch, bend + (note - osc.note) as f32, probes);
        *level
    }
}

impl LabVoice {
    #[cfg(test)]
    pub(super) fn tick(&mut self, patch: &LabPatch, bend_semitones: f32, released: bool) -> f32 {
        self.tick_mod(patch, bend_semitones, released, Expression::default())
    }

    pub(super) fn tick_mod(
        &mut self,
        patch: &LabPatch,
        bend: f32,
        released: bool,
        expr: Expression,
    ) -> f32 {
        if self.finished() {
            return 0.;
        }
        let (bend, t, cv, e, changed) = self.begin(patch, bend, released, expr);
        let sample = if patch.graph.is_legacy() {
            if self.released && self.env < 1e-5 && self.level < 1e-5 {
                self.done = true;
                return 0.;
            }
            let mut input = 0.;
            for i in 0..4 {
                input += self.vco(i, patch, bend, 0.);
            }
            let input = self.color.mix(input, patch);
            let x = self
                .vcf_a
                .vcf(patch, input, t, cv, f64::from(patch.envelope_connected), 0.);
            if !patch.output_connected {
                self.last_sample = 0.;
                return 0.;
            }
            x * self.env
        } else {
            let x = self.route(patch, bend, e, cv, t);
            if !self.routing.audible || self.done {
                self.last_sample = 0.;
                self.cable_tail = 0.;
                return 0.;
            }
            x
        };
        self.finish(patch, sample, e, changed, t)
    }

    #[inline]
    fn begin(
        &mut self,
        patch: &LabPatch,
        mut bend: f32,
        released: bool,
        expr: Expression,
    ) -> (f32, f64, f32, Expression, bool) {
        let graph = &patch.graph;
        let changed =
            self.routing.signature != graph.signature() || self.routing.legacy != graph.is_legacy();
        if changed {
            let next = routing::Plan::new(graph);
            // Do not revive a disconnected circuit's frozen capacitor charge.
            if self.routing.uses_b() && !next.uses_b() {
                self.vcf_b = filter::Vcf::new(self.note, self.rate, patch, true);
            }
            if self.routing.parallel != next.parallel {
                self.align = routing::Alignment::default();
            }
            self.sends.configure(self.rate, graph, self.note);
            self.routing = next;
        }
        let t = self.time;
        self.time += 1. / self.rate;
        if self.glide_offset != 0. {
            bend += self.glide_offset;
            self.glide_offset *= self.glide_decay;
            if self.glide_offset.abs() < 0.0001 {
                self.glide_offset = 0.;
            }
        }
        if patch.pitch_drop > 0. && t < 16. * patch.drop_time as f64 {
            bend += patch.pitch_drop * (-t / patch.drop_time as f64).exp() as f32;
        }
        self.color.update(patch);
        let t = self.env_time;
        self.env_time += self.color.time_scale / self.rate;
        self.advance_amp(patch, t, released);
        let e = self
            .modules
            .expression(expr, self.primary.blend_rate as f32);
        // Velocity affects the filter at the moment of the strike, independent
        // of the amplifier's touch sensitivity. 96/127 is approximately neutral.
        let touch = 3.75 * patch.strike * (expr.velocity - 0.75);
        let depth = 2. * (e.wheel + e.slide * patch.slide_depth) + touch;
        let cv = if depth == 0. {
            self.color.filter
        } else {
            self.color.filter * depth.exp2()
        };
        (bend, t, cv, e, changed)
    }

    #[inline]
    fn finish(
        &mut self,
        patch: &LabPatch,
        mut sample: f64,
        e: Expression,
        changed: bool,
        t: f64,
    ) -> f32 {
        // Pressure is a per-key gain control. It never opens a disconnected path.
        sample *= self.color.gain * (1. + f64::from(e.pressure * patch.pressure_depth));
        // Cancel the step from a repatch, then let the destination take over.
        // An unplugged OUT or broken signal path has already returned silence.
        if changed && t > 0. {
            self.cable_step = self.last_sample - sample;
            self.cable_tail = 1.;
        }
        if self.cable_tail > 0. {
            sample += self.cable_step * self.cable_tail;
            self.cable_tail = (self.cable_tail - 1. / (0.003 * self.rate)).max(0.);
        }
        self.last_sample = if sample.is_finite() {
            sample.clamp(-0.95, 0.95)
        } else {
            0.
        };
        self.last_sample as f32
    }

    fn held_level(&self, patch: &LabPatch, t: f64) -> f64 {
        let attack = patch.attack.max(0.001) as f64;
        if t < attack {
            return t / attack;
        }
        let sustain = patch.sustain.clamp(0., 1.) as f64;
        sustain + (1. - sustain) * ((attack - t) / patch.decay.max(0.01) as f64).exp()
    }

    fn release_factor(&self, patch: &LabPatch) -> f64 {
        (-1. / (self.rate * patch.release.max(0.01) as f64)).exp()
    }

    fn vca_rate(&self, patch: &LabPatch) -> f64 {
        if patch.ladder || patch.bandpass {
            self.ladder_vca_rate
        } else {
            0.1
        }
    }

    fn advance_amp(&mut self, patch: &LabPatch, t: f64, released: bool) {
        if self.released {
            self.level *= self.release_factor(patch);
        } else {
            self.level = self.held_level(patch, t);
        }
        self.released |= released;
        // Preserve the original Classic response and match the time constants
        // from the 44.1 kHz reference on other hosts for the new circuit.
        self.env += self.vca_rate(patch) * (self.level - self.env);
    }

    pub(super) fn stable_block(&self, release: bool, patch: &LabPatch, frames: usize) -> bool {
        if !self.released && !release {
            return true;
        }
        // A fresh key-up computes its held level before the exponential starts.
        let mut level = if self.released {
            self.level
        } else {
            self.held_level(patch, self.env_time)
        };
        // At >= 44.1 kHz even the shortest 10 ms release retains over half
        // its level in 256 frames. Resolve only near-silence cases exactly.
        if self.rate >= 44100. && frames <= 256 && level > 2e-5 {
            return true;
        }
        let factor = self.release_factor(patch);
        let vca = self.vca_rate(patch);
        let mut env = self.env;
        for frame in 0..frames {
            if frame > 0 || self.released {
                level *= factor;
            }
            env += vca * (level - env);
            if env < 1e-5 && level < 1e-5 {
                return false;
            }
        }
        true
    }
    pub(super) fn finished(&self) -> bool {
        self.done || self.rate == 0.
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod bank_tests;
