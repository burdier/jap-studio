//! Lab 440 circuit kernels shared by the synth and native rack effects.
//! The follower and control processors pass stereo audio unchanged. Their
//! unipolar signal has a separate mono socket and never replaces the audio.
use super::*;
use crate::devices::lab440::LabPatch;
pub use lab440_engine::primitives::lab440::{character, ensemble, ladder, oscillator};
mod metadata;
pub use metadata::Module;

struct Circuit {
    ladder: [ladder::Ladder; 2],
    osc: oscillator::Oscillator,
    ensemble: ensemble::Ensemble,
    drive: [character::Character; 2],
    env: f64,
    cutoff_hz: f32,
    patch: LabPatch,
}
impl Circuit {
    fn new(rate: f64) -> Self {
        let patch = LabPatch::default();
        Self {
            ladder: Default::default(),
            osc: Default::default(),
            ensemble: ensemble::Ensemble::new(rate as u32),
            drive: std::array::from_fn(|i| character::Character::new(rate, i as u32, &patch)),
            env: 0.,
            cutoff_hz: 0.,
            patch,
        }
    }
    #[inline]
    fn follow(&mut self, target: f64, rise: f64, fall: f64) -> f32 {
        let coeff = if target > self.env { rise } else { fall };
        self.env += coeff * (target - self.env);
        if self.env < 1e-15 {
            self.env = 0.;
        }
        self.env.min(1.) as f32
    }
}

pub struct RackModule {
    kind: Module,
    rate: f64,
    params: [f32; 8],
    smooth: [f64; 8],
    circuit: Circuit,
    cv: [f32; 512],
    bypassed: bool,
    started: bool,
}
impl RackModule {
    pub fn new(kind: Module, spec: ProcessSpec) -> Self {
        if matches!(kind, Module::Auto | Module::Ladder) {
            ladder::prepare_ladder();
        }
        let rate = spec.sample_rate().max(8000.);
        let mut params = [0.; 8];
        for p in kind.info().parameters {
            params[p.id.0 as usize] = p.default;
        }
        Self {
            kind,
            rate,
            params,
            smooth: params.map(f64::from),
            circuit: Circuit::new(rate),
            cv: [0.; 512],
            bypassed: false,
            started: false,
        }
    }

    fn render(&mut self, frames: &mut [StereoFrame], key: Option<&[StereoFrame]>) {
        use Module::*;
        let rate = self.rate;
        let coeff = |ms: f32| -(-1000. / (ms as f64 * rate)).exp_m1();
        let glide = coeff(4.);
        let target = self.params.map(f64::from);
        if !self.started {
            self.smooth = target;
        }
        let c = &mut self.circuit;
        match self.kind {
            Auto | Ladder => {
                let (rise, fall, sense) = if self.kind == Auto {
                    (
                        coeff(self.params[5]),
                        coeff(self.params[6]),
                        10f64.powf(target[7] / 20.),
                    )
                } else {
                    (0., 0., 0.)
                };
                let p = &mut self.smooth;
                for (i, f) in frames.iter_mut().enumerate() {
                    for j in 0..5 {
                        p[j] += glide * (target[j] - p[j]);
                    }
                    let env = if self.kind == Auto {
                        let detector = key.map_or(*f, |s| s.get(i).copied().unwrap_or_default());
                        c.follow(peak(detector) * sense, rise, fall)
                    } else {
                        control(key, i)
                    };
                    let cutoff = (p[0] * (p[2] * env as f64).exp2()).clamp(18., rate * 0.45);
                    c.cutoff_hz = cutoff as f32;
                    let bias = ladder::Bias::new(cutoff, p[1] * 0.01, rate, p[3] * 0.01, 10., 25.);
                    let mut x = [f.map(f64::from), [0.; 2]];
                    ladder::quad::run_two(c.ladder.each_mut(), &mut x, [bias; 2], false);
                    for (sample, y) in f.iter_mut().zip(x[0]) {
                        *sample =
                            (f64::from(*sample) * (1. - p[4] * 0.01) + y * p[4] * 0.01) as f32;
                    }
                }
            }
            Follower | Envelope | Slew => {
                let (rise, fall) = (coeff(self.params[0]), coeff(self.params[1]));
                let level = 10f64.powf(target[2] / 20.);
                for (i, f) in frames.iter().enumerate() {
                    let aim = match self.kind {
                        Envelope => {
                            if peak(*f) >= level {
                                1.
                            } else {
                                0.
                            }
                        }
                        Slew if key.is_some() => control(key, i) as f64,
                        _ => peak(*f) * level,
                    };
                    self.cv[i] = c.follow(aim, rise, fall);
                }
            }
            Drive => {
                c.patch.push = self.params[0] * 0.01;
                for f in frames {
                    self.smooth[1] += glide * (target[1] - self.smooth[1]);
                    let trim = 10f32.powf(self.smooth[1] as f32 / 20.);
                    *f = character::Character::mix_group(c.drive.each_mut(), *f, &c.patch)
                        .map(|x| x * trim);
                }
            }
            Ensemble => {
                let speed = ((self.params[1] - 0.12) / 1.88).max(0.).sqrt();
                for f in frames {
                    let (l, r) = c.ensemble.process(f[0], f[1], self.params[0] * 0.01, speed);
                    *f = [l, r];
                }
            }
            Osc => {
                let patch = &mut c.patch;
                patch.tune = 12. * (self.params[0] / 440.).log2();
                patch.shape = self.params[1] * 0.01;
                patch.saw = self.params[2] * 0.01;
                let probes = [patch.shape, patch.mix];
                if !self.started {
                    c.osc.start(69., rate, patch, 0., probes, 0.);
                } else {
                    c.osc.set_goal(patch, 0., probes);
                }
                let (rise, fall) = (coeff(2.), coeff(80.));
                for (i, f) in frames.iter_mut().enumerate() {
                    let gate = if key.is_some() {
                        control(key, i)
                    } else {
                        c.follow(peak(*f) * 3., rise, fall)
                    };
                    let y = c.osc.oscillator(0., c.patch.saw, 1.) as f32 * gate;
                    self.smooth[3] += glide * (target[3] - self.smooth[3]);
                    *f = f.map(|x| x + (y - x) * self.smooth[3] as f32 * 0.01);
                }
            }
        }
        self.started = true;
    }
}
fn peak([l, r]: StereoFrame) -> f64 {
    f64::from(l.abs().max(r.abs()).min(32.))
}
fn control(key: Option<&[StereoFrame]>, i: usize) -> f32 {
    key.and_then(|s| s.get(i))
        .map_or(0., |f| f[0].clamp(0., 1.))
}
impl Primitive for RackModule {
    fn info(&self) -> &'static PrimitiveInfo {
        self.kind.info()
    }
    fn parameter(&self, id: ParameterId) -> Result<f32, PrimitiveError> {
        self.info()
            .parameters
            .get(id.0 as usize)
            .map(|_| self.params[id.0 as usize])
            .ok_or(PrimitiveError::UnknownParameter(id))
    }
    fn set_parameter(&mut self, id: ParameterId, v: f32) -> Result<(), PrimitiveError> {
        self.info()
            .parameters
            .get(id.0 as usize)
            .ok_or(PrimitiveError::UnknownParameter(id))?
            .validate(v)?;
        self.params[id.0 as usize] = v;
        Ok(())
    }
    fn prepare(&mut self, spec: ProcessSpec) {
        self.rate = spec.sample_rate().max(8000.);
        self.reset();
    }
    fn reset(&mut self) {
        self.circuit = Circuit::new(self.rate);
        self.started = false;
        self.cv.fill(0.);
    }
    fn process_silence(&mut self, frames: usize) -> bool {
        if !matches!(
            self.kind,
            Module::Follower | Module::Envelope | Module::Slew
        ) || self.circuit.env.to_bits() != 0
        {
            return false;
        }
        // The previous block may have reached zero only at its last sample.
        // Never replay an old control voltage into a sleeping downstream node.
        self.cv[..frames.min(512)].fill(0.);
        true
    }
    fn process(&mut self, frames: &mut [StereoFrame]) {
        self.process_sidechain(frames, None);
    }
    fn process_sidechain(&mut self, frames: &mut [StereoFrame], key: Option<&[StereoFrame]>) {
        if self.bypassed {
            self.cv.fill(0.);
            return;
        }
        for (i, chunk) in frames.chunks_mut(self.cv.len()).enumerate() {
            let side = key.map(|s| s.get(i * self.cv.len()..).unwrap_or_default());
            self.render(chunk, side);
        }
    }
    fn monitor_value(&self) -> Option<f32> {
        match self.kind {
            Module::Auto | Module::Ladder => Some(self.circuit.cutoff_hz),
            Module::Follower | Module::Envelope | Module::Slew => {
                Some(self.circuit.env.min(1.) as f32)
            }
            _ => None,
        }
    }
    fn control_output(&self) -> Option<&[f32]> {
        matches!(
            self.kind,
            Module::Follower | Module::Envelope | Module::Slew
        )
        .then_some(&self.cv)
    }
    fn is_bypassed(&self) -> bool {
        self.bypassed
    }
    fn set_bypassed(&mut self, b: bool) {
        self.bypassed = b;
    }
}
