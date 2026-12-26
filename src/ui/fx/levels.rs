//! Meter polling, one-shot output matching and explicit rack input trim.
use crate::audio::effects::levels::Level;
use crate::ui::DawApp;
use elevate::musical::{
    fx::{FxEdit, FxId, FxKind, FxNode, FxPlacement},
    track::{TrackDevice, TrackId},
};

// Use both channels together to preserve the stereo image. Limit *new*
// boosts by recent main-output peaks. A fixed gain cannot predict future peaks.
fn match_trim(current: i16, input: Level, output: Level, lufs: bool) -> Option<(i16, bool)> {
    let change = input.change(output, lufs)?;
    let recent = output.peak[0].max(output.peak[1]);
    let peak = if lufs {
        recent.max(output.window_peak)
    } else {
        recent
    };
    if !change.is_finite()
        || !peak.is_finite()
        || peak <= 0.
        || if lufs {
            output.lufs? < -80.
        } else {
            output.rms < 0.0001
        }
    {
        return None;
    }
    let wanted = (-10. * change).round() as i32;
    // Round down to a tenth and leave 0.1 dB of sample-peak margin.
    let room = (-200. * peak.log10() - 1.).floor().max(0.) as i32;
    let next = (i32::from(current) + wanted.min(room))
        .clamp(i32::from(FxNode::OUTPUT_MIN), i32::from(FxNode::OUTPUT_MAX)) as i16;
    Some((next, i32::from(next - current) != wanted))
}

impl DawApp {
    pub(in crate::ui) fn match_fx_level(
        &mut self,
        owner: TrackId,
        id: FxId,
        reset: bool,
    ) -> Result<(), String> {
        let missing = self.tr(if self.fx.match_lufs {
            "fx.lufs_wait"
        } else {
            "fx.match_wait"
        });
        let node = self
            .fx_chain(owner)
            .and_then(|c| c.find(id))
            .ok_or(missing)?;
        let current = node.output_db10;
        let (trim, limited) = if reset {
            (0, false)
        } else {
            let stage = self
                .fx
                .levels
                .get(&owner)
                .and_then(|bank| bank.devices.get(&id))
                .filter(|s| node.enabled && s.can_match())
                .ok_or(missing)?;
            let (i, o) = stage.read();
            match_trim(current, i, o, self.fx.match_lufs).ok_or(missing)?
        };
        let status = format!(
            "{} · {} {:+.1} dB{}",
            node.name,
            self.tr("fx.output_trim"),
            f32::from(trim) / 10.,
            if limited {
                self.tr("fx.match_limit")
            } else {
                ""
            }
        );
        if trim != current {
            self.edit_fx(owner, FxEdit::OutputTrim(id, trim))?;
            self.commit_history_now(self.tr("fx.output_trim"));
        }
        self.status_message = status;
        Ok(())
    }

    pub(in crate::ui) fn poll_fx_levels(&mut self) {
        let dt = self.fx.last_level_poll.elapsed().as_secs_f32();
        if dt < 0.03 {
            return;
        }
        self.fx.last_level_poll = std::time::Instant::now();
        let decay = 10_f32.powf(-dt * 1.2);
        use crate::ui::{detached::DetachedModuleKind, workspace_focus::BottomTab};
        let rack_visible = self.docked_tab() == Some(BottomTab::Fx)
            || self.is_module_detached(DetachedModuleKind::Fx);
        let owner = self.active_fx_track_id().filter(|_| rack_visible);
        let loudness = self.fx.match_lufs && (self.fx.show_levels || self.fx.ports.is_some());
        let components = &self.lua_components.instances;
        self.fx
            .comp_history
            .retain(|id, _| components.contains_key(id));
        for (id, bank) in &mut self.fx.levels {
            bank.enable_lufs(loudness && owner == Some(*id));
            bank.poll(decay);
            if owner != Some(*id) || self.fx.ports.is_some() || self.fx.rack_tree_mode {
                continue;
            }
            for (fx, stage) in &bank.devices {
                let Some(comp) = components.get(fx) else {
                    continue;
                };
                if comp.descriptor().id != "hay.fx.compressor"
                    || self.fx.collapsed_cards.contains(fx)
                {
                    continue;
                }
                let (input, output) = stage.read();
                self.fx.comp_history.entry(*fx).or_default().record(
                    self.fx.last_level_poll,
                    input.peak,
                    output.peak,
                    comp.gain_reduction_db(),
                );
            }
        }
    }

    pub(in crate::ui) fn reset_fx_levels(&mut self, owner: TrackId, device: Option<FxId>) {
        if let Some(bank) = self.fx.levels.get_mut(&owner) {
            if let Some(id) = device {
                if let Some(stage) = bank.devices.get_mut(&id) {
                    stage.reset();
                }
            } else {
                bank.reset();
            }
        }
    }

    pub(in crate::ui) fn trim_rack_input(&mut self, owner: TrackId) {
        let Some(chain) = self.fx_chain(owner) else {
            return;
        };
        let placement = chain
            .nodes()
            .first()
            .map_or(FxPlacement::Inside(None), |n| FxPlacement::Before(n.id));
        let label = self.tr("fx.input_trim");
        let node = FxNode::new(
            label,
            FxKind::Effect {
                plugin_id: TrackDevice::Hay {
                    catalog_id: "hay.utility".into(),
                },
                parameters: [(0, 10_f32.powf(-6.0 / 20.0))].into(),
            },
        );
        match self.edit_fx(owner, FxEdit::Insert(node, placement)) {
            Ok(()) => {
                self.fx.rack_container = None;
                self.commit_history_now(label);
            }
            Err(error) => self.status_message = error,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn rms_trim(current: i16, input: Level, output: Level) -> Option<(i16, bool)> {
        match_trim(current, input, output, false)
    }
    #[test]
    fn lufs_match_rejects_partial_windows_and_uses_the_full_window_peak() {
        let mut dry = signal(0.1, 0.2);
        let mut wet = dry;
        dry.lufs = Some(-21.);
        assert_eq!(match_trim(0, dry, wet, true), None);
        wet.lufs = Some(-24.2);
        assert_eq!(match_trim(0, dry, wet, true), Some((32, false)));
        wet.window_peak = 0.8;
        assert_eq!(match_trim(0, dry, wet, true), Some((18, true)));
        wet.lufs = Some(-17.);
        assert_eq!(match_trim(32, dry, wet, true), Some((-8, false)));
        wet.lufs = Some(f32::NEG_INFINITY);
        assert_eq!(match_trim(0, dry, wet, true), None);
    }
    fn signal(rms: f32, peak: f32) -> Level {
        Level {
            rms,
            peak: [peak, peak * 0.5],
            hold: [peak, peak],
            ..Level::default()
        }
    }
    #[test]
    fn output_trim_matches_gains_and_losses_relative_to_the_existing_setting() {
        let dry = signal(0.1, 0.3);
        assert_eq!(rms_trim(0, dry, signal(0.05, 0.15)), Some((60, false)));
        assert_eq!(rms_trim(0, dry, signal(0.2, 0.6)), Some((-60, false)));
        assert_eq!(rms_trim(60, dry, dry), Some((60, false)));
        assert_eq!(rms_trim(60, dry, signal(0.2, 0.6)), Some((0, false)));
    }
    #[test]
    fn output_trim_refuses_silence_and_faults_and_respects_headroom() {
        let dry = signal(0.1, 0.3);
        assert_eq!(rms_trim(0, dry, Level::default()), None);
        assert_eq!(rms_trim(0, Level::default(), dry), None);
        assert_eq!(rms_trim(0, dry, signal(f32::NAN, 0.3)), None);
        assert_eq!(rms_trim(0, dry, signal(0.03, 1.1)), Some((0, true)));
        assert_eq!(rms_trim(0, dry, signal(0.03, 0.8)), Some((18, true)));
        assert_eq!(rms_trim(0, dry, signal(0.001, 0.02)), Some((120, true)));
        assert_eq!(rms_trim(-230, dry, signal(0.4, 0.9)), Some((-240, true)));
    }
}
