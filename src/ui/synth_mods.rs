//! Vital-style modulation mapping and interactive graph drag math for Hay Synth.
use super::{DawApp, DesignSystem, components::knob::ModKnobArc};
use elevate::devices::synth::{MATRIX_SLOTS, ModSlot, ModSource, ModTarget, param};
use gpui::{
    Context, FontWeight, IntoElement, Pixels, Point, Render, Window, div, prelude::*, px, rgb,
};

#[derive(Clone)]
pub(in crate::ui) struct SynthModDrag {
    pub source: ModSource,
    pub label: &'static str,
    pub color: u32,
    pub bg: u32,
}

impl Render for SynthModDrag {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .px_2()
            .py(px(3.))
            .rounded(px(4.))
            .bg(rgb(self.bg))
            .border_1()
            .border_color(rgb(self.color))
            .text_size(px(10.))
            .font_weight(FontWeight::BOLD)
            .text_color(rgb(self.color))
            .child(format!("↗ {} · Drop on control", self.label))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::ui) enum EnvDragZone {
    Attack,
    DecaySustain,
    Release,
}

#[derive(Clone, Copy)]
pub(in crate::ui) enum SynthCanvasDrag {
    Env {
        env: usize,
        zone: EnvDragZone,
        origin_x: Pixels,
        origin_y: Pixels,
        start_a: f32,
        start_d: f32,
        start_s: f32,
        start_r: f32,
    },
    /// The shared curve surface dispatches moves and owns its pointer session.
    Filter,
    LfoDraw {
        index: usize,
        bounds: gpui::Bounds<Pixels>,
        stepped: bool,
        previous: Option<(usize, f32)>,
    },
    Rail {
        axis: super::components::fader::Rail,
        bounds: gpui::Bounds<Pixels>,
        param_id: u16,
        origin: Point<Pixels>,
        start: f32,
    },
    ModDepth {
        slot: usize,
        origin_y: Pixels,
        start_amount: f32,
    },
}

#[derive(Clone, Copy)]
pub(in crate::ui) struct KnobModMenu {
    pub param_id: u16,
    pub label: &'static str,
    pub default_val: f32,
}

pub(in crate::ui) const MOD_PALETTE_SOURCES: [ModSource; 9] = [
    ModSource::Env1,
    ModSource::Env2,
    ModSource::Env3,
    ModSource::Lfo1,
    ModSource::Lfo2,
    ModSource::Velocity,
    ModSource::Keytrack,
    ModSource::ModWheel,
    ModSource::Random,
];

pub(in crate::ui) const MACRO_MOD_SOURCES: [ModSource; 5] = [
    ModSource::Tone,
    ModSource::Shape,
    ModSource::Body,
    ModSource::Motion,
    ModSource::Distance,
];

pub(in crate::ui) fn param_mod_target(param_id: u16) -> Option<ModTarget> {
    match param_id {
        param::SHAPE => Some(ModTarget::OscAPos),
        param::OSC_A_WARP => Some(ModTarget::OscAWarp),
        param::OSC_A_SEMI => Some(ModTarget::OscAPitch),
        param::OSC_A_DETUNE => Some(ModTarget::OscADetune),
        param::OSC_A_LEVEL => Some(ModTarget::OscALevel),
        param::OSC_B_POS => Some(ModTarget::OscBPos),
        param::OSC_B_SEMI | param::OSC_B_FINE => Some(ModTarget::OscBPitch),
        param::OSC_B_LEVEL => Some(ModTarget::OscBLevel),
        param::SUB_LEVEL => Some(ModTarget::SubLevel),
        param::NOISE_LEVEL => Some(ModTarget::NoiseLevel),
        param::TONE => Some(ModTarget::FilterCutoff),
        param::FILTER_RES => Some(ModTarget::FilterRes),
        param::FILTER_DRIVE => Some(ModTarget::FilterDrive),
        param::CHORUS_MIX => Some(ModTarget::ChorusMix),
        param::DIST_DRIVE => Some(ModTarget::DistDrive),
        param::DISTANCE => Some(ModTarget::Distance),
        param::LFO1_RATE => Some(ModTarget::Lfo1Rate),
        param::LFO2_RATE => Some(ModTarget::Lfo2Rate),
        param::GAIN => Some(ModTarget::OutGain),
        _ => None,
    }
}

pub(in crate::ui) fn mod_source_short(source: ModSource) -> &'static str {
    match source {
        ModSource::None => "—",
        ModSource::Env1 => "E1",
        ModSource::Env2 => "E2",
        ModSource::Env3 => "E3",
        ModSource::Lfo1 => "L1",
        ModSource::Lfo2 => "L2",
        ModSource::Velocity => "VEL",
        ModSource::Keytrack => "KEY",
        ModSource::ModWheel => "MOD",
        ModSource::Random => "RND",
        ModSource::Distance => "DST",
        ModSource::Tone => "TON",
        ModSource::Shape => "SHP",
        ModSource::Body => "BDY",
        ModSource::Motion => "MOT",
    }
}

pub(in crate::ui) fn mod_source_color(source: ModSource, ds: &DesignSystem) -> u32 {
    match source {
        ModSource::Env1 | ModSource::Env2 | ModSource::Env3 => 0x22c55e,
        ModSource::Lfo1 | ModSource::Lfo2 => ds.cyan,
        ModSource::Velocity | ModSource::Keytrack | ModSource::ModWheel | ModSource::Random => {
            0xa78bfa
        }
        ModSource::Distance
        | ModSource::Tone
        | ModSource::Shape
        | ModSource::Body
        | ModSource::Motion => ds.accent,
        ModSource::None => ds.muted,
    }
}

pub(in crate::ui) fn source_route_count(matrix: &[ModSlot], source: ModSource) -> usize {
    matrix
        .iter()
        .filter(|s| s.source == source && s.target != ModTarget::None && s.amount.abs() > 0.005)
        .count()
}

pub(in crate::ui) fn slots_for_param(matrix: &[ModSlot], param_id: u16) -> Vec<(usize, ModSlot)> {
    let Some(target) = param_mod_target(param_id) else {
        return Vec::new();
    };
    matrix
        .iter()
        .copied()
        .enumerate()
        .filter(|(_, s)| s.source != ModSource::None && s.target == target)
        .collect()
}

pub(in crate::ui) fn mod_arcs_for_param(
    matrix: &[ModSlot],
    param_id: u16,
    base_frac: f32,
    ds: &DesignSystem,
) -> Vec<ModKnobArc> {
    let base = base_frac.clamp(0.0, 1.0);
    slots_for_param(matrix, param_id)
        .into_iter()
        .filter(|(_, s)| s.amount.abs() > 0.005)
        .map(|(_, slot)| ModKnobArc {
            start_fraction: base,
            end_fraction: (base + slot.amount).clamp(0.0, 1.0),
            color: mod_source_color(slot.source, ds),
        })
        .collect()
}

impl DawApp {
    pub(in crate::ui) fn assign_mod_source(
        &mut self,
        source: ModSource,
        param_id: u16,
        default_amt: f32,
    ) -> Option<usize> {
        if source == ModSource::None {
            return None;
        }
        let Some(target) = param_mod_target(param_id) else {
            self.status_message = "This control has no modulation target".into();
            return None;
        };
        let matrix = &self.synth.params.voice.matrix;
        if let Some(existing) = matrix
            .iter()
            .position(|s| s.source == source && s.target == target)
        {
            if matrix[existing].amount.abs() < 0.01 {
                self.set_synth_voice_param(param::matrix_amount(existing), default_amt);
            }
            self.status_message = format!(
                "Mod #{} · {} → {} ({:+.0}%)",
                existing + 1,
                source.label(),
                target.label(),
                self.synth.params.voice.matrix[existing].amount * 100.0
            );
            return Some(existing);
        }
        let Some(empty) = matrix.iter().position(|s| {
            s.source == ModSource::None || s.target == ModTarget::None || s.amount.abs() < 1e-4
        }) else {
            self.status_message = "Mod Matrix full (12/12) · remove a route first".into();
            return None;
        };
        self.set_synth_voice_param(param::matrix_source(empty), source as u8 as f32);
        self.set_synth_voice_param(param::matrix_target(empty), target as u8 as f32);
        self.set_synth_voice_param(param::matrix_amount(empty), default_amt);
        self.status_message = format!(
            "Mapped #{} · {} → {} ({:+.0}%)",
            empty + 1,
            source.label(),
            target.label(),
            default_amt * 100.0
        );
        Some(empty)
    }

    pub(in crate::ui) fn step_mod_slot_amount(&mut self, slot: usize, delta: f32) {
        if slot >= MATRIX_SLOTS {
            return;
        }
        let next = (self.synth.params.voice.matrix[slot].amount + delta).clamp(-1.0, 1.0);
        self.set_synth_voice_param(param::matrix_amount(slot), next);
        let entry = self.synth.params.voice.matrix[slot];
        self.status_message = format!(
            "Mod #{} · {} → {} ({:+.0}%)",
            slot + 1,
            entry.source.label(),
            entry.target.label(),
            entry.amount * 100.0
        );
    }

    pub(in crate::ui) fn invert_mod_slot(&mut self, slot: usize) {
        if slot >= MATRIX_SLOTS {
            return;
        }
        let flipped = -self.synth.params.voice.matrix[slot].amount;
        self.set_synth_voice_param(param::matrix_amount(slot), flipped);
        let entry = self.synth.params.voice.matrix[slot];
        self.status_message = format!(
            "Inverted Mod #{} · {} → {} ({:+.0}%)",
            slot + 1,
            entry.source.label(),
            entry.target.label(),
            entry.amount * 100.0
        );
    }

    pub(in crate::ui) fn start_lfo_preview(&mut self, now: std::time::Instant) {
        let voice = &self.synth.params.voice;
        for (epoch, retrigger) in self
            .synth_ui
            .lfo_epoch
            .iter_mut()
            .zip([voice.lfo1_retrigger, voice.lfo2_retrigger])
        {
            if epoch.is_none() || retrigger {
                *epoch = Some(now);
            }
        }
    }

    pub(in crate::ui) fn apply_synth_canvas_drag(
        &mut self,
        drag: SynthCanvasDrag,
        position: Point<Pixels>,
        fine: bool,
    ) {
        let scale = if fine { 600.0 } else { 150.0 };
        match drag {
            SynthCanvasDrag::Env {
                env,
                zone,
                origin_x,
                origin_y,
                start_a,
                start_d,
                start_s,
                start_r,
            } => {
                let dx = f32::from(position.x - origin_x) / scale;
                let dy = f32::from(origin_y - position.y) / scale;
                if env == 2 {
                    let dec = (start_d + dx).clamp(0.0, 1.0);
                    self.set_synth_voice_param(param::ENV3_DECAY, dec);
                    self.status_message = format!("ENV 3 · Punch Decay {:.0}%", dec * 100.0);
                    return;
                }
                let (atk_id, dec_id, sus_id, rel_id) = if env == 0 {
                    (
                        param::ENV1_ATTACK,
                        param::ENV1_DECAY,
                        param::ENV1_SUSTAIN,
                        param::ENV1_RELEASE,
                    )
                } else {
                    (
                        param::ENV2_ATTACK,
                        param::ENV2_DECAY,
                        param::ENV2_SUSTAIN,
                        param::ENV2_RELEASE,
                    )
                };
                match zone {
                    EnvDragZone::Attack => {
                        let a = (start_a + dx).clamp(0.0, 1.0);
                        self.set_synth_voice_param(atk_id, a);
                        self.status_message = format!("ENV {} · Attack {:.0}%", env + 1, a * 100.0);
                    }
                    EnvDragZone::DecaySustain => {
                        let d = (start_d + dx).clamp(0.0, 1.0);
                        let s = (start_s + dy).clamp(0.0, 1.0);
                        self.set_synth_voice_param(dec_id, d);
                        self.set_synth_voice_param(sus_id, s);
                        self.status_message = format!(
                            "ENV {} · Decay {:.0}% · Sustain {:.0}%",
                            env + 1,
                            d * 100.0,
                            s * 100.0
                        );
                    }
                    EnvDragZone::Release => {
                        // Longer releases start further left on the graph.
                        let r = (start_r - dx).clamp(0.0, 1.0);
                        self.set_synth_voice_param(rel_id, r);
                        self.status_message =
                            format!("ENV {} · Release {:.0}%", env + 1, r * 100.0);
                    }
                }
            }
            SynthCanvasDrag::Filter => {}
            SynthCanvasDrag::LfoDraw {
                index,
                bounds,
                stepped,
                previous,
            } => {
                use elevate::devices::synth::LFO_POINTS;
                let x = (f32::from(position.x - bounds.left())
                    / f32::from(bounds.size.width).max(1.))
                .clamp(0., 1.)
                    * LFO_POINTS as f32;
                let y = (1.
                    - 2. * f32::from(position.y - bounds.top())
                        / f32::from(bounds.size.height).max(1.))
                .clamp(-1., 1.);
                let col = if stepped {
                    (x as usize).min(LFO_POINTS - 1)
                } else {
                    x.round() as usize
                };
                let (last, level) = previous.unwrap_or((col, y));
                let distance = last.abs_diff(col);
                // Fill skipped columns on fast strokes, including the shared loop endpoint.
                for n in 1..=distance.max(1) {
                    let i = if distance == 0 {
                        col
                    } else if col > last {
                        last + n
                    } else {
                        last - n
                    };
                    let value = if n >= distance {
                        y
                    } else {
                        level + (y - level) * n as f32 / distance as f32
                    };
                    let id = param::LFO_POINTS_BASE + (index * LFO_POINTS + i % LFO_POINTS) as u16;
                    if self.synth.params.get_param(id) != value {
                        self.set_synth_voice_param(id, value);
                    }
                }
                self.synth_ui.canvas_drag = Some(SynthCanvasDrag::LfoDraw {
                    index,
                    bounds,
                    stepped,
                    previous: Some((col, y)),
                });
            }
            SynthCanvasDrag::Rail {
                axis,
                bounds,
                param_id,
                origin,
                start,
            } => {
                let next = if fine {
                    let delta = match axis {
                        super::components::fader::Rail::Horizontal => position.x - origin.x,
                        super::components::fader::Rail::Vertical => origin.y - position.y,
                    };
                    (start + f32::from(delta) / (axis.travel(bounds) * 10.)).clamp(0., 1.)
                } else {
                    axis.pick(bounds, position)
                };
                self.set_synth_voice_param(param_id, next);
            }
            SynthCanvasDrag::ModDepth {
                slot,
                origin_y,
                start_amount,
            } => {
                let dy = f32::from(origin_y - position.y) / scale * 2.0;
                let next = (start_amount + dy).clamp(-1.0, 1.0);
                self.set_synth_voice_param(param::matrix_amount(slot), next);
                let entry = self.synth.params.voice.matrix[slot];
                self.status_message = format!(
                    "Mod #{} · {} → {} ({:+.0}%)",
                    slot + 1,
                    entry.source.label(),
                    entry.target.label(),
                    next * 100.0
                );
            }
        }
    }

    pub(in crate::ui) fn apply_matrix_preset(&mut self, id: &str) {
        let Some(preset) = super::synth_matrix_presets::MATRIX_PRESETS
            .iter()
            .find(|p| p.id == id)
        else {
            return;
        };
        for i in 0..MATRIX_SLOTS {
            let s = preset.slots.get(i).copied().unwrap_or_default();
            self.set_synth_voice_param(param::matrix_source(i), s.source as u8 as f32);
            self.set_synth_voice_param(param::matrix_target(i), s.target as u8 as f32);
            self.set_synth_voice_param(param::matrix_amount(i), s.amount);
        }
        let routes_only = self.synth_ui.matrix_routes_only;
        if !routes_only {
            for &(pid, val) in preset.mod_shape {
                self.set_synth_voice_param(pid, val);
            }
        }
        self.synth_ui.active_matrix_preset = Some(preset.id);
        let mode_tag = if routes_only {
            "routes only"
        } else {
            "routes + mod shape"
        };
        self.status_message = format!(
            "Matrix · \"{}\" applied ({} · {mode_tag})",
            preset.name,
            preset.slots.len()
        );
    }

    pub(in crate::ui) fn clear_all_matrix_slots(&mut self) {
        for i in 0..MATRIX_SLOTS {
            self.set_synth_voice_param(param::matrix_source(i), 0.0);
            self.set_synth_voice_param(param::matrix_target(i), 0.0);
            self.set_synth_voice_param(param::matrix_amount(i), 0.0);
        }
        self.synth_ui.active_matrix_preset = None;
        self.status_message = "Matrix · All 12 slots cleared".into();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::DesignSystem;

    #[test]
    fn param_mod_target_covers_vital_voice_controls() {
        assert_eq!(param_mod_target(param::TONE), Some(ModTarget::FilterCutoff));
        assert_eq!(param_mod_target(param::SHAPE), Some(ModTarget::OscAPos));
        assert_eq!(
            param_mod_target(param::OSC_A_WARP),
            Some(ModTarget::OscAWarp)
        );
        assert_eq!(
            param_mod_target(param::LFO1_RATE),
            Some(ModTarget::Lfo1Rate)
        );
        assert_eq!(param_mod_target(param::ENGINE), None);
    }

    #[test]
    fn mod_arcs_clamp_within_knob_track_range() {
        let mut matrix = [ModSlot::default(); MATRIX_SLOTS];
        matrix[0] = ModSlot {
            source: ModSource::Env2,
            target: ModTarget::FilterCutoff,
            amount: 0.70,
        };
        matrix[1] = ModSlot {
            source: ModSource::Lfo1,
            target: ModTarget::FilterCutoff,
            amount: -0.90,
        };
        let ds = DesignSystem::from_profile("");
        let arcs = mod_arcs_for_param(&matrix, param::TONE, 0.5, &ds);
        assert_eq!(arcs.len(), 2);
        assert!((arcs[0].end_fraction - 1.0).abs() < 1e-6);
        assert!((arcs[1].end_fraction - 0.0).abs() < 1e-6);
    }
}
