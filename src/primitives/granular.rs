//! Stereo granular resynthesis from the rack input. Parameters latch per grain except mix.
mod resample;
use super::{
    ParameterId, ParameterSpec, Primitive, PrimitiveError, PrimitiveInfo, ProcessSpec,
    SignalProperty, StereoFrame,
};

const fn param(
    i: u32,
    key: &'static str,
    name: &'static str,
    unit: &'static str,
    min: f32,
    max: f32,
    default: f32,
) -> ParameterSpec {
    ParameterSpec {
        id: ParameterId(i),
        key,
        name,
        unit,
        min,
        max,
        default,
    }
}
const PARAMS: [ParameterSpec; 11] = [
    param(0, "size", "Size", "ms", 12., 240., 110.),
    param(1, "rate", "Density", "Hz", 2., 48., 27.),
    param(2, "pitch", "Pitch", "st", -12., 12., 0.),
    param(3, "spray", "Spray", "ms", 0., 400., 85.),
    param(4, "spread", "Spread", "%", 0., 100., 70.),
    param(5, "mix", "Dry/Wet", "%", 0., 100., 50.),
    param(6, "freeze", "Capture", "mode", 0., 1., 0.),
    param(7, "interval", "Interval", "st", -12., 12., 7.),
    param(8, "sync", "Clock", "grid", 0., 3., 0.),
    param(9, "position", "Lookback", "ms", 0., 400., 20.),
    param(10, "mode", "Engine", "mode", 0., 2., 0.),
];

#[derive(Default, Clone, Copy)]
struct Grain {
    cursor: f64,
    speed: f64,
    filter: u8,
    age: u32,
    len: u32,
    gain: StereoFrame,
}
pub struct Granular {
    values: [f32; PARAMS.len()],
    rate: f32,
    bpm: f32,
    history: Box<[StereoFrame]>,
    written: u64,
    grains: [Grain; 24],
    active: usize,
    until_next: f64,
    rng: u32,
    mix: f32,
    smooth: f32,
    v2: bool,
    v3: bool,
    transport: Option<f64>,
    bank: &'static resample::Bank,
    bypass: bool,
    started: bool,
    capture: Option<u64>,
    held: bool,
}
/// Window used by both playback and the rack's grain preview.
pub fn window(t: f32) -> f32 {
    let x = 4.0 * t * (1.0 - t);
    x * x
}
pub fn density(rate: f32, clock: u8, bpm: f32) -> f32 {
    match clock {
        1 => bpm / 15.,
        2 => bpm / 30.,
        3 => bpm / 60.,
        _ => rate,
    }
}
impl Granular {
    pub const INFO: &'static PrimitiveInfo = &PrimitiveInfo {
        id: "elevate.time.granular",
        name: "Hay Grain",
        properties: &[
            SignalProperty::Time,
            SignalProperty::Frequency,
            SignalProperty::Spatial,
        ],
        parameters: &PARAMS,
    };
    pub fn new(spec: ProcessSpec) -> Self {
        let rate = spec.sample_rate().clamp(8000., 384000.) as f32;
        Self {
            values: PARAMS.map(|p| p.default),
            rate,
            bpm: 120.,
            history: vec![[0.; 2]; (rate * 2.).ceil() as usize + 8].into_boxed_slice(),
            written: 0,
            grains: [Grain::default(); 24],
            active: 0,
            until_next: 0.,
            rng: 0x725a30b1,
            mix: 0.5,
            smooth: 1. - (-1. / (0.005 * rate)).exp(),
            v2: false,
            v3: false,
            transport: None,
            bank: resample::Bank::shared(),
            bypass: false,
            started: false,
            capture: None,
            held: false,
        }
    }
    fn random(&mut self) -> f32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 17;
        self.rng ^= self.rng << 5;
        (self.rng >> 8) as f32 / 16777216.
    }
    fn spawn(&mut self) {
        let [
            size,
            _,
            pitch,
            spray,
            spread,
            _,
            _,
            interval,
            _,
            position,
            mode,
        ] = self.values;
        let len = (self.rate * size * 0.001).round() as u32;
        let delay = ((position + self.random() * spray) * self.rate * 0.001) as f64;
        let pan = if mode == 1. {
            spread * 0.01
        } else {
            (2. * self.random() - 1.) * spread * 0.01
        };
        let voices = if mode == 1. { 2 } else { 1 };
        for voice in 0..voices {
            if self.active == self.grains.len() {
                break;
            }
            let pitch = if voice == 0 { pitch } else { pitch + interval };
            let speed = 2f64.powf(f64::from(pitch) / 12.) * if mode == 2. { -1. } else { 1. };
            // Reserve all samples before playback. A mid-grain freeze cannot outrun the write head.
            let filter = if self.v3 {
                pitch.ceil().clamp(0., 24.) as u8
            } else {
                0
            };
            let guard = if filter > 0 {
                (resample::GUARD + 1) as f64
            } else {
                2.
            };
            let cursor = self.written as f64 - guard - delay - speed.max(0.) * f64::from(len - 1);
            let p = if voice == 0 { -pan } else { pan };
            self.grains[self.active] = Grain {
                cursor,
                speed,
                filter,
                age: 0,
                len,
                gain: if self.v2 {
                    // Constant-energy image, including unpitched cloud/reverse.
                    [(1. - p).sqrt(), (1. + p).sqrt()]
                } else {
                    [(1. - p).min(1.), (1. + p).min(1.)]
                },
            };
            self.active += 1;
        }
    }
    fn render(&mut self) -> StereoFrame {
        let mut sum = [0.; 2];
        let mut weight = [0.; 2];
        let mut i = 0;
        let cap = self.history.len();
        while i < self.active {
            let g = &mut self.grains[i];
            let margin = if g.filter > 0 {
                resample::GUARD as f64
            } else {
                0.
            };
            if g.cursor >= self.written.saturating_sub(cap as u64) as f64 + margin
                && g.cursor + margin.max(1.) < self.written as f64
            {
                let n = g.cursor as usize;
                let frac = (g.cursor - n as f64) as f32;
                let filtered =
                    (g.filter > 0).then(|| self.bank.read(&self.history, n, frac, g.filter));
                let a = self.history[n % cap];
                let b = self.history[(n + 1) % cap];
                let neighbours = if self.v2
                    && n as u64 > self.written.saturating_sub(cap as u64)
                    && n as u64 + 2 < self.written
                {
                    Some((self.history[(n - 1) % cap], self.history[(n + 2) % cap]))
                } else {
                    None
                };
                let env = window(g.age as f32 / (g.len - 1) as f32);
                for ch in 0..2 {
                    let w = env * g.gain[ch];
                    let sample = if let Some(pair) = filtered {
                        pair[ch]
                    } else if let Some((left, right)) = neighbours {
                        super::interpolation::cubic(left[ch], a[ch], b[ch], right[ch], frac)
                    } else {
                        a[ch] + (b[ch] - a[ch]) * frac
                    };
                    sum[ch] += sample * w;
                    weight[ch] += if self.v2 { env } else { w };
                }
            }
            g.age += 1;
            g.cursor += g.speed;
            if g.age == g.len {
                self.active -= 1;
                self.grains[i] = self.grains[self.active];
            } else {
                i += 1
            }
        }
        for ch in 0..2 {
            sum[ch] /= weight[ch].max(1.)
        }
        sum
    }
}
impl Primitive for Granular {
    fn set_v2(&mut self, active: bool) {
        self.v2 = active;
    }
    fn set_v3(&mut self, active: bool) {
        self.v3 = active;
    }
    fn set_transport_beat(&mut self, beat: Option<f64>) {
        self.transport = beat.filter(|v| v.is_finite());
    }
    fn info(&self) -> &'static PrimitiveInfo {
        Self::INFO
    }
    fn parameter(&self, id: ParameterId) -> Result<f32, PrimitiveError> {
        self.values
            .get(id.0 as usize)
            .copied()
            .ok_or(PrimitiveError::UnknownParameter(id))
    }
    fn set_parameter(&mut self, id: ParameterId, v: f32) -> Result<(), PrimitiveError> {
        let p = PARAMS
            .get(id.0 as usize)
            .ok_or(PrimitiveError::UnknownParameter(id))?;
        p.validate(v)?;
        if matches!(id.0, 6 | 8 | 10) && v.fract() != 0. {
            return Err(PrimitiveError::InvalidValue {
                parameter: id,
                value: v,
                min: p.min,
                max: p.max,
            });
        }
        self.values[id.0 as usize] = v;
        Ok(())
    }
    fn prepare(&mut self, spec: ProcessSpec) {
        let mut next = Self::new(spec);
        next.values = self.values;
        next.bpm = self.bpm;
        next.bypass = self.bypass;
        next.v2 = self.v2;
        next.v3 = self.v3;
        *self = next;
    }
    fn set_tempo_bpm(&mut self, bpm: f64) {
        if bpm.is_finite() {
            self.bpm = bpm.clamp(20., 600.) as f32
        }
    }
    fn process(&mut self, frames: &mut [StereoFrame]) {
        if self.bypass || frames.is_empty() {
            return;
        }
        let [size, rate, _, spray, _, mix, freeze, _, sync, position, _] = self.values;
        let target = mix * 0.01;
        if !self.started {
            self.mix = target;
            self.started = true;
        }
        let period = f64::from(self.rate) / f64::from(density(rate, sync as u8, self.bpm));
        self.until_next = self.until_next.min(period);
        // Re-anchor synced grains at each published transport position, including
        // seeks and loop wraps. Consume the beat once even for sub-block processing.
        if self.v3
            && sync > 0.
            && let Some(beat) = self.transport.take()
        {
            let division = match sync as u8 {
                1 => 0.25,
                2 => 0.5,
                _ => 1.,
            };
            let phase = (beat / division).rem_euclid(1.) * period;
            self.until_next = if phase < 0.5 || period - phase <= 0.5 {
                0.
            } else {
                (period - phase).round()
            };
        }
        if freeze == 0. {
            self.held = false;
        }
        let threshold = if self.v3 && freeze == 1. {
            // The fastest voice determines the read span. A +12/+12 harmony
            // consumes four input samples per output sample. Include both FIR wings.
            let pitch = self.values[2]
                + if self.values[10] == 1. {
                    self.values[7].max(0.)
                } else {
                    0.
                };
            let speed = 2f64.powf(f64::from(pitch).max(0.) / 12.);
            let len = (size * self.rate * 0.001).round();
            let span = f64::from(len) * speed + f64::from((position + spray) * self.rate * 0.001);
            span.ceil() as u64 + 2 * resample::GUARD as u64 + 2
        } else {
            ((size + position + spray) * self.rate * 0.001).ceil() as u64
        };
        for f in frames {
            let input = f.map(|x| if x.is_finite() { x } else { 0. });
            // A restored Freeze preset must acquire audio before holding its first snapshot.
            if !self.held {
                if input[0].abs().max(input[1].abs()) > 1e-7 {
                    self.capture.get_or_insert(self.written);
                }
                if freeze == 1.
                    && self
                        .capture
                        .is_some_and(|start| self.written - start >= threshold)
                {
                    self.held = true;
                } else {
                    self.history[self.written as usize % self.history.len()] = input;
                    self.written += 1;
                }
            }
            if self.until_next <= 0. {
                self.spawn();
                self.until_next += period;
            }
            self.until_next -= 1.;
            let wet = self.render();
            self.mix += self.smooth * (target - self.mix);
            if (self.mix - target).abs() < 1e-5 {
                self.mix = target
            }
            for ch in 0..2 {
                f[ch] = input[ch] * (1. - self.mix) + wet[ch] * self.mix;
            }
        }
    }
    fn reset(&mut self) {
        self.written = 0;
        self.transport = None;
        self.active = 0;
        self.until_next = 0.;
        self.rng = 0x725a30b1;
        self.started = false;
        self.capture = None;
        self.held = false;
    }
    fn is_bypassed(&self) -> bool {
        self.bypass
    }
    fn set_bypassed(&mut self, v: bool) {
        self.bypass = v;
    }
}

#[cfg(test)]
mod tests;
