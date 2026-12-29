//! A section persists across connected notes. Singers keep independent
//! glottal phases, tract resonances, drift, vibrato and air noise.
mod gesture;
mod phrase;
mod source;
#[cfg(test)]
mod tests;
mod tract;
mod waveguide;

use super::{EnvStage, MipSelector, SynthParams, Voice};
use crate::devices::synth::choir::{CAST, MAX_SINGERS, first_voice, formants, singers};
use gesture::{Breaths, Gesture, Targets};
pub(super) use source::{Pulses, prepare};
use tract::Tract;

#[derive(Default)]
struct Singer {
    tract: Tract,
    gesture: Gesture,
    target: Targets,
    current: Targets,
    vowel: [f32; 5],
    response: f32,
    phase: f32,
    vib: f32,
    rate: f32,
    bias: f32,
    drift: f32,
    flutter: f32,
    identity: f32,
    air_lp: f32,
    source_lp: f32,
    wait: u32,
    level: f32,
    rng: u32,
}

fn random(state: &mut u32) -> f32 {
    *state ^= *state << 13;
    *state ^= *state >> 17;
    *state ^= *state << 5;
    *state as f32 / u32::MAX as f32
}

fn sine(t: f32) -> f32 {
    let x = t * 2. - 1.;
    let y = 4. * x * (1. - x.abs());
    y * (0.775 + 0.225 * y.abs())
}

struct Frame<'a> {
    pulses: &'a Pulses,
    mip: MipSelector,
    effort: f32,
    tilt: f32,
    pole: f32,
    step: f32,
    air: f32,
    propagation: f32,
    slew: f32,
    nasal: f32,
}

impl Singer {
    fn new(seed: u32, wait: u32, sr: f32) -> Self {
        let mut rng = seed | 1;
        let mut response_seed = seed ^ 0xad91_4645;
        Self {
            phase: random(&mut rng),
            identity: random(&mut rng) * 2. - 1.,
            wait,
            vib: random(&mut rng),
            rate: 0.90 + 0.20 * random(&mut rng),
            bias: 2. * random(&mut rng) - 1.,
            gesture: Gesture::new(seed, wait as f32 / sr),
            response: 0.11 + 0.33 * random(&mut response_seed),
            rng,
            ..Self::default()
        }
    }

    #[inline(never)]
    fn sample(&mut self, f: &Frame<'_>, on: bool, guide: Option<&mut waveguide::Guide>) -> f32 {
        if self.wait > 0 {
            self.wait -= 1;
            return 0.;
        }
        self.level += (f32::from(on) - self.level) * f.slew;
        if !on && self.level < 0.00001 {
            self.level = 0.;
            self.tract = Tract::default();
            if let Some(w) = guide {
                w.suspend();
            }
            return 0.;
        }
        let g = &mut self.current;
        g.air += (self.target.air - g.air) * f.slew;
        g.gain += (self.target.gain - g.gain) * f.slew;
        g.effort += (self.target.effort - g.effort) * f.slew;
        g.cents += (self.target.cents - g.cents) * f.slew;
        self.phase += f.step * (1. + g.cents * 0.00057762);
        if self.phase >= 1. {
            self.phase -= 1.;
        }
        let pulse = f
            .pulses
            .sample(f.mip.with_frame(f.effort + g.effort), self.phase);
        // Aspiration is strongly gated by the open glottis, preceding closure
        // at phase zero. Remove slow components before the oral/nasal paths.
        let noise = random(&mut self.rng) - 0.5;
        self.air_lp += (noise - self.air_lp) * (f.slew * 30.).min(1.);
        let air = (noise - self.air_lp) * f.air * g.air * (0.15 + 0.7 * (1. - pulse.abs()));
        self.source_lp += f.pole * (pulse - self.source_lp);
        let excitation = pulse + f.tilt * (pulse - self.source_lp) + air;
        let mut y = self.tract.process(excitation, f.nasal, f.slew);
        if let Some(w) = guide {
            let propagated = w.process(excitation, f.slew);
            y += f.propagation * (propagated - y);
        }
        y * self.level * g.gain
    }
}

#[derive(Default)]
pub(super) struct Section {
    people: [Singer; MAX_SINGERS],
    breaths: Breaths,
    guides: Vec<waveguide::Guide>,
    propagation: f32,
    interval_st: f32,
    release_seconds: f32,
    radii: [f32; 7],
    source_pole: f32,
    balance: f32,
    target_balance: f32,
    elapsed: u32,
    update_in: u32,
    link_left: u32,
    slide_from: f32,
    slide_time: f32,
    slide_pos: f32,
    velocity_target: f32,
    norm: f32,
    width: f32,
    breath: f32,
    effort: f32,
    nasal: f32,
}

impl Section {
    pub(super) fn prepare_guides(&mut self) {
        self.guides
            .resize_with(MAX_SINGERS, waveguide::Guide::default);
    }

    pub(super) fn start(&mut self, p: &SynthParams, sr: f32, seed: u32, velocity: f32) {
        let mut guides = std::mem::take(&mut self.guides);
        for w in &mut guides {
            w.suspend();
        }
        *self = Self {
            guides,
            propagation: p.voice.sub_level,
            ..Self::default()
        };
        let mut rng = seed | 1;
        let n = singers(p.voice.osc_a_level);
        self.breaths = Breaths::new(seed, n);
        for (i, s) in self.people.iter_mut().enumerate() {
            let delay = if i == 0 {
                0.
            } else {
                random(&mut rng) * p.time * 0.080
            };
            rng = rng.wrapping_mul(1664525).wrapping_add(1013904223);
            *s = Singer::new(rng, (delay * sr) as u32, sr);
            s.gesture.attack_touch(p.touch * (velocity - 0.65));
        }
        self.radii = tract::radii(sr);
        self.source_pole = 1. - (-std::f32::consts::TAU * 880. / sr).exp();
        self.velocity_target = velocity;
        self.effort = 0.30;
        self.norm = 1. / (n as f32).sqrt();
        self.width = if n == 1 { 0. } else { p.voice.osc_a_spread };
        self.breath = p.voice.noise_level;
        self.nasal = p.voice.osc_b_level;
    }

    fn update(&mut self, p: &SynthParams, sr: f32, slide: f32, pitch: f32, n: usize, wheel: f32) {
        // Independent bounded fluctuations on two time scales, updated at
        // 250 Hz. Pitch is integrated continuously in each glottal oscillator.
        let open = (p.tone + slide * 0.25).clamp(0., 1.);
        let freqs = formants(p.shape, open);
        let profile = (p.voice.sub_level > 0. || self.propagation > 0.)
            .then(|| waveguide::profile(p.shape, open));
        let scale = (0.90 + 0.22 * p.body) * (1.15 - 0.30 * p.voice.filter_res);
        let t = if self.slide_time > 0. {
            self.slide_pos / self.slide_time
        } else {
            1.
        };
        let period = (sr * 0.004).round().max(1.);
        let dt = period / sr;
        self.breaths.advance(
            dt,
            n,
            self.release_seconds == 0. && self.link_left == 0 && t >= 1.,
        );
        let rate = (3.5 + p.voice.lfo1_rate * 4.) * dt;
        let depth = p.motion * 40. + wheel * 32.;
        let spread = p.voice.osc_a_detune * 22.;
        let first = first_voice(p.voice.osc_b_pos);
        let amount = p.voice.osc_a_warp;
        for (i, s) in self.people.iter_mut().enumerate() {
            if i >= n && s.level == 0. {
                continue;
            }
            s.flutter = 0.78 * s.flutter + 0.62 * (random(&mut s.rng) * 2. - 1.);
            s.drift = (0.989 * s.drift + 0.145 * (random(&mut s.rng) * 2. - 1.)).clamp(-1.6, 1.6);
            let mut g = s.gesture.update(
                dt,
                t,
                self.interval_st,
                p.time,
                p.voice.osc_a_detune,
                self.release_seconds,
            );
            // Seats stay fixed across re-attacks. The note seed only supplies
            // performance variation when Character is fully engaged.
            let person = CAST[(first + i) % MAX_SINGERS];
            let blend = |old: f32, new: f32| old + amount * (new - old);
            let tract_scale = scale * blend(1., 17. / person.tract_cm);
            let ring = blend(s.identity, person.ring);
            let speed = blend(s.rate, 1. + 0.13 * person.speed);
            let extent = blend(s.identity, person.depth);
            g.open += amount * 0.063 * person.jaw;
            g.front += amount * 0.086 * person.tongue;
            g.effort += amount * 0.17 * person.closure;
            g.air *= 1. + amount * 0.62 * person.air;
            self.breaths.shape(i, n, self.breath, &mut g);
            // One continuous oscillator drives pitch and the smaller changes in
            // glottal effort and level. Smooth the combined targets at audio rate.
            s.vib += rate * speed * (1. + 0.09 * s.drift);
            s.vib -= s.vib.floor();
            let vibrato = depth * g.vibrato * (1. + 0.26 * extent) * sine(s.vib);
            g.cents += spread * (s.bias + 0.8 * s.drift + 0.47 * s.flutter) + vibrato;
            g.effort += 0.0012 * vibrato;
            g.gain *= 1. + 0.06 * s.drift + 0.0015 * vibrato;
            s.target = g;
            // Stop the pitch slew before it reaches subnormal values on long notes.
            if g.cents == 0. && s.current.cents.abs() < 1e-6 {
                s.current.cents = 0.;
            }
            if !s.tract.ready() {
                s.current = g;
                s.vowel = freqs;
            }
            // A performed vowel remains the destination. The jaw and tongue
            // approach it at individual rates, even during XY automation.
            for (hz, goal) in s.vowel.iter_mut().zip(freqs) {
                *hz += (goal - *hz) * s.response;
            }
            let mut vowel = s.vowel;
            vowel[0] *= 1. + 0.85 * g.open;
            vowel[1] *= 1. + 0.48 * g.front;
            s.tract
                .tune(vowel, tract_scale, ring, pitch, sr, &self.radii);
            if let Some(a) = profile
                && let Some(w) = self.guides.get_mut(i)
            {
                let tube_scale = tract_scale * (1. + 0.035 * (1. - amount) * s.identity);
                w.tune(a, self.nasal, sr, tube_scale, s);
            }
        }
        // Calibrated feed-forward compensation for the LF source slope.
        // Open vowels otherwise lose level when their F1 is well above F0.
        // This does not track the audio envelope or compress dynamics.
        let front = ((freqs[1] - 1350.) / 650.).clamp(0., 1.);
        self.target_balance = 1.20
            * ((freqs[0] * (1. + 0.14 * front) / 510.).powf(1.06) * (190. / pitch).powf(0.51))
                .clamp(0.32, 2.35);
        if self.elapsed == 0 {
            self.balance = self.target_balance;
        }
        self.update_in = period as u32;
    }
}

impl Voice {
    #[inline]
    pub(super) fn choir_frame(
        &mut self,
        p: &SynthParams,
        sr: f32,
        bend: f32,
        wheel: f32,
        pulses: &Pulses,
    ) -> [f32; 2] {
        self.advance_mpe();
        let section = &mut self.choir;
        let v = &p.voice;
        let slew = (180. / sr).min(1.);
        if section.slide_pos < section.slide_time {
            section.slide_pos += 1.;
            let t = (section.slide_pos / section.slide_time).min(1.);
            self.freq = section.slide_from
                + (self.target_freq - section.slide_from) * t * t * (3. - 2. * t);
        } else {
            self.freq = self.target_freq;
        }
        if section.slide_time > 0. && self.stage == EnvStage::Sustain {
            self.env += (1. - self.env) * slew * 0.55;
        }
        self.velocity += (section.velocity_target - self.velocity) * slew * 0.4;
        let mpe = if self.mpe_cents.abs() > 0.001 {
            (self.mpe_cents / 1200.).exp2()
        } else {
            1.
        };
        let step = (self.freq * bend * mpe / sr).clamp(0.00001, 0.40);
        let n = singers(v.osc_a_level);
        let mix = v.sub_level;
        // Wait for the scheduled gesture tick before fading in. An extra
        // tick would change the dry singers' random streams mid-phrase.
        let tick = section.update_in == 0;
        if tick {
            section.update(p, sr, self.mpe_slide, step * sr, n, wheel);
        }
        section.update_in -= 1;
        section.elapsed = section.elapsed.saturating_add(1);
        section.norm += slew * (1. / (n as f32).sqrt() - section.norm);
        section.width += slew * (if n == 1 { 0. } else { v.osc_a_spread } - section.width);
        section.breath += slew * (v.noise_level - section.breath);
        section.nasal += slew * (v.osc_b_level - section.nasal);
        if tick || section.propagation > 0. {
            section.propagation += slew * (mix - section.propagation);
        }
        if mix == 0. && section.propagation > 0. && section.propagation < 0.00001 {
            section.propagation = 0.;
            for w in &mut section.guides {
                w.suspend();
            }
        }
        let velocity = 1. - p.touch + p.touch * self.velocity;
        let effort = (0.29 + 0.60 * velocity + 0.14 * self.mpe_pressure
            - 0.22 * section.breath
            - 0.16 * (1. - self.env))
            .clamp(0., 1.);
        section.effort += (effort - section.effort) * slew * 0.24;
        section.balance += (section.target_balance - section.balance) * slew * 0.36;
        let frame = Frame {
            pole: section.source_pole,
            tilt: (1.65 - 0.002 * step * sr).clamp(0.25, 1.5),
            pulses,
            mip: MipSelector::new(0., step * 48000.),
            effort: section.effort,
            step,
            air: section.breath,
            nasal: section.nasal,
            propagation: section.propagation,
            slew,
        };
        let (mut l, mut r) = (0., 0.);
        for (i, s) in section.people.iter_mut().enumerate() {
            if i >= n && s.level == 0. {
                continue;
            }
            let guide = if frame.propagation > 0. {
                section.guides.get_mut(i)
            } else {
                None
            };
            let y = s.sample(&frame, i < n, guide);
            let pan = section.width
                * [
                    -0.66, 0.66, -0.29, 0.29, 0.49, -0.49, 0.12, -0.12, -0.8, 0.8, 0.37, -0.37,
                    0.57, -0.57,
                ][i];
            l += y * (1. - pan);
            r += y * (1. + pan);
        }
        let gain = section.balance
            * section.norm
            * (0.90 + 0.60 * section.effort)
            * (1. + 0.25 * self.mpe_pressure);
        [l * gain, r * gain]
    }
}
