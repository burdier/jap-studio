//! Piano parameters exposed by RustySynth and their translation to MIDI/RPN messages.
//! No GPUI or CPAL: the UI lists `SPECS`, the instrument applies `controls`.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ParamId {
    MasterVolume,
    Volume,
    Expression,
    Pan,
    Modulation,
    ReverbSend,
    ChorusSend,
    Sustain,
    PitchBend,
    BendRange,
    FineTune,
    CoarseTune,
    Polyphony,
    Effects,
    FilterEnabled,
    FilterMode,
    Cutoff,
    Resonance,
    Sostenuto,
    SoftPedal,
}

/// When a change takes effect.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Applies {
    Live,
    /// Read by the synthesizer on creation: the piano reopens on the next note-on.
    Restart,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct ParamSpec {
    pub id: ParamId,
    pub label: &'static str,
    pub min: f32,
    pub max: f32,
    pub default: f32,
    pub step: f32,
    pub unit: &'static str,
    pub applies: Applies,
}

impl ParamSpec {
    pub fn is_toggle(&self) -> bool {
        self.min == 0.0 && self.max == 1.0 && self.step == 1.0
    }

    /// Fraction 0..1 → value, snapped to step.
    pub fn from_fraction(&self, fraction: f32) -> f32 {
        let fraction = fraction.clamp(0.0, 1.0);
        let raw = if self.id == ParamId::Cutoff {
            self.min * (self.max / self.min).powf(fraction)
        } else {
            self.min + fraction * (self.max - self.min)
        };
        ((raw / self.step).round() * self.step).clamp(self.min, self.max)
    }

    pub fn fraction(&self, value: f32) -> f32 {
        if self.id == ParamId::Cutoff {
            return (value.clamp(self.min, self.max) / self.min).ln() / (self.max / self.min).ln();
        }
        ((value - self.min) / (self.max - self.min)).clamp(0.0, 1.0)
    }

    pub fn display(&self, value: f32) -> String {
        if self.id == ParamId::FilterMode {
            return match value.round() as u8 {
                1 => "HP 12",
                2 => "BP 12",
                _ => "LP 12",
            }
            .into();
        }
        if matches!(self.id, ParamId::Sustain | ParamId::SoftPedal) {
            return format!("{:.0}%", value * 100.);
        }
        if self.is_toggle() {
            return if value >= 0.5 { "ON" } else { "OFF" }.into();
        }
        let decimals = if self.step >= 1.0 { 0 } else { 2 };
        format!("{value:.decimals$}{}", self.unit)
    }
}

const fn spec(
    id: ParamId,
    label: &'static str,
    min: f32,
    max: f32,
    default: f32,
    step: f32,
    unit: &'static str,
    applies: Applies,
) -> ParamSpec {
    ParamSpec {
        id,
        label,
        min,
        max,
        default,
        step,
        unit,
        applies,
    }
}

use Applies::{Live, Restart};
// Older .loro files store the first 18 values, then optional microphone coordinates.
pub(crate) const BASE_PARAMS: usize = 18;

pub(crate) fn specs(choppin: bool) -> &'static [ParamSpec] {
    if choppin {
        &SPECS
    } else {
        &SPECS[..BASE_PARAMS]
    }
}

pub(crate) const PEDAL_IDS: [ParamId; 3] =
    [ParamId::Sustain, ParamId::Sostenuto, ParamId::SoftPedal];
pub(crate) const SPECS: [ParamSpec; BASE_PARAMS + 2] = [
    spec(
        ParamId::MasterVolume,
        "Master",
        0.0,
        2.0,
        0.7,
        0.05,
        "",
        Live,
    ),
    spec(ParamId::Volume, "Volume", 0.0, 127.0, 100.0, 1.0, "", Live),
    spec(
        ParamId::Expression,
        "Expression",
        0.0,
        127.0,
        127.0,
        1.0,
        "",
        Live,
    ),
    spec(ParamId::Pan, "Pan", 0.0, 127.0, 64.0, 1.0, "", Live),
    spec(
        ParamId::Modulation,
        "Modulation",
        0.0,
        127.0,
        0.0,
        1.0,
        "",
        Live,
    ),
    spec(
        ParamId::ReverbSend,
        "Reverb",
        0.0,
        127.0,
        40.0,
        1.0,
        "",
        Live,
    ),
    spec(
        ParamId::ChorusSend,
        "Chorus",
        0.0,
        127.0,
        0.0,
        1.0,
        "",
        Live,
    ),
    spec(
        ParamId::Sustain,
        "Sustain",
        0.0,
        1.0,
        0.0,
        1.0 / 127.,
        "",
        Live,
    ),
    spec(
        ParamId::PitchBend,
        "Pitch bend",
        -1.0,
        1.0,
        0.0,
        0.01,
        "",
        Live,
    ),
    spec(
        ParamId::BendRange,
        "Bend range",
        0.0,
        24.0,
        2.0,
        1.0,
        " st",
        Live,
    ),
    spec(
        ParamId::FineTune,
        "Fine tune",
        -100.0,
        100.0,
        0.0,
        1.0,
        " ct",
        Live,
    ),
    spec(
        ParamId::CoarseTune,
        "Transpose",
        -12.0,
        12.0,
        0.0,
        1.0,
        " st",
        Live,
    ),
    spec(
        ParamId::Polyphony,
        "Polyphony",
        8.0,
        128.0,
        64.0,
        8.0,
        " voices",
        Restart,
    ),
    spec(
        ParamId::Effects,
        "Reverb + chorus",
        0.0,
        1.0,
        1.0,
        1.0,
        "",
        Restart,
    ),
    spec(ParamId::FilterEnabled, "Filter", 0., 1., 0., 1., "", Live),
    spec(ParamId::FilterMode, "Type", 0., 2., 0., 1., "", Live),
    spec(
        ParamId::Cutoff,
        "Frequency",
        20.,
        20_000.,
        12_000.,
        1.,
        " Hz",
        Live,
    ),
    spec(
        ParamId::Resonance,
        "Resonance",
        0.5,
        10.,
        0.7,
        0.1,
        " Q",
        Live,
    ),
    spec(ParamId::Sostenuto, "Sostenuto", 0., 1., 0., 1., "", Live),
    spec(
        ParamId::SoftPedal,
        "Una corda",
        0.,
        1.,
        0.,
        1. / 127.,
        "",
        Live,
    ),
];

pub(crate) fn spec_of(id: ParamId) -> &'static ParamSpec {
    SPECS
        .iter()
        .find(|spec| spec.id == id)
        .expect("every id has a spec")
}

/// Command sent to the synthesizer. `Midi` = (status, data1, data2) on the piano channel.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Control {
    Midi(u8, u8, u8),
    MasterVolume(f32),
}

const CC: u8 = 0xB0;

/// Messages that apply `value` to the synthesizer. Empty for `Restart` parameters.
pub(crate) fn controls(id: ParamId, value: f32) -> Vec<Control> {
    let cc = |controller: u8, data: f32| {
        Control::Midi(CC, controller, data.round().clamp(0.0, 127.0) as u8)
    };
    // RPN: select, write, and deselect (null RPN) so subsequent data entry messages do not alter it.
    let rpn = |lsb: u8, coarse: u8, fine: Option<u8>| {
        let mut messages = vec![
            cc(101, 0.0),
            cc(100, f32::from(lsb)),
            cc(6, f32::from(coarse)),
        ];
        messages.extend(fine.map(|fine| cc(38, f32::from(fine))));
        messages.extend([cc(101, 127.0), cc(100, 127.0)]);
        messages
    };
    match id {
        ParamId::MasterVolume => vec![Control::MasterVolume(value.max(0.0))],
        ParamId::Volume => vec![cc(7, value)],
        ParamId::Expression => vec![cc(11, value)],
        ParamId::Pan => vec![cc(10, value)],
        ParamId::Modulation => vec![cc(1, value)],
        ParamId::ReverbSend => vec![cc(91, value)],
        ParamId::ChorusSend => vec![cc(93, value)],
        ParamId::Sustain => vec![cc(64, value * 127.)],
        ParamId::Sostenuto => vec![cc(66, if value >= 0.5 { 127. } else { 0. })],
        ParamId::SoftPedal => vec![cc(67, value * 127.)],
        ParamId::PitchBend => {
            let scale = if value < 0. { 8192. } else { 8191. };
            let raw = (8192.0 + value.clamp(-1.0, 1.0) * scale).round() as u16;
            vec![Control::Midi(0xE0, (raw & 0x7F) as u8, (raw >> 7) as u8)]
        }
        ParamId::BendRange => rpn(0, value.round().clamp(0.0, 24.0) as u8, Some(0)),
        ParamId::FineTune => {
            let raw = (8192.0 + value.clamp(-100.0, 100.0) * 81.92)
                .round()
                .clamp(0.0, 16383.0) as u16;
            rpn(1, (raw >> 7) as u8, Some((raw & 0x7F) as u8))
        }
        ParamId::CoarseTune => rpn(2, (value.round().clamp(-12.0, 12.0) + 64.0) as u8, None),
        ParamId::Polyphony
        | ParamId::Effects
        | ParamId::FilterEnabled
        | ParamId::FilterMode
        | ParamId::Cutoff
        | ParamId::Resonance => Vec::new(),
    }
}

/// Current piano parameter values, indexed by `SPECS`.
#[derive(Debug, Clone)]
pub(crate) struct PianoParams {
    values: [f32; SPECS.len()],
}

impl PianoParams {
    pub fn new() -> Self {
        Self {
            values: SPECS.map(|spec| spec.default),
        }
    }

    fn index(id: ParamId) -> usize {
        SPECS
            .iter()
            .position(|spec| spec.id == id)
            .expect("every id has a spec")
    }

    pub fn get(&self, id: ParamId) -> f32 {
        self.values[Self::index(id)]
    }

    pub fn filter(&self) -> elevate::devices::filter::FilterSettings {
        use elevate::devices::filter::{FilterMode, FilterSettings};
        FilterSettings {
            enabled: self.get(ParamId::FilterEnabled) >= 0.5,
            mode: match self.get(ParamId::FilterMode) as u8 {
                1 => FilterMode::HighPass,
                2 => FilterMode::BandPass,
                _ => FilterMode::LowPass,
            },
            cutoff: self.get(ParamId::Cutoff),
            resonance: self.get(ParamId::Resonance),
        }
    }

    /// Stores the value clamped to its range and snapped to its step; returns the effective value.
    pub fn set(&mut self, id: ParamId, value: f32) -> f32 {
        let spec = spec_of(id);
        // Preserve all 14 bits received from the controller. Only UI gestures snap.
        let fixed = if id == ParamId::PitchBend {
            value.clamp(-1., 1.)
        } else {
            spec.from_fraction(spec.fraction(value))
        };
        self.values[Self::index(id)] = fixed;
        fixed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pedals_keep_their_continuous_cc_depth_and_old_automation_indices() {
        let mut p = PianoParams::new();
        for (idx, id, cc) in [
            (7, ParamId::Sustain, 64),
            (18, ParamId::Sostenuto, 66),
            (19, ParamId::SoftPedal, 67),
        ] {
            assert_eq!(SPECS[idx].id, id);
            for n in 0..=127u8 {
                let v = p.set(id, f32::from(n) / 127.);
                let expected = if cc == 66 {
                    if n >= 64 { 127 } else { 0 }
                } else {
                    n
                };
                assert_eq!(controls(id, v), vec![Control::Midi(0xb0, cc, expected)]);
            }
        }
    }

    #[test]
    fn pitch_bend_is_14_bit_centered_and_fine_tune_uses_rpn_one() {
        assert_eq!(
            controls(ParamId::PitchBend, 0.0),
            vec![Control::Midi(0xE0, 0, 64)]
        );
        assert_eq!(
            controls(ParamId::PitchBend, 1.0),
            vec![Control::Midi(0xE0, 127, 127)]
        );
        let mut params = PianoParams::new();
        for raw in [0, 1, 8191, 8192, 8193, 16382, 16383] {
            let bend = raw - 8192;
            let v = params.set(
                ParamId::PitchBend,
                bend as f32 / if bend < 0 { 8192. } else { 8191. },
            );
            assert_eq!(
                controls(ParamId::PitchBend, v),
                vec![Control::Midi(0xe0, (raw & 127) as u8, (raw >> 7) as u8)]
            );
        }
        let tune = controls(ParamId::FineTune, 0.0);
        assert_eq!(tune[1], Control::Midi(CC, 100, 1));
        assert_eq!(tune[2], Control::Midi(CC, 6, 64));
        assert_eq!(tune.last(), Some(&Control::Midi(CC, 100, 127)));
    }

    #[test]
    fn values_snap_to_their_step_and_restart_params_send_no_midi() {
        let mut params = PianoParams::new();
        assert_eq!(params.set(ParamId::Polyphony, 70.0), 72.0);
        assert_eq!(params.set(ParamId::Pan, 500.0), 127.0);
        assert!(controls(ParamId::Polyphony, 72.0).is_empty());
        assert_eq!(params.get(ParamId::Effects), 1.0);
    }
}
