//! Each singer shapes a phrase at the section's control rate. The audio
//! renderer interpolates these targets, retaining glottal and vibrato phase.
use super::random;

#[derive(Default, Clone, Copy)]
pub(super) struct Targets {
    // Offsets from the performed vowel and effort.
    pub(super) open: f32,
    pub(super) front: f32,
    pub(super) effort: f32,
    // Multipliers of the breath, vibrato depth and sung amplitude.
    pub(super) air: f32,
    pub(super) vibrato: f32,
    pub(super) gain: f32,
    pub(super) cents: f32,
}

#[derive(Default)]
pub(super) struct Gesture {
    rng: u32,
    age: f32,
    attack: f32,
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
        // Relax the jaw and vocal folds together while the shared envelope
        // controls the tail duration. No new noise stream or phase reset.
        let duration = 0.105 + 0.055 * timing * self.timing_bias;
        let end = smooth(release_seconds / duration);
        Targets {
            open: 0.025 * support - 0.066 * ease - 0.055 * end,
            front: 0.018 * self.tongue + 0.012 * self.pressure + 0.022 * ease * self.tongue,
            effort: 0.084 * support - 0.105 * ease - 0.19 * end,
            air: (0.54 + 0.78 * onset + 0.14 * change + 0.42 * end) * (1. - 0.29 * support),
            vibrato: vibrato * (1. + 0.15 * self.pressure - 0.30 * change) * (1. - 0.75 * end),
            gain: 1. + 0.095 * support - 0.080 * ease - 0.22 * end,
            cents: cents + approach,
        }
    }
}
