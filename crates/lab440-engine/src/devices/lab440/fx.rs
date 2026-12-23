//! Stereo rack controls are per patch. Old patches bypass all three returns.
use super::{B_HQ, COUNT, offset};

pub const DELAY_MIX: u16 = B_HQ + 1;
pub const DELAY_TIME: u16 = DELAY_MIX + 1;
pub const DELAY_FEEDBACK: u16 = DELAY_MIX + 2;
pub const DELAY_SYNC: u16 = DELAY_MIX + 3;
pub const DELAY_CROSS: u16 = DELAY_MIX + 4;
pub const REVERB_MIX: u16 = DELAY_MIX + 5;
pub const REVERB_DECAY: u16 = DELAY_MIX + 6;
pub const REVERB_DAMP: u16 = DELAY_MIX + 7;
pub const REVERB_SIZE: u16 = DELAY_MIX + 8;
pub const COMP_MIX: u16 = DELAY_MIX + 9;
pub const COMP_THRESHOLD: u16 = DELAY_MIX + 10;
pub const COMP_RATIO: u16 = DELAY_MIX + 11;
pub const SINE_BLEND: u16 = DELAY_MIX + 12;

pub const DIVISIONS: [&str; 9] = [
    "Free", "1/16", "1/8T", "1/8", "1/8D", "1/4", "1/4D", "1/2", "1/1",
];
const BEATS: [f32; 9] = [0., 0.25, 1. / 3., 0.5, 0.75, 1., 1.5, 2., 4.];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Controls([f32; (SINE_BLEND - DELAY_MIX) as usize]);
impl Controls {
    pub const INIT: Self = Self([0., 0.61, 0.37, 0., 0., 0., 0.5, 0.55, 0.58, 0., 0.625, 0.5]);
    pub(crate) fn load(values: &[f32; COUNT]) -> Self {
        Self(std::array::from_fn(|i| values[offset(DELAY_MIX) + i]))
    }
    pub(crate) fn store(self, values: &mut [f32; COUNT]) {
        values[offset(DELAY_MIX)..offset(SINE_BLEND)].copy_from_slice(&self.0);
    }
    pub(crate) fn get(&self, id: u16) -> f32 {
        self.0[(id - DELAY_MIX) as usize]
    }
    pub(crate) fn active(&self) -> bool {
        self.get(DELAY_MIX) > 0. || self.get(REVERB_MIX) > 0. || self.get(COMP_MIX) > 0.
    }
    pub(crate) fn seconds(&self, bpm: f32) -> f32 {
        let step = division(self.get(DELAY_SYNC));
        if step == 0 {
            free_time(self.get(DELAY_TIME))
        } else {
            BEATS[step] * 60. / bpm.clamp(20., 300.)
        }
    }
}
fn division(x: f32) -> usize {
    (8. * x.clamp(0., 1.)).round() as usize
}
fn free_time(x: f32) -> f32 {
    0.01 * 200_f32.powf(x)
}
pub(crate) fn decay(x: f32) -> f32 {
    0.25 * 40_f32.powf(x)
}
pub(crate) fn threshold(x: f32) -> f32 {
    48. * (x - 1.)
}
pub(crate) fn ratio(x: f32) -> f32 {
    16_f32.powf(x)
}
pub fn readout(id: u16, x: f32) -> String {
    match id {
        DELAY_SYNC => DIVISIONS[division(x)].to_owned(),
        DELAY_TIME => format!("{:.0} ms", 1000. * free_time(x)),
        DELAY_FEEDBACK => format!("{:.0}%", 94. * x),
        REVERB_DECAY => format!("{:.2} s", decay(x)),
        COMP_THRESHOLD => format!("{:.1} dB", threshold(x)),
        COMP_RATIO => format!("{:.1}:1", ratio(x)),
        _ => format!("{:.0}%", 100. * x),
    }
}

/// Approximate a 60 dB decay for the voice and serial time effects. Respect
/// the transport's 30 second ceiling and preserve legacy lengths when dry.
pub fn tail_frames(params: &crate::devices::synth::SynthParams, rate: u32, bpm: f32) -> u64 {
    use crate::devices::synth::SynthEngineKind;
    if params.engine != SynthEngineKind::Lab440 {
        return 0;
    }
    let c = Controls::load(&params.lab);
    if c.get(DELAY_MIX) <= 0. && c.get(REVERB_MIX) <= 0. {
        return 0;
    }
    let mut seconds = 1000_f32.ln() * super::decode(params.lab[offset(super::RELEASE)], 0.01, 4.);
    if c.get(DELAY_MIX) > 0. {
        let feedback = 0.94 * c.get(DELAY_FEEDBACK);
        let repeats = if feedback > 0. {
            (0.001_f32.ln() / feedback.ln()).ceil()
        } else {
            1.
        };
        seconds += repeats * c.seconds(bpm);
    }
    if c.get(REVERB_MIX) > 0. {
        seconds += decay(c.get(REVERB_DECAY));
    }
    (seconds.min(30.) * rate as f32).ceil() as u64
}
