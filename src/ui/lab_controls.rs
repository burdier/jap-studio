//! Shared patch editing actions for Jap and the plugin editor.
use super::DawApp;
use elevate::devices::{lab440, synth::SynthEngineKind};
#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub(in crate::ui) enum LabTab {
    #[default]
    Panel,
    Circuit,
    Cables,
    Matrix,
    Lfo,
    Variation,
    Bank,
    Fx,
}
pub(in crate::ui) struct LabColor {
    pub dry: [f32; lab440::COUNT],
    pub index: usize,
    pub depth: f32,
    pub bypass: bool,
}
impl DawApp {
    pub(in crate::ui) fn set_lab_variation(&mut self, independent: bool, stable: bool) {
        let mut next = self.synth.params.lab;
        if stable {
            lab440::variation::stable_sub(&mut next);
        } else {
            lab440::variation::switch(&mut next, independent);
        }
        self.apply_lab_controls(next);
        self.status_message = if stable {
            "Lab 440 · Pitch variation and start phase at zero · Drop and bend preserved"
        } else if independent {
            "Lab 440 · Independent voice controls"
        } else {
            "Lab 440 · Vintage linked · Split restores your individual settings"
        }
        .into();
    }

    /// Compare only the character strip. Preserve user cabling, filter
    /// settings, envelope and the MIDI playing through the instrument.
    pub(in crate::ui) fn compare_lab_character(&mut self) {
        if self.synth.params.engine != SynthEngineKind::Lab440 {
            return;
        }
        let start = lab440::offset(lab440::SAW);
        let mut next = self.synth.params.lab;
        let mode = lab440::offset(lab440::variation::MODE);
        if let Some((previous, old_mode)) = self.synth_ui.lab_compare.take() {
            next[mode] = old_mode;
            next[start..=lab440::offset(lab440::HQ)].copy_from_slice(&previous);
            self.apply_lab_controls(next);
            self.status_message = "Lab 440 · Character restored".into();
        } else {
            let previous = (std::array::from_fn(|i| next[start + i]), next[mode]);
            next[mode] = 0.;
            next[start..=lab440::offset(lab440::HQ)].fill(0.);
            self.apply_lab_controls(next);
            self.synth_ui.lab_compare = Some(previous);
            self.status_message =
                "Lab 440 · Character bypassed · Play a new note to compare".into();
        }
    }

    pub(in crate::ui) fn compare_lfo_components(&mut self) {
        use lab440::lfo;
        let Some(trim) = self.synth_ui.lfo_compare.take() else {
            let original = lab440::LabPatch::from_params(&self.synth.params).lfo_trim;
            for (i, v) in lfo::NEUTRAL.into_iter().enumerate() {
                self.set_synth_voice_param(lfo::R + i as u16, v);
            }
            self.synth_ui.lfo_compare = Some(original);
            return;
        };
        for (i, v) in trim.into_iter().enumerate() {
            self.set_synth_voice_param(lfo::R + i as u16, v);
        }
    }
    pub(in crate::ui) fn install_lab_graph(&mut self, graph: lab440::graph::Graph) {
        let mut next = self.synth.params.lab;
        lab440::matrix::store_graph(&mut next, graph);
        self.synth_ui.lab_color = None;
        self.apply_lab_controls(next);
    }

    fn apply_lab_controls(&mut self, next: [f32; lab440::COUNT]) {
        if self.synth.params.engine != SynthEngineKind::Lab440 {
            return;
        }
        for id in (lab440::FIRST..=lab440::LAST).chain(lab440::FIRST_LEVEL..=lab440::PARAM_END) {
            let value = next[lab440::offset(id)];
            if self.synth.params.get_param(id) == value {
                continue;
            }
            self.set_synth_voice_param(id, value);
        }
    }

    pub(in crate::ui) fn audition_lab_color(&mut self, index: usize, depth: f32, bypass: bool) {
        let Some(color) = lab440::matrix::COLORS.get(index) else {
            return;
        };
        let mut base = self.synth.params.clone();
        if let Some(state) = &self.synth_ui.lab_color {
            base.lab = state.dry;
        }
        let depth = depth.clamp(0., 1.);
        match color.apply(&base, if bypass { 0. } else { depth }) {
            Ok(settings) => {
                self.apply_lab_controls(settings);
                self.synth_ui.lab_patchbay = Default::default();
                self.synth_ui.lab_color = Some(LabColor {
                    dry: base.lab,
                    index,
                    depth,
                    bypass,
                });
                self.status_message = format!(
                    "Lab 440 · {} · {}",
                    color.name,
                    if bypass { "Original" } else { color.hint }
                );
            }
            Err(reason) => self.status_message = format!("Matrix · {reason}"),
        }
    }
}

use elevate::devices::synth::param;
pub(in crate::ui) fn format_synth_param_value(param_id: u16, value: f32) -> String {
    match param_id {
        lab440::DELAY_MIX..=lab440::SINE_BLEND => lab440::fx::readout(param_id, value),
        lab440::lfo::R..=lab440::lfo::EDGE => lab440::lfo::readout(param_id, value),
        lab440::LFO_RATE => format!("{:.2} Hz", 0.05 * 800_f32.powf(value)),
        lab440::FM_DEPTH => format!("{:.2} st", 24. * value),
        lab440::BEND_RANGE => format!("±{} st", 1 + (value * 95.).round() as usize),
        lab440::DETUNE => format!("{:.1} ct", value * 50.),
        lab440::UNISON => format!("{}×", 1 + (value * 3.).round() as usize),
        lab440::B_FILTER_MODEL | lab440::FILTER_MODEL => lab440::filter_name(value).into(),
        lab440::B_HQ | lab440::HQ | lab440::MPE => {
            if value >= 0.5 {
                "On".into()
            } else {
                "Off".into()
            }
        }
        lab440::SPEED => format!("{:.2} Hz", 0.12 + value * value * 1.88),
        lab440::variation::PITCH_SPREAD..=lab440::variation::LEVEL
        | lab440::SAW..=lab440::ENSEMBLE
        | lab440::FIRST_LEVEL..=lab440::LFO_SHAPE
        | lab440::B_RESONANCE
        | lab440::B_DRIVE
        | lab440::B_TRACK
        | lab440::MOD_SUSTAIN
        | lab440::NOISE_LEVEL..=lab440::BEND_RANGE => format!("{:.0}%", value * 100.),
        lab440::TUNE => format!("{:+.2} st", 24. * value - 12.),
        lab440::CUTOFF | lab440::B_CUTOFF => {
            format!("{:.0} Hz", 30. * (20000_f32 / 30.).powf(value))
        }
        lab440::SWEEP | lab440::B_SWEEP => format!("{:.2}", value * 16.),
        lab440::FTAU | lab440::B_FTAU => format!("{:.0} ms", 10. * 300_f32.powf(value)),
        lab440::ATTACK | lab440::MOD_ATTACK => format!("{:.0} ms", 2000_f32.powf(value)),
        lab440::DECAY | lab440::RELEASE | lab440::MOD_DECAY | lab440::MOD_RELEASE => {
            format!("{:.0} ms", 10. * 400_f32.powf(value))
        }
        lab440::SHAPE
        | lab440::THIRD_LEVEL
        | lab440::THIRD_SHAPE
        | lab440::FOURTH_LEVEL
        | lab440::FOURTH_SHAPE
        | lab440::SECOND_LEVEL
        | lab440::SECOND_SHAPE
        | lab440::RES_HIT => {
            format!("{:+.1}%", (2. * value - 1.) * 100.)
        }
        lab440::THIRD_INTERVAL | lab440::FOURTH_INTERVAL => format!("{:+.2} st", 48. * value - 24.),
        lab440::PITCH_DROP => format!("{:.1} st", 36. * value),
        lab440::DROP_TIME => format!("{:.1} ms", 5. * 50_f32.powf(value)),
        lab440::SECOND_INTERVAL => format!("+{:.0} st", (24. * value).round()),
        lab440::RES_TIME => format!("{:.1} ms", 3. * (250_f32 / 3.).powf(value)),
        lab440::FILTER_CAP | lab440::B_FILTER_CAP => format!("{:.2} nF", 5. + 10. * value),
        lab440::TEMPERATURE | lab440::B_TEMPERATURE => format!("{:.1} °C", 5. + 50. * value),
        lab440::SNAP => format!("{:.2} oct", 5. * value),
        lab440::SNAP_TAU => format!("{:.1} ms", 50_f32.powf(value)),
        lab440::RESISTANCE => format!("{:.2} kΩ", 150. + 20. * value),
        lab440::CAPACITANCE => format!("{:.2} nF", 8. + 4. * value),
        lab440::RAIL => format!("{:.2} V", 4.5 + value),
        param::OSC_A_SEMI | param::OSC_B_SEMI => format!("{:+.0} st", value.round()),
        param::OSC_B_FINE => format!("{:+.0} ct", value * 50.0),
        param::OSC_A_UNISON | param::OSC_B_UNISON => format!("{}x", value.round() as u8),
        other if other >= param::MATRIX_BASE && (other - param::MATRIX_BASE) % 3 == 2 => {
            format!("{:+.0}%", value * 100.0)
        }
        _ => format!("{:.0}%", value * 100.0),
    }
}
