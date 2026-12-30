//! RC relaxation oscillator, including propagation delay and finite source impedance.
//! Audio-rate pitch modulation enters directly at the charging current. Continuous
//! panel changes and channel pitch bend use the slower control smoothing path.
use super::LabPatch;
use std::f64::consts::{FRAC_PI_2, LN_2, TAU};

const OS: usize = 8;
#[cfg(target_arch = "x86_64")]
mod bank;
mod decimator;
use decimator::Decimator;

#[derive(Clone, Copy, Default)]
struct Stroke {
    conductance: f64,
    eq: f64,
    tau: f64,
    trip: f64,
    delay: f64,
    end: f64,
    intercept: f64,
    slope: f64,
    change: f64,
    average: f64,
}

impl Stroke {
    // Eliminate the resistive nodes with the capacitor voltage held fixed.
    fn new([r, _, rail, shape, _, nonideal]: [f64; 6], high: bool) -> Self {
        let d = 1.25_f64.powf(shape);
        let r2 = 20000. * (2. / d - 1.);
        let r3 = 20000. * (2. * d - 1.);
        let input_g = nonideal * 1e-13;
        let bias = nonideal * 1e-12;
        let rp = 1. / (1. / r2 + 1. / r3 + input_g);
        let vp = rp * (rail / r2 - bias);
        let div = rp + 20000.;
        let ro = nonideal * if high { 30. } else { 43.75 };
        let denom = 1. + ro / div + ro / r;
        let intercept = ((if high { rail } else { 0. }) + ro * vp / div) / denom;
        let slope = ro / r / denom;
        let g = (1. - slope) / r + input_g;
        let eq = (intercept / r - bias) / g;
        let k = rp / div;
        let offset = nonideal * if high { 0.0016 } else { 0.0004 };
        let trip = (vp * (1. - k) + k * intercept + offset) / (1. - k * slope);
        let delay = nonideal * if high { 45e-9 } else { 47e-9 };
        Self {
            conductance: g,
            eq,
            trip,
            delay,
            intercept,
            slope,
            ..Self::default()
        }
    }

    fn retime(&mut self, capacitance: f64, dt: f64) {
        self.tau = capacitance / self.conductance;
        self.end = self.eq + (self.trip - self.eq) * (-self.delay / self.tau).exp();
        self.change = -(-dt / self.tau).exp_m1();
        self.average = self.change * self.tau / dt;
    }

    fn until_edge(self, u: f64) -> f64 {
        // Moving a control can push the threshold past the current voltage.
        self.tau * ((u - self.eq) / (self.trip - self.eq)).max(1.).ln() + self.delay
    }
}

#[derive(Clone, Copy, Default)]
pub struct Oscillator {
    fm: f32,
    pitch_ratio: f64,
    // Only set_goal changes the target. Avoid six comparisons per frame
    // once the smoothed controls have landed exactly on it.
    settling: bool,
    saw: f64,
    sine: f64,
    sine_target: f64,
    period: f64,
    rising: f64,
    ramp_gain: f64,
    ramp_dc: f64,
    pub rate: f64,
    pub note: f64,
    pub controls: [f64; 6],
    pub target: [f64; 6],
    last: [f32; 7],
    steps: [Stroke; 2],
    high: bool,
    cap: f64,
    left: f64,
    control_rate: f64,
    pub blend_rate: f64,
    dc_rate: f64,
    gains: [f64; 3],
    mix_goal: [f64; 3],
    probe: [f64; 2],
    dc: f64,
    fir: Decimator,
}
impl Oscillator {
    pub fn start(
        &mut self,
        note: f64,
        rate: f64,
        patch: &LabPatch,
        bend: f32,
        probes: [f32; 2],
        phase: f64,
    ) {
        *self = Self {
            note,
            rate,
            high: true,
            pitch_ratio: 1.,
            saw: f64::from(patch.saw),
            sine: f64::from(patch.sine_blend),
            last: [f32::NAN; 7],
            control_rate: -(-1. / (0.005 * rate)).exp_m1(),
            blend_rate: -(-1. / (0.004 * rate)).exp_m1(),
            dc_rate: -(-TAU * 8. / rate).exp_m1(),
            ..Self::default()
        };
        self.set_goal(patch, bend, probes);
        self.controls = self.target;
        self.settling = false;
        self.rebuild(true, true, 1.);
        if phase > 0. {
            // Set the initial capacitor charge from elapsed time in the RC
            // cycle. Phase zero still gives a repeatable hard bass attack.
            let [lo, hi] = self.steps;
            let up = hi.until_edge(lo.end);
            let down = lo.until_edge(hi.end);
            let t = phase * (up + down);
            self.high = t < up;
            let (start, dt, duration) = if self.high {
                (lo.end, t, up)
            } else {
                (hi.end, t - up, down)
            };
            let s = self.steps[self.high as usize];
            self.cap = s.eq + (start - s.eq) * (-dt / s.tau).exp();
            self.left = duration - dt;
        }
    }

    #[inline(always)]
    pub fn set_goal(&mut self, p: &LabPatch, bend: f32, [shape, mix]: [f32; 2]) {
        self.sine_target = f64::from(p.sine_blend);
        let fields = [
            p.resistance,
            p.capacitance,
            p.rail,
            shape,
            mix,
            p.imperfections,
            p.tune + bend,
        ];
        if self.last == fields {
            return;
        }
        self.last = fields;
        self.settling = true;
        let [r, c, v, shape, mix, real, tune] =
            fields.map(|x| if x.is_finite() { f64::from(x) } else { 0. });
        let scale = ((69. - self.note - tune.clamp(-96., 96.)) / 12.).exp2();
        self.target = [
            r.clamp(150000., 170000.),
            c.clamp(8., 100.) * scale,
            v.clamp(4.5, 5.5),
            shape.clamp(-1., 1.),
            mix.clamp(0., 1.),
            real.clamp(0., 1.),
        ];
    }

    #[inline(always)]
    fn rebuild(&mut self, initial: bool, network_changed: bool, ratio: f64) {
        let dt = self.pitch_ratio / (self.rate * OS as f64);
        let mut c = self.controls;
        // Equivalent time constant for exponential current control. FM must not
        // pass through the 5 ms knob smoothing, which would suppress a VCO modulator.
        c[1] *= ratio;
        // Keep even the shortest stroke longer than one internal step.
        c[1] = c[1].max(1e9 / (2. * LN_2 * c[0] * 0.45 * self.rate));
        // FM and pitch change the effective capacitance or clock every sample.
        // The resistive network and probe mix only change with the panel controls.
        let pending = !initial && self.left <= self.steps[self.high as usize].delay;
        if network_changed {
            self.steps = [Stroke::new(c, false), Stroke::new(c, true)];
            let (sin, cos) = (c[4] * FRAC_PI_2).sin_cos();
            self.probe = [0.74 * cos, 0.46 * sin / c[2]];
        }
        let capacitance = c[1] * 1e-9 + c[5] * 6e-12;
        for stroke in &mut self.steps {
            stroke.retime(capacitance, dt);
        }
        let [lo, hi] = self.steps;
        let up = hi.until_edge(lo.end);
        let down = lo.until_edge(hi.end);
        self.period = up + down;
        self.rising = up;
        if initial {
            self.cap = lo.end;
        }
        if !pending {
            self.left = self.steps[self.high as usize].until_edge(self.cap);
        }
        // Closed integrals give the DC offset of the two asymmetric probes.
        let cu = hi.eq * up + (lo.end - hi.end) * hi.tau;
        let cd = lo.eq * down + (hi.end - lo.end) * lo.tau;
        // A switched inverter unfolds the charging and discharging branches
        // of the measured capacitor into a ramp. Both branches meet at Vhi.
        self.ramp_gain = 0.39 / (hi.end - lo.end);
        self.ramp_dc = self.ramp_gain * (hi.end * (up - down) - cu + cd) / (up + down);
        let ou = hi.intercept * up + hi.slope * cu;
        let od = lo.intercept * down + lo.slope * cd;
        let a = self.probe[0] / (hi.end - lo.end);
        let b = self.probe[1];
        self.mix_goal = [a, b, -(a * (cu + cd) + b * (ou + od)) / (up + down)];
        if initial {
            self.gains = self.mix_goal;
        }
    }

    pub fn oscillator(&mut self, fm: f32, saw: f32, pitch_ratio: f64) -> f64 {
        self.advance(fm, saw, pitch_ratio);
        self.output(self.fir.decimate())
    }
    pub fn pair(a: &mut Self, b: &mut Self, fm: [f32; 2], saw: f32, pitch: [f64; 4]) -> [f64; 2] {
        let mut scale = Fm::default();
        let dt = [
            a.prepare_frame(fm[0], saw, pitch[0], &mut scale),
            b.prepare_frame(fm[1], saw, pitch[1], &mut scale),
        ];
        Self::bank_two([a, b], dt);
        Self::lane2([a, b])
    }

    #[inline]
    pub fn lane2([a, b]: [&mut Self; 2]) -> [f64; 2] {
        let [x, y] = a.fir.pair(&b.fir);
        [a.output(x), b.output(y)]
    }

    #[cfg(not(target_arch = "x86_64"))]
    pub fn layers2([(a, b), (c, d)]: [(&mut Self, &mut Self); 2]) -> ([f64; 2], [f64; 2]) {
        (Self::lane2([a, c]), Self::lane2([b, d]))
    }

    #[cfg(not(target_arch = "x86_64"))]
    pub fn lane4([a, b, c, d]: [&mut Self; 4]) -> [f64; 4] {
        let [w, x] = Self::lane2([a, b]);
        let [y, z] = Self::lane2([c, d]);
        [w, x, y, z]
    }

    // Two voices with two layers occupy all four single-precision FIR lanes.
    #[cfg(target_arch = "x86_64")]
    #[inline]
    pub fn layers2([(a, b), (c, d)]: [(&mut Self, &mut Self); 2]) -> ([f64; 2], [f64; 2]) {
        let [w, x, y, z] = Decimator::four([&a.fir, &c.fir, &b.fir, &d.fir]);
        ([a.output(w), c.output(x)], [b.output(y), d.output(z)])
    }

    // Decimate both banks before updating the independent output stages.
    #[cfg(target_arch = "x86_64")]
    pub fn lane4(group: [&mut Self; 4]) -> [f64; 4] {
        let y = Decimator::four(group.each_ref().map(|v| &v.fir));
        std::array::from_fn(|i| group[i].output(y[i]))
    }

    pub fn layers4(v: [(&mut Self, &mut Self); 4]) -> ([f64; 4], [f64; 4]) {
        let (a, b) = Decimator::layers(
            v.each_ref().map(|(x, _)| &x.fir),
            v.each_ref().map(|(_, y)| &y.fir),
        );
        let mut first = [0.; 4];
        let mut second = [0.; 4];
        for (i, (x, y)) in v.into_iter().enumerate() {
            first[i] = x.output(a[i]);
            second[i] = y.output(b[i]);
        }
        (first, second)
    }

    #[inline]
    fn advance(&mut self, fm: f32, saw: f32, pitch_ratio: f64) {
        self.advance_shared(fm, saw, pitch_ratio, &mut Fm::default());
    }

    fn advance_shared(&mut self, fm: f32, saw: f32, pitch_ratio: f64, scale: &mut Fm) {
        let dt = self.prepare_frame(fm, saw, pitch_ratio, scale);
        self.emit(dt);
    }
    pub fn prepare_frame(&mut self, fm: f32, saw: f32, pitch_ratio: f64, scale: &mut Fm) -> f64 {
        let smoothing = self.settling && self.controls != self.target;
        self.settling = smoothing;
        if smoothing || self.fm != fm || self.pitch_ratio != pitch_ratio {
            self.pitch_ratio = pitch_ratio;
            self.fm = fm;
            let network_changed = smoothing
                && (self.controls[0] != self.target[0] || self.controls[2..] != self.target[2..]);
            if smoothing {
                for (value, goal) in self.controls.iter_mut().zip(self.target) {
                    let delta = goal - *value;
                    let next = *value + delta * self.control_rate;
                    *value = if next == *value || delta.abs() < 1e-9 {
                        goal
                    } else {
                        next
                    };
                }
            }
            self.rebuild(false, network_changed, scale.ratio(fm));
        }
        for (gain, goal) in self.gains.iter_mut().zip(self.mix_goal) {
            *gain += (goal - *gain) * self.blend_rate;
        }
        self.saw += (f64::from(saw) - self.saw) * self.blend_rate;
        self.pitch_ratio / (OS as f64 * self.rate)
    }
    fn emit(&mut self, dt: f64) {
        // Leave a step of margin for rounding. A frame strictly inside
        // one stroke has a fixed comparator state for all eight samples.
        let frame = if self.left > (OS + 1) as f64 * dt {
            self.frame::<false>(dt)
        } else {
            self.frame::<true>(dt)
        };
        self.fir.push(frame);
    }

    #[inline]
    pub fn bank([a, b, c, d]: [&mut Self; 4], [ta, tb, tc, td]: [f64; 4]) {
        #[cfg(target_arch = "x86_64")]
        if is_x86_feature_detected!("avx")
            && a.left > (OS + 1) as f64 * ta
            && b.left > (OS + 1) as f64 * tb
            && c.left > (OS + 1) as f64 * tc
            && d.left > (OS + 1) as f64 * td
        {
            // SAFETY: all four strokes stay on one side of the comparator.
            // The runtime check includes OS support for the AVX registers.
            return unsafe { Self::batch([a, b, c, d], [ta, tb, tc, td]) };
        }
        Self::bank_two([a, b], [ta, tb]);
        Self::bank_two([c, d], [tc, td]);
    }

    #[inline]
    pub fn bank_two(v: [&mut Self; 2], dt: [f64; 2]) {
        // A comparator crossing needs a split integration step. Only the pair
        // containing the edge takes the scalar path.
        #[cfg(target_arch = "x86_64")]
        if v[0].left > (OS + 1) as f64 * dt[0] && v[1].left > (OS + 1) as f64 * dt[1] {
            // SAFETY: SSE2 is guaranteed on x86-64.
            return unsafe { Self::batch_two(v, dt) };
        }
        v[0].emit(dt[0]);
        v[1].emit(dt[1]);
    }

    #[inline]
    fn output(&mut self, y: f64) -> f64 {
        // Recover phase from the RC comparator's remaining time, preserving its
        // tuning, drift, bends and FM. Match the 96-tick FIR group delay plus
        // the half tick between the last measured average and the current edge.
        let y = if self.sine_target > 0. || self.sine > 0. {
            self.sine += (self.sine_target - self.sine) * self.blend_rate;
            if self.sine < 1e-10 {
                self.sine = 0.;
            }
            let elapsed = if self.high { self.rising } else { self.period } - self.left;
            let latency = 96.5 * self.pitch_ratio / (OS as f64 * self.rate);
            let sine = -0.32 * (TAU * (elapsed - latency) / self.period).cos();
            y + (sine - y) * self.sine
        } else {
            y
        };
        self.dc += (y - self.dc) * self.dc_rate;
        let x = y - self.dc;
        if x.abs() > 0.72 {
            x.signum() * (0.72 + 0.2 * ((x.abs() - 0.72) / 0.2).tanh())
        } else {
            x
        }
    }

    #[inline]
    fn frame<const CHECK_EDGE: bool>(&mut self, dt: f64) -> [f32; OS] {
        let [a, b, bias] = self.gains;
        let mut frame = [0.0; OS];
        for i in 0..OS {
            let mut correction = 0.;
            let s = self.steps[self.high as usize];
            let sign = if self.high { 1. } else { -1. };
            let top = self.steps[1].end;
            let (cap, out, ramp) = if !CHECK_EDGE || self.left > dt {
                let u = s.eq + (self.cap - s.eq) * s.average;
                self.cap += (s.eq - self.cap) * s.change;
                self.left -= dt;
                (u, s.intercept + s.slope * u, sign * (top - u))
            } else {
                // Split at the actual transition. Voltage is continuous, and
                // neither the pulse area nor the switch time is grid-snapped.
                let t = self.left;
                let du = (s.eq - self.cap) * -(-t / s.tau).exp_m1();
                let first = s.eq * t - s.tau * du;
                self.cap += du;
                self.high = !self.high;
                let next = self.steps[self.high as usize];
                let rest = dt - t;
                // Only the switched output and the folded ramp have a jump.
                // Measure it at the instantaneous capacitor voltage.
                let pulse = b * (next.intercept - s.intercept + (next.slope - s.slope) * self.cap);
                let ramp = -2. * sign * self.ramp_gain * (top - self.cap);
                let jump = pulse + self.saw * (ramp - pulse);
                correction = self.fir.correct_edge(&mut frame, i, t / dt, jump);
                self.left = next.until_edge(self.cap) - rest;
                let du = (next.eq - self.cap) * -(-rest / next.tau).exp_m1();
                let second = next.eq * rest - next.tau * du;
                self.cap += du;
                (
                    (first + second) / dt,
                    (s.intercept * t
                        + s.slope * first
                        + next.intercept * rest
                        + next.slope * second)
                        / dt,
                    sign * (top * (t - rest) - first + second) / dt,
                )
            };
            let dry = cap * a + out * b + bias;
            frame[i] =
                (dry + self.saw * (self.ramp_gain * ramp - self.ramp_dc - dry) + correction) as f32;
        }
        frame
    }
}

// A patch often sends the same LFO voltage to several pitch jacks.
// Reuse its exponential within the current sample only. Each circuit
// still integrates its own charge, clock, smoothing and pitch drift.
pub struct Fm {
    voltage: f32,
    ratio: f64,
}
impl Default for Fm {
    fn default() -> Self {
        Self {
            voltage: 0.,
            ratio: 1.,
        }
    }
}
impl Fm {
    #[inline]
    fn ratio(&mut self, fm: f32) -> f64 {
        if self.voltage != fm {
            self.voltage = fm;
            self.ratio = (-f64::from(fm) / 12.).exp2();
        }
        self.ratio
    }
}

#[cfg(test)]
#[test]
fn fm_fanout_preserves_independent_pitch_and_clock_updates() {
    let mut p = LabPatch::default();
    let mut reference = [Oscillator::default(); 4];
    for (i, o) in reference.iter_mut().enumerate() {
        o.start(
            37. + 7. * i as f64,
            48000.,
            &p,
            0.,
            [p.shape, p.mix],
            0.17 * i as f64,
        );
    }
    let mut shared = reference;
    for sample in 0..4096 {
        let mut cache = Fm::default();
        let cv = (sample as f32 * 0.005).sin();
        p.shape = if sample >= 2000 { 0.31 } else { 0. };
        for (i, fm) in [cv, cv, -cv, 0.].into_iter().enumerate() {
            let pitch = 1. + (i + sample / 240) as f64 * 0.0001;
            let bend = if sample > 1400 { 0.2 } else { 0. };
            let a = &mut reference[i];
            let b = &mut shared[i];
            for o in [&mut *a, &mut *b] {
                o.set_goal(&p, bend, [p.shape, p.mix]);
            }
            a.advance(fm, p.saw, pitch);
            b.advance_shared(fm, p.saw, pitch, &mut cache);
            assert_eq!(a.cap.to_bits(), b.cap.to_bits());
            assert_eq!(a.left.to_bits(), b.left.to_bits());
            assert_eq!(a.fir.decimate().to_bits(), b.fir.decimate().to_bits());
        }
    }
}

#[cfg(test)]
#[test]
fn sine_probe_tracks_the_circuit_and_reduces_overtones() {
    fn fundamental(blend: f32, bend: f32) -> (f64, f64) {
        let p = LabPatch {
            sine_blend: blend,
            ..LabPatch::default()
        };
        let mut osc = Oscillator::default();
        osc.start(69., 48000., &p, bend, [p.shape, p.mix], 0.);
        let w = TAU / (osc.period * osc.rate);
        let mut energy = 0.;
        let mut re = 0.;
        let mut im = 0.;
        let n = 48000;
        for i in -9600..n {
            let x = osc.oscillator(0., 0., 1.);
            if i >= 0 {
                energy += x * x;
                re += x * (i as f64 * w).cos();
                im += x * (i as f64 * w).sin();
            }
        }
        (
            1. / osc.period,
            2. * (re * re + im * im) / (n as f64 * energy),
        )
    }
    let (plain, original) = fundamental(0., 0.);
    let (sine, purity) = fundamental(1., 0.);
    let (octave, high_purity) = fundamental(1., 12.);
    assert_eq!(plain, sine);
    assert!((octave / sine - 2.).abs() < 0.01);
    assert!(purity > 0.999 && high_purity > 0.999 && original < 0.9);
}

#[cfg(test)]
mod spectrum;
