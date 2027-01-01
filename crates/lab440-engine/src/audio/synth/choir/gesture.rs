//! Each singer shapes a phrase at the section's control rate. The audio
//! renderer interpolates these targets, retaining glottal and vibrato phase.
use super::random;

#[derive(Default, Clone, Copy)]
pub(super) struct Targets {
    // Offsets from the performed vowel and effort.
    pub(super) open: f32,
    pub(super) front: f32,
    pub(super) effort: f32,
    // Keep effort, air, gain and pitch adjacent for the audio-rate slew.
    pub(super) air: f32,
    pub(super) gain: f32,
    pub(super) cents: f32,
    pub(super) vibrato: f32,
}

#[derive(Default)]
pub(super) struct Gesture {
    rng: u32,
    age: f32,
    attack: f32,
    accent: f32,
    vibrato_delay: f32,
    voice: f32,
    tongue: f32,
    pressure: f32,
    target: f32,
    hold: f32,
    timing_bias: f32,
    lead: f32,
    curve: f32,
}

fn signed(rng: &mut u32) -> f32 {
    2. * random(rng) - 1.
}

fn smooth(x: f32) -> f32 {
    let x = x.clamp(0., 1.);
    x * x * (3. - 2. * x)
}

impl Gesture {
    pub(super) fn new(seed: u32, delay_seconds: f32) -> Self {
        // Separate stream so the gesture never changes the air noise sequence.
        let mut rng = (seed ^ 0x9e37_79b9).wrapping_mul(0x85eb_ca6b) | 1;
        Self {
            age: -delay_seconds,
            attack: 0.075 + 0.095 * random(&mut rng),
            vibrato_delay: 0.040 + 0.135 * random(&mut rng),
            voice: signed(&mut rng),
            tongue: signed(&mut rng),
            pressure: 0.4 * signed(&mut rng),
            timing_bias: signed(&mut rng),
            rng,
            ..Self::default()
        }
    }

    pub(super) fn attack_touch(&mut self, accent: f32) {
        // Gentle attacks spend longer on air before the vowel comes into focus.
        self.accent = accent;
        self.attack *= 1. - 0.65 * accent;
        self.vibrato_delay *= 1. - 0.48 * accent;
    }

    pub(super) fn link(&mut self) {
        // Keep the breath and the singer's tendency to lead or follow.
        self.lead = 0.68 * self.timing_bias + 0.32 * signed(&mut self.rng);
        self.curve = signed(&mut self.rng);
    }

    pub(super) fn update(
        &mut self,
        dt: f32,
        slide_t: f32,
        interval_st: f32,
        timing: f32,
        tuning: f32,
        release_seconds: f32,
    ) -> Targets {
        let age = self.age.max(0.);
        self.age = (self.age + dt).min(1.);
        // Slowly redistribute breath support over the sustained vowel.
        if self.hold <= 0. {
            self.target = signed(&mut self.rng);
            self.hold = 0.25 + 0.65 * random(&mut self.rng);
        }
        self.hold -= dt;
        self.pressure += (self.target - self.pressure) * (dt * 6.).min(1.);

        // Bend the shared slide only in flight. The offset and its slope
        // vanish at both ends, even when crossing a wide interval in Solo.
        let t = slide_t.clamp(0., 1.);
        let arch = 4. * t * (1. - t);
        let skew = self.lead + 0.45 * self.curve * (2. * t - 1.);
        let cents = (interval_st * 16.).clamp(-52., 52.) * timing * skew * arch * arch;
        // A singer who arrives early also shapes the vowel a little earlier.
        let jaw_t = t + 0.19 * timing * self.lead * arch;
        let change = 4. * jaw_t * (1. - jaw_t) * (0.7 + 0.3 * self.curve);
        let onset = 1. - smooth(age / self.attack);
        let support = 0.36 * self.voice + 0.64 * self.pressure;
        let ease = 0.8 * onset + 0.35 * change;
        let vibrato = smooth((age - self.vibrato_delay) / (0.16 + 0.5 * self.attack));

        // Settle into pitch with the jaw. Zero tuning spread keeps a clean attack.
        let approach = tuning * (14. * self.tongue - 9.) * onset;
        let accent = self.accent * onset;
        // Relax the jaw and vocal folds together while the shared envelope
        // controls the tail duration. No new noise stream or phase reset.
        let duration = 0.105 + 0.055 * timing * self.timing_bias;
        let end = smooth(release_seconds / duration);
        Targets {
            open: 0.025 * support - 0.066 * ease - 0.055 * end,
            front: 0.018 * self.tongue + 0.012 * self.pressure + 0.022 * ease * self.tongue,
            effort: 0.084 * support - 0.105 * ease - 0.19 * end + 0.24 * accent,
            air: (0.54 + 0.78 * onset - 0.85 * accent + 0.14 * change + 0.42 * end)
                * (1. - 0.29 * support),
            vibrato: vibrato * (1. + 0.15 * self.pressure - 0.30 * change) * (1. - 0.75 * end),
            gain: 1. + 0.095 * support - 0.080 * ease - 0.22 * end,
            cents: cents + approach,
        }
    }
}

// The section takes turns breathing. A single clock keeps neighboring singers
// from dropping out together, even when the player automates ensemble size.
#[derive(Default)]
pub(super) struct Breaths {
    rng: u32,
    singer: usize,
    until: f32,
    age: f32,
    duration: f32,
}

impl Breaths {
    pub(super) fn new(seed: u32, count: usize) -> Self {
        let mut rng = seed.wrapping_mul(0x9e37_79b9) | 1;
        Self {
            singer: rng as usize % count,
            until: 3.2 + 2.1 * random(&mut rng),
            rng,
            ..Self::default()
        }
    }

    pub(super) fn advance(&mut self, dt: f32, count: usize, sustained: bool) {
        self.age += dt;
        if count < 2 || !sustained {
            return;
        }
        self.until -= dt;
        if self.until <= 0. && self.age >= self.duration {
            self.singer = (self.singer + 1) % count;
            self.until += (5.6 + 2.6 * random(&mut self.rng)) / count as f32;
            self.duration = 0.26 + 0.105 * random(&mut self.rng);
            self.age = 0.;
        }
    }

    pub(super) fn shape(&self, i: usize, count: usize, breath: f32, g: &mut Targets) {
        if i != self.singer || count < 2 || self.age >= self.duration {
            return;
        }
        // A short withdrawal followed by a softer, longer return. Keep some
        // tone in small sections and let the Breath control disable the gesture.
        let t = self.age / self.duration;
        let dip = smooth(t / 0.32) * smooth((1. - t) / 0.54);
        let amount = dip * (breath * 4.).min(1.) * (count as f32 * 0.14).min(1.);
        g.gain *= 1. - 0.86 * amount;
        g.vibrato *= 1. - 0.95 * amount;
        g.effort -= 0.22 * amount;
        g.air *= 1. + 1.4 * amount;
        g.open -= 0.05 * amount;
    }
}
