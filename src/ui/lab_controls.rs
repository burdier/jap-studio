//! Shared patch editing actions for Jap and the plugin editor.
use super::DawApp;
use elevate::devices::{
    lab440::{self, lfo, offset, variation},
    synth::SynthEngineKind,
};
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
type Patch = [f32; lab440::COUNT];
const CHARACTER_LEN: usize = (lab440::SPEED - lab440::SAW + 1) as usize;

pub(in crate::ui) struct LabColor {
    dry: Patch,
    pub index: usize,
    pub depth: f32,
    pub bypass: bool,
}

/// The displayed patch goes to the live synth. Save, clone and track switches
/// use the base sound. Character and LFO can be auditioned over a Matrix color.
#[derive(Default)]
pub(in crate::ui) struct LabPreview {
    character: Option<([f32; CHARACTER_LEN], f32)>,
    lfo: Option<[f32; lfo::LEN]>,
    pub color: Option<LabColor>,
}

impl LabPreview {
    pub fn character_bypassed(&self) -> bool {
        self.character.is_some()
    }

    pub fn stock_lfo(&self) -> bool {
        self.lfo.is_some()
    }

    pub fn original(&self, mut live: Patch) -> Patch {
        if let Some(color) = &self.color {
            return color.dry;
        }
        if let Some((strip, mode)) = self.character {
            live[offset(lab440::SAW)..=offset(lab440::SPEED)].copy_from_slice(&strip);
            live[offset(variation::MODE)] = mode;
        }
        if let Some(trim) = self.lfo {
            live[offset(lfo::R)..=offset(lfo::EDGE)].copy_from_slice(&trim);
        }
        live
    }

    fn monitor(&self, mut lab: Patch) -> Patch {
        if self.character_bypassed() {
            lab[offset(lab440::SAW)..=offset(lab440::SPEED)].fill(0.);
            lab[offset(variation::MODE)] = 0.;
        }
        if self.stock_lfo() {
            lab[offset(lfo::R)..=offset(lfo::EDGE)].copy_from_slice(&lfo::NEUTRAL);
        }
        lab
    }

    fn toggle_character(&mut self, mut lab: Patch) -> Patch {
        let start = offset(lab440::SAW);
        let mode = offset(variation::MODE);
        if let Some((strip, original)) = self.character.take() {
            lab[start..=offset(lab440::SPEED)].copy_from_slice(&strip);
            lab[mode] = original;
        } else {
            self.character = Some((std::array::from_fn(|i| lab[start + i]), lab[mode]));
        }
        self.monitor(lab)
    }

    fn toggle_lfo(&mut self, mut lab: Patch) -> Patch {
        let start = offset(lfo::R);
        if let Some(trim) = self.lfo.take() {
            lab[start..=offset(lfo::EDGE)].copy_from_slice(&trim);
        } else {
            self.lfo = Some(std::array::from_fn(|i| lab[start + i]));
        }
        self.monitor(lab)
    }

    /// A manual Lab edit keeps the current Matrix sound. Restore a compared
    /// strip before editing one of its knobs so its neighbours aren't zeroed.
    fn before_edit(&mut self, id: u16, live: &Patch) -> Option<Patch> {
        if !matches!(id, lab440::FIRST..=lab440::LAST | lab440::FIRST_LEVEL..=lab440::PARAM_END) {
            return None;
        }
        self.color = None;
        if self.character_bypassed()
            && matches!(id, lab440::SAW..=lab440::SPEED | variation::PITCH_SPREAD..=variation::MODE)
        {
            return Some(self.toggle_character(*live));
        }
        if self.stock_lfo() && (lfo::R..=lfo::EDGE).contains(&id) {
            return Some(self.toggle_lfo(*live));
        }
        None
    }
}

impl DawApp {
    pub(in crate::ui) fn set_lab_variation(&mut self, independent: bool, stable: bool) {
        self.prepare_lab_edit(variation::MODE);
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
        let next = self
            .synth_ui
            .lab_preview
            .toggle_character(self.synth.params.lab);
        self.apply_lab_controls(next);
        self.status_message = if self.synth_ui.lab_preview.character_bypassed() {
            "Lab 440 · Character bypassed · Play a new note to compare"
        } else {
            "Lab 440 · Character restored"
        }
        .into();
    }

    pub(in crate::ui) fn compare_lfo_components(&mut self) {
        if self.synth.params.engine != SynthEngineKind::Lab440 {
            return;
        }
        let next = self.synth_ui.lab_preview.toggle_lfo(self.synth.params.lab);
        self.apply_lab_controls(next);
    }

    pub(in crate::ui) fn prepare_lab_edit(&mut self, id: u16) {
        if let Some(next) = self
            .synth_ui
            .lab_preview
            .before_edit(id, &self.synth.params.lab)
        {
            self.apply_lab_controls(next);
        }
    }

    pub(in crate::ui) fn cancel_lab_preview(&mut self) {
        let preview = &self.synth_ui.lab_preview;
        if preview.color.is_some() || preview.character_bypassed() || preview.stock_lfo() {
            let base = preview.original(self.synth.params.lab);
            self.synth_ui.lab_preview = Default::default();
            self.apply_lab_controls(base);
        }
    }

    pub(in crate::ui) fn install_lab_graph(&mut self, graph: lab440::graph::Graph) {
        let mut next = self.synth.params.lab;
        lab440::matrix::store_graph(&mut next, graph);
        self.synth_ui.lab_preview.color = None;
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
            self.write_synth_voice_param(id, value);
        }
    }

    pub(in crate::ui) fn audition_lab_color(&mut self, index: usize, depth: f32, bypass: bool) {
        let Some(color) = lab440::matrix::COLORS.get(index) else {
            return;
        };
        let mut base = self.synth.params.clone();
        base.lab = self.synth_ui.lab_preview.original(base.lab);
        let depth = depth.clamp(0., 1.);
        match color.apply(&base, if bypass { 0. } else { depth }) {
            Ok(settings) => {
                self.apply_lab_controls(self.synth_ui.lab_preview.monitor(settings));
                self.synth_ui.lab_patchbay = Default::default();
                self.synth_ui.lab_preview.color = Some(LabColor {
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

#[cfg(test)]
mod preview_tests {
    use super::*;

    #[test]
    fn lab440_comparisons_preserve_filter_quality_and_unrelated_edits() {
        let mut patch = lab440::preset(lab440::MEDIANOCHE);
        patch.set_param(lab440::HQ, 1.);
        patch.set_param(lab440::B_HQ, 1.);
        patch.set_param(variation::MODE, 1.);
        patch.set_param(lfo::R, 0.37);
        let mut preview = LabPreview::default();
        let mut live = preview.toggle_character(patch.lab);
        live = preview.toggle_lfo(live);
        assert_eq!(live[offset(lab440::HQ)], 1.);
        assert_eq!(live[offset(lab440::B_HQ)], 1.);
        assert_eq!(live[offset(lab440::VINTAGE)], 0.);
        assert_eq!(live[offset(lfo::R)], lfo::NEUTRAL[0]);
        assert_eq!(preview.original(live), patch.lab);

        assert!(preview.before_edit(lab440::HQ, &live).is_none());
        live[offset(lab440::HQ)] = 0.;
        patch.set_param(lab440::HQ, 0.);
        let mut edited = preview.before_edit(lab440::PUSH, &live).unwrap();
        edited[offset(lab440::PUSH)] = 0.29;
        patch.set_param(lab440::PUSH, 0.29);
        assert!(preview.stock_lfo());
        assert_eq!(preview.original(edited), patch.lab);
        assert_eq!(preview.toggle_lfo(edited), patch.lab);
    }

    #[test]
    fn lab440_matrix_keep_commits_the_color_without_baking_in_compare() {
        let mut patch = lab440::preset(0);
        patch.set_param(lab440::SAW, 0.72);
        patch.set_param(lfo::C, 0.82);
        let colored = lab440::matrix::COLORS[0].apply(&patch, 0.7).unwrap();
        assert_ne!(colored, patch.lab);
        let mut preview = LabPreview::default();
        let bypassed = preview.toggle_character(patch.lab);
        let _ = preview.toggle_lfo(bypassed);
        let live = preview.monitor(colored);
        preview.color = Some(LabColor {
            dry: patch.lab,
            index: 0,
            depth: 0.7,
            bypass: false,
        });
        for id in [param::GLIDE, param::TOUCH, param::GAIN] {
            assert!(preview.before_edit(id, &live).is_none());
            assert_eq!(preview.original(live), patch.lab);
        }
        preview.color = None;
        assert_eq!(preview.original(live), colored);
        let partial = preview.toggle_character(live);
        assert_eq!(preview.toggle_lfo(partial), colored);
    }
}
