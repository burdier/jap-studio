//! One cycle shared by the synth voices and the editor.
use std::f32::consts::TAU;
pub const LFO_POINTS: usize = 16;
pub(super) const INITIAL_PATTERN: [f32; LFO_POINTS] = [
    0., 0.4, 0.75, 0.95, 1., 0.6, 0.22, 0., -0.2, -0.45, -0.7, -1., -0.65, -0.3, 0.2, 0.35,
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LfoTiming {
    #[default]
    Straight,
    Triplet,
    Dotted,
}
impl LfoTiming {
    pub const ALL: [Self; 3] = [Self::Straight, Self::Triplet, Self::Dotted];
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LfoShape {
    #[default]
    Sine = 0,
    Tri = 1,
    SawUp = 2,
    SawDown = 3,
    Square = 4,
    Random = 5,
    Curve = 6,
    Steps = 7,
}

impl LfoShape {
    pub const ALL: [Self; 8] = [
        Self::Sine,
        Self::Tri,
        Self::SawUp,
        Self::SawDown,
        Self::Square,
        Self::Random,
        Self::Curve,
        Self::Steps,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Sine => "Sine",
            Self::Tri => "Tri",
            Self::SawUp => "Saw ↑",
            Self::SawDown => "Saw ↓",
            Self::Square => "Square",
            Self::Random => "S&H",
            Self::Curve => "Curve",
            Self::Steps => "Steps",
        }
    }

    pub fn from_u8(v: u8) -> Self {
        Self::ALL.get(usize::from(v)).copied().unwrap_or_default()
    }
}

#[inline]
pub fn lfo_rate_hz(rate: f32, sync: bool, bpm: f32, timing: LfoTiming) -> f32 {
    if sync {
        // Musical divisions: 4 bars, 2 bars, 1 bar, 1/2, 1/4, 1/8, 1/16, 1/32
        const MULT: [f32; 8] = [0.0625, 0.125, 0.25, 0.5, 1.0, 2.0, 4.0, 8.0];
        let idx = ((rate * 7.0).round() as usize).min(7);
        (bpm / 60.0)
            * MULT[idx]
            * match timing {
                LfoTiming::Straight => 1.,
                LfoTiming::Triplet => 1.5,
                LfoTiming::Dotted => 2. / 3.,
            }
    } else {
        0.05 * (320.0_f32).powf(rate) // 0.05 Hz .. 16 Hz
    }
}

impl LfoShape {
    /// Phase is in [0, 1). The voice supplies a held random value once per cycle.
    #[inline]
    pub fn sample(self, phase: f32, held: f32, points: &[f32; LFO_POINTS]) -> f32 {
        match self {
            Self::Sine => (phase * TAU).sin(),
            Self::Tri => 4.0 * (phase - 0.5).abs() - 1.0,
            Self::SawUp => phase * 2.0 - 1.0,
            Self::SawDown => 1.0 - phase * 2.0,
            Self::Square => {
                if phase < 0.5 {
                    1.
                } else {
                    -1.
                }
            }
            Self::Random => held,
            Self::Curve | Self::Steps => {
                let x = phase * LFO_POINTS as f32;
                let i = (x as usize) % LFO_POINTS;
                if self == Self::Steps {
                    return points[i];
                }
                let t = x.fract();
                points[i] + (points[(i + 1) % LFO_POINTS] - points[i]) * t * t * (3. - 2. * t)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{SynthParams, param};
    use super::*;
    #[test]
    fn drawn_cycles_round_trip_and_close_at_the_seam() {
        let mut synth = SynthParams::default();
        synth.set_param(param::LFO2_SHAPE, LfoShape::Curve as u8 as f32);
        let id = param::LFO_POINTS_BASE + LFO_POINTS as u16;
        synth.set_param(id, 0.75);
        synth.set_param(id + 15, -0.75);
        let mut loaded = SynthParams::default();
        for (pid, v) in synth.all_param_pairs() {
            loaded.set_param(pid, v);
        }
        let v = &loaded.voice;
        assert_ne!(v.lfo_points[0], v.lfo_points[1]);
        let points = &v.lfo_points[1];
        assert_eq!(v.lfo2_shape.sample(0., 0., points), 0.75);
        assert!(v.lfo2_shape.sample(31. / 32., 0., points).abs() < 1e-6);
        assert_eq!(LfoShape::Steps.sample(31. / 32., 0., points), -0.75);
        assert!((v.lfo2_shape.sample(0.99999, 0., points) - 0.75).abs() < 1e-5);
    }
    #[test]
    fn quarter_note_variants_at_120_bpm() {
        for (timing, hz) in LfoTiming::ALL.into_iter().zip([2., 3., 4. / 3.]) {
            assert!((lfo_rate_hz(4. / 7., true, 120., timing) - hz).abs() < 1e-5);
            assert_eq!(lfo_rate_hz(0., false, 120., timing), 0.05);
        }
    }
}
