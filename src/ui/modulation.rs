//! LFO modulation controller (lock-free routes to Play, Export, and Loro)
//! plus visual state for the Ableton Live-style Hay LFO device.
use super::DawApp;
use elevate::musical::{
    fx::FxId,
    midi_map::MidiBindTarget,
    modulation::{LfoDivision, LfoPolarity, LfoRate, LfoShape, ModSourceId},
    track::TrackId,
    track_automation::{AutomationParam, TrackAutomation},
};

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub(in crate::ui) enum ModulatorTab {
    #[default]
    Lfo,
    Env,
}

#[derive(Default)]
pub(in crate::ui) struct LfoUiState {
    /// Visual Hay LFO / Env Follower modulator panel expanded in the Track FX column.
    pub open: bool,
    /// Active modulator view when `open` is true (`Lfo` or `Env`).
    pub tab: ModulatorTab,
    /// Currently selected LFO for editing in the visual panel.
    pub selected_lfo: Option<ModSourceId>,
    /// Armed Ableton-style `Map` mode: next click on Vol/Pan/Send/FX links to this modulator.
    pub mapping_lfo: Option<ModSourceId>,
    /// Expanded multi-destination view (`≡` Multimap).
    pub multimap_open: bool,
}

impl DawApp {
    /// Compiles the effective `TrackAutomation` for `track_id` including its active LFO routes.
    pub(in crate::ui) fn compiled_track_automation(&self, track_id: TrackId) -> TrackAutomation {
        let mut auto = self.timeline.automation.track_or_default(track_id);
        auto.modulation = self.timeline.modulation.compile_for_track(track_id);
        auto
    }

    pub(in crate::ui) fn track_lfo_count(&self, track_id: TrackId) -> usize {
        self.timeline.modulation.track_route_count(track_id)
    }

    pub(in crate::ui) fn publish_all_modulation(&mut self) {
        self.publish_all_automation();
    }

    pub(in crate::ui) fn lfo_map_armed(&self) -> bool {
        self.lfo_ui.mapping_lfo.is_some()
    }

    /// Opens the visual Hay LFO panel in Track FX; optionally creates an LFO if none exists.
    pub(in crate::ui) fn open_lfo_panel(&mut self, ensure_one: bool) {
        self.show_fx();
        self.lfo_ui.open = true;
        self.lfo_ui.tab = ModulatorTab::Lfo;
        // Prefer an LFO already modulating the selected track if one exists.
        if let Some(track) = self.tracks.get(self.cursor_row)
            && let Some(route) =
                self.timeline.modulation.routes.iter().find(|r| {
                    r.track == track.id && self.timeline.modulation.lfo(r.source).is_some()
                })
        {
            self.lfo_ui.selected_lfo = Some(route.source);
        }
        if self.active_lfo_id().is_none() && ensure_one {
            let _ = self.create_new_lfo();
        }
    }

    pub(in crate::ui) fn toggle_lfo_panel(&mut self) {
        if self.lfo_ui.open && !self.env_tab_active() {
            self.close_lfo_panel();
        } else {
            self.open_lfo_panel(true);
        }
    }

    pub(in crate::ui) fn close_lfo_panel(&mut self) {
        self.lfo_ui.open = false;
        self.lfo_ui.mapping_lfo = None;
    }

    pub(in crate::ui) fn cancel_lfo_map(&mut self) -> bool {
        if self.lfo_ui.mapping_lfo.take().is_some() {
            self.status_message = self.tr("lfo.status.map_cancelled").to_string();
            true
        } else {
            false
        }
    }

    pub(in crate::ui) fn active_lfo_id(&self) -> Option<ModSourceId> {
        if let Some(id) = self.lfo_ui.selected_lfo
            && self.timeline.modulation.lfo(id).is_some()
        {
            return Some(id);
        }
        if let Some(track) = self.tracks.get(self.cursor_row)
            && let Some(route) = self
                .timeline
                .modulation
                .routes
                .iter()
                .find(|r| r.track == track.id)
            && self.timeline.modulation.lfo(route.source).is_some()
        {
            return Some(route.source);
        }
        self.timeline.modulation.lfos.last().map(|l| l.id)
    }

    pub(in crate::ui) fn create_new_lfo(&mut self) -> Option<ModSourceId> {
        match self.timeline.modulation.add_lfo(
            None,
            LfoShape::Sine,
            LfoRate::Sync(LfoDivision::Quarter),
        ) {
            Ok(id) => {
                self.lfo_ui.open = true;
                self.lfo_ui.selected_lfo = Some(id);
                self.lfo_ui.mapping_lfo = None;
                self.status_message =
                    self.tr_fmt("lfo.status.created", &[("id", &id.0.to_string())]);
                Some(id)
            }
            Err(err) => {
                self.status_message = err;
                None
            }
        }
    }

    pub(in crate::ui) fn select_lfo(&mut self, id: ModSourceId) {
        if self.timeline.modulation.lfo(id).is_some() {
            self.lfo_ui.selected_lfo = Some(id);
            if self.lfo_ui.mapping_lfo.is_some() {
                self.lfo_ui.mapping_lfo = Some(id);
            }
        }
    }

    pub(in crate::ui) fn toggle_lfo_map_mode(&mut self, lfo_id: ModSourceId) {
        let is_env = self.timeline.modulation.env_follower(lfo_id).is_some();
        if self.lfo_ui.mapping_lfo == Some(lfo_id) {
            self.lfo_ui.mapping_lfo = None;
            let key = if is_env {
                "env.status.map_cancelled"
            } else {
                "lfo.status.map_cancelled"
            };
            self.status_message = self.tr(key).to_string();
        } else {
            if is_env {
                self.env_ui.selected_env = Some(lfo_id);
                self.lfo_ui.tab = ModulatorTab::Env;
            } else {
                self.lfo_ui.selected_lfo = Some(lfo_id);
                self.lfo_ui.tab = ModulatorTab::Lfo;
            }
            self.lfo_ui.mapping_lfo = Some(lfo_id);
            let key = if is_env {
                "env.status.map_armed"
            } else {
                "lfo.status.map_armed"
            };
            self.status_message = self.tr_fmt(key, &[("id", &lfo_id.0.to_string())]);
        }
    }

    /// If the `Map` button is armed, binds `(track, param)` to the active LFO or Env Follower and returns `true`.
    pub(in crate::ui) fn complete_lfo_map(
        &mut self,
        track: TrackId,
        param: AutomationParam,
    ) -> bool {
        let Some(lfo_id) = self.lfo_ui.mapping_lfo else {
            return false;
        };
        self.lfo_ui.mapping_lfo = None;
        self.map_lfo_target(lfo_id, track, param);
        true
    }

    pub(in crate::ui) fn map_lfo_target(
        &mut self,
        lfo_id: ModSourceId,
        track: TrackId,
        param: AutomationParam,
    ) {
        let is_env = self.timeline.modulation.env_follower(lfo_id).is_some();
        let existing_depth = self
            .timeline
            .modulation
            .routes
            .iter()
            .find(|r| r.source == lfo_id && r.track == track && r.param == param)
            .map(|r| r.depth)
            .unwrap_or(0.5);
        match self
            .timeline
            .modulation
            .add_route(lfo_id, track, param, existing_depth)
        {
            Ok(_) => {
                self.lfo_ui.mapping_lfo = None;
                self.publish_all_modulation();
                let target_name = self.lfo_param_display_name(track, param);
                let key = if is_env {
                    "env.status.mapped"
                } else {
                    "lfo.status.mapped"
                };
                self.status_message = self.tr_fmt(
                    key,
                    &[("id", &lfo_id.0.to_string()), ("target", &target_name)],
                );
            }
            Err(err) => {
                self.status_message = err;
            }
        }
    }

    pub(in crate::ui) fn map_lfo_last_touched_vst(&mut self, lfo_id: ModSourceId) {
        let is_env = self.timeline.modulation.env_follower(lfo_id).is_some();
        let Some((target, label)) = self.last_touched_vst_target() else {
            self.status_message = self.tr("lfo.status.no_vst").to_string();
            return;
        };
        let mapped = match target {
            MidiBindTarget::FxParam { track, fx, param } => {
                Some((track, AutomationParam::FxParam { fx, param }))
            }
            MidiBindTarget::InstrumentParam(param) => self
                .tracks
                .get(self.cursor_row)
                .map(|t| (t.id, AutomationParam::InstrumentParam(u32::from(param)))),
            _ => None,
        };
        let Some((track, param)) = mapped else {
            self.status_message = self.tr("lfo.status.no_vst").to_string();
            return;
        };
        if let Err(err) = self
            .timeline
            .modulation
            .add_route(lfo_id, track, param, 0.5)
        {
            self.status_message = err;
            return;
        }
        self.lfo_ui.mapping_lfo = None;
        self.publish_all_modulation();
        let key = if is_env {
            "env.status.mapped"
        } else {
            "lfo.status.mapped"
        };
        self.status_message =
            self.tr_fmt(key, &[("id", &lfo_id.0.to_string()), ("target", &label)]);
    }

    pub(in crate::ui) fn set_lfo_enabled(&mut self, lfo_id: ModSourceId, enabled: bool) {
        if let Some(lfo) = self.timeline.modulation.lfo_mut(lfo_id) {
            lfo.enabled = enabled;
            self.publish_all_modulation();
        }
    }

    pub(in crate::ui) fn set_lfo_shape(&mut self, lfo_id: ModSourceId, shape: LfoShape) {
        if let Some(lfo) = self.timeline.modulation.lfo_mut(lfo_id) {
            lfo.shape = shape;
            self.publish_all_modulation();
        }
    }

    pub(in crate::ui) fn set_lfo_rate(&mut self, lfo_id: ModSourceId, rate: LfoRate) {
        if let Some(lfo) = self.timeline.modulation.lfo_mut(lfo_id) {
            lfo.rate = rate;
            self.publish_all_modulation();
        }
    }

    pub(in crate::ui) fn set_lfo_sync_mode(&mut self, lfo_id: ModSourceId, sync: bool) {
        let bpm = self.timeline.tempo.bpm().max(20.0);
        if let Some(lfo) = self.timeline.modulation.lfo_mut(lfo_id) {
            lfo.rate = match (sync, lfo.rate) {
                (true, LfoRate::Sync(d)) => LfoRate::Sync(d),
                (true, LfoRate::Hz(hz)) => {
                    // Pick the closest musical division to the current Hz rate.
                    let target_beats = (bpm / 60.0) / f64::from(hz.max(0.01));
                    let best = LfoDivision::ALL
                        .iter()
                        .copied()
                        .min_by(|a, b| {
                            (a.beats() - target_beats)
                                .abs()
                                .total_cmp(&(b.beats() - target_beats).abs())
                        })
                        .unwrap_or(LfoDivision::Quarter);
                    LfoRate::Sync(best)
                }
                (false, LfoRate::Hz(hz)) => LfoRate::Hz(hz),
                (false, LfoRate::Sync(div)) => {
                    let hz = ((bpm / 60.0) / div.beats()) as f32;
                    LfoRate::hz(hz)
                }
            };
            self.publish_all_modulation();
        }
    }

    pub(in crate::ui) fn step_lfo_rate(&mut self, lfo_id: ModSourceId, delta_steps: i32) {
        let Some(current) = self.timeline.modulation.lfo(lfo_id).map(|l| l.rate) else {
            return;
        };
        let next = match current {
            LfoRate::Sync(div) => {
                let idx = LfoDivision::ALL.iter().position(|d| *d == div).unwrap_or(4) as i32;
                let clamped = (idx + delta_steps).clamp(0, LfoDivision::ALL.len() as i32 - 1);
                LfoRate::Sync(LfoDivision::ALL[clamped as usize])
            }
            LfoRate::Hz(hz) => {
                let factor = if delta_steps > 0 {
                    1.12_f32
                } else {
                    1.0 / 1.12_f32
                };
                LfoRate::hz(hz * factor.powi(delta_steps.abs()))
            }
        };
        self.set_lfo_rate(lfo_id, next);
    }

    pub(in crate::ui) fn set_lfo_phase(&mut self, lfo_id: ModSourceId, phase: f32) {
        if let Some(lfo) = self.timeline.modulation.lfo_mut(lfo_id) {
            lfo.phase = if phase.is_finite() {
                phase.rem_euclid(1.0)
            } else {
                0.0
            };
            self.publish_all_modulation();
        }
    }

    pub(in crate::ui) fn set_lfo_polarity(&mut self, lfo_id: ModSourceId, polarity: LfoPolarity) {
        if let Some(lfo) = self.timeline.modulation.lfo_mut(lfo_id) {
            lfo.polarity = polarity;
            self.publish_all_modulation();
        }
    }

    pub(in crate::ui) fn set_lfo_route_depth(&mut self, route_id: u32, depth: f32) {
        if let Some(route) = self
            .timeline
            .modulation
            .routes
            .iter_mut()
            .find(|r| r.id == route_id)
        {
            route.depth = if depth.is_finite() {
                depth.clamp(-1.0, 1.0)
            } else {
                0.0
            };
            self.publish_all_modulation();
        }
    }

    pub(in crate::ui) fn toggle_lfo_route_enabled(&mut self, route_id: u32) {
        if let Some(route) = self
            .timeline
            .modulation
            .routes
            .iter_mut()
            .find(|r| r.id == route_id)
        {
            route.enabled = !route.enabled;
            self.publish_all_modulation();
        }
    }

    pub(in crate::ui) fn remove_lfo_route(&mut self, route_id: u32) {
        if self.timeline.modulation.remove_route(route_id) {
            self.publish_all_modulation();
        }
    }

    pub(in crate::ui) fn delete_lfo(&mut self, lfo_id: ModSourceId) {
        if self.lfo_ui.mapping_lfo == Some(lfo_id) {
            self.lfo_ui.mapping_lfo = None;
        }
        if self.timeline.modulation.remove_lfo(lfo_id) {
            self.lfo_ui.selected_lfo = self.timeline.modulation.lfos.last().map(|l| l.id);
            self.publish_all_modulation();
            self.status_message =
                self.tr_fmt("lfo.status.deleted", &[("id", &lfo_id.0.to_string())]);
        }
    }

    /// Returns a continuous `(beat, bpm)` pair to animate the live LFO oscilloscope (during Play and Stop).
    pub(in crate::ui) fn lfo_visual_clock(&self) -> (f64, f64) {
        let bpm = self.timeline.tempo.bpm().max(20.0);
        if let Some(player) = &self.player {
            (player.beat(), bpm)
        } else {
            let elapsed_secs = self.session_epoch.elapsed().as_secs_f64();
            (elapsed_secs * (bpm / 60.0), bpm)
        }
    }

    /// Human-readable name displayed in LFO destination rows.
    pub(in crate::ui) fn lfo_param_display_name(
        &self,
        track_id: TrackId,
        param: AutomationParam,
    ) -> String {
        let track_name = self
            .tracks
            .iter()
            .find(|t| t.id == track_id)
            .map(|t| t.name.as_ref())
            .unwrap_or("Track");
        let param_name = self.automation_param_label_for_track(track_id, param);
        format!("{track_name} · {param_name}")
    }

    /// Quick list of one-click destinations for the selected track.
    pub(in crate::ui) fn lfo_quick_targets_for_selected_track(
        &self,
    ) -> Vec<(TrackId, AutomationParam, String)> {
        let Some(track) = self.tracks.get(self.cursor_row) else {
            return Vec::new();
        };
        let track_id = track.id;
        let mut out = vec![
            (track_id, AutomationParam::Volume, "Vol".to_string()),
            (track_id, AutomationParam::Pan, "Pan".to_string()),
        ];
        // Available Return sends (when the current track is not a Return).
        if !track.is_return() {
            for ret in self.tracks.iter().filter(|t| t.is_return()) {
                out.push((
                    track_id,
                    AutomationParam::Send(ret.id),
                    format!("↗ {}", ret.name),
                ));
            }
        }
        // Quick destinations for the assigned native instrument (Synth / Sampler / Piano).
        if let Some(inst_id) = track.instrument {
            if self.is_synth_id(inst_id) {
                for spec in elevate::devices::synth::AUTOMATABLE_PARAMS.iter().take(6) {
                    out.push((
                        track_id,
                        AutomationParam::InstrumentParam(u32::from(spec.id)),
                        format!("Synth · {}", spec.label),
                    ));
                }
            } else if self.is_sampler_id(inst_id) {
                for &id in elevate::devices::sampler::AUTOMATABLE_IDS.iter().take(5) {
                    let spec = elevate::devices::sampler::PARAMS[id];
                    out.push((
                        track_id,
                        AutomationParam::InstrumentParam(id as u32),
                        format!("Sampler · {}", spec.name),
                    ));
                }
            } else if self.is_piano_id(inst_id) {
                for &idx in &[16usize, 17, 4, 5] {
                    if let Some(spec) = crate::instruments::piano_params::SPECS.get(idx) {
                        out.push((
                            track_id,
                            AutomationParam::InstrumentParam(idx as u32),
                            format!("Piano · {}", spec.label),
                        ));
                    }
                }
            }
        }
        // Continuous parameters for each native FX in the track's chain.
        for node in track.chain.nodes() {
            if let Some(effect) = self.lua_components.instances.get(&node.id) {
                let desc = effect.descriptor();
                for ctrl in desc
                    .controls
                    .iter()
                    .filter(|c| c.choices.is_empty())
                    .take(5)
                {
                    out.push((
                        track_id,
                        AutomationParam::FxParam {
                            fx: node.id,
                            param: ctrl.id,
                        },
                        format!("{} · {}", desc.name, ctrl.label),
                    ));
                }
            }
        }
        out
    }

    /// Command `:lfo.add [target] [rate] [depth] [shape]`
    /// Examples: `:lfo.add pan 1/4 0.6 sine`, `:lfo.add vol 1/8 0.35`, `:lfo.add fx:0 1bar 0.5 tri`
    pub(in crate::ui) fn run_lfo_add(&mut self, args: &str) {
        let Some(track) = self.tracks.get(self.cursor_row) else {
            self.status_message = "No track selected to assign an LFO".into();
            return;
        };
        let track_id = track.id;
        let track_name = track.name.clone();
        let parts: Vec<&str> = args.split_whitespace().collect();
        let target_token = parts.first().copied().unwrap_or("pan");
        let Some(param) = self.resolve_lfo_target(self.cursor_row, target_token) else {
            self.status_message =
                "Invalid LFO target · use: vol | pan | fx:<param> | fx:<fx_id>:<param>".into();
            return;
        };
        let rate = parts
            .get(1)
            .and_then(|s| LfoRate::parse(s))
            .unwrap_or(LfoRate::Sync(LfoDivision::Quarter));
        let depth = parts
            .get(2)
            .and_then(|s| s.parse::<f32>().ok())
            .map(|v| {
                if v.abs() > 1.0 && v.abs() <= 100.0 {
                    v / 100.0
                } else {
                    v
                }
            })
            .unwrap_or(0.5)
            .clamp(-1.0, 1.0);
        let shape = parts
            .get(3)
            .and_then(|s| LfoShape::parse(s))
            .unwrap_or(LfoShape::Sine);

        let lfo_id = match self.timeline.modulation.add_lfo(None, shape, rate) {
            Ok(id) => id,
            Err(err) => {
                self.status_message = err;
                return;
            }
        };
        if let Err(err) = self
            .timeline
            .modulation
            .add_route(lfo_id, track_id, param, depth)
        {
            self.timeline.modulation.remove_lfo(lfo_id);
            self.status_message = err;
            return;
        }
        self.lfo_ui.open = true;
        self.lfo_ui.selected_lfo = Some(lfo_id);
        self.show_fx();
        self.publish_all_modulation();
        self.status_message = format!(
            "〜 LFO #{} ({} · {}) → \"{track_name}\" {} (depth {:+.0}%)",
            lfo_id.0,
            shape.label(),
            rate.label(),
            param.short_label(),
            depth * 100.0
        );
    }

    pub(in crate::ui) fn run_lfo_rate(&mut self, args: &str) {
        let parts: Vec<&str> = args.split_whitespace().collect();
        let (lfo_id, rate_token) = match parts.as_slice() {
            [rate] => match self.timeline.modulation.lfos.last() {
                Some(lfo) => (lfo.id, *rate),
                None => {
                    self.status_message = "No LFOs created (use :lfo.add)".into();
                    return;
                }
            },
            [id_str, rate, ..] => match id_str.parse::<u32>() {
                Ok(id) => (ModSourceId(id), *rate),
                Err(_) => {
                    self.status_message = "Usage: :lfo.rate [id] <1/4 | 1/8 | 1bar | 2hz>".into();
                    return;
                }
            },
            [] => {
                self.status_message = "Usage: :lfo.rate [id] <1/4 | 1/8 | 1bar | 2hz>".into();
                return;
            }
        };
        let Some(rate) = LfoRate::parse(rate_token) else {
            self.status_message = format!("Unrecognized LFO rate: {rate_token}");
            return;
        };
        let Some(lfo) = self.timeline.modulation.lfo_mut(lfo_id) else {
            self.status_message = format!("LFO #{} not found", lfo_id.0);
            return;
        };
        lfo.rate = rate;
        self.publish_all_modulation();
        self.status_message = format!("〜 LFO #{} rate → {}", lfo_id.0, rate.label());
    }

    pub(in crate::ui) fn run_lfo_shape(&mut self, args: &str) {
        let parts: Vec<&str> = args.split_whitespace().collect();
        let (lfo_id, shape_token) = match parts.as_slice() {
            [shape] => match self.timeline.modulation.lfos.last() {
                Some(lfo) => (lfo.id, *shape),
                None => {
                    self.status_message = "No LFOs created (use :lfo.add)".into();
                    return;
                }
            },
            [id_str, shape, ..] => match id_str.parse::<u32>() {
                Ok(id) => (ModSourceId(id), *shape),
                Err(_) => {
                    self.status_message =
                        "Usage: :lfo.shape [id] <sine | tri | saw | saw_down | square | sh>".into();
                    return;
                }
            },
            [] => {
                self.status_message =
                    "Usage: :lfo.shape [id] <sine | tri | saw | saw_down | square | sh>".into();
                return;
            }
        };
        let Some(shape) = LfoShape::parse(shape_token) else {
            self.status_message = format!("Unrecognized LFO shape: {shape_token}");
            return;
        };
        let Some(lfo) = self.timeline.modulation.lfo_mut(lfo_id) else {
            self.status_message = format!("LFO #{} not found", lfo_id.0);
            return;
        };
        lfo.shape = shape;
        self.publish_all_modulation();
        self.status_message = format!("〜 LFO #{} shape → {}", lfo_id.0, shape.label());
    }

    pub(in crate::ui) fn run_lfo_depth(&mut self, args: &str) {
        let parts: Vec<&str> = args.split_whitespace().collect();
        let (route_id, depth_str) = match parts.as_slice() {
            [depth] => match self.timeline.modulation.routes.last() {
                Some(route) => (route.id, *depth),
                None => {
                    self.status_message = "No active LFO routes".into();
                    return;
                }
            },
            [id_str, depth, ..] => match id_str.parse::<u32>() {
                Ok(id) => (id, *depth),
                Err(_) => {
                    self.status_message =
                        "Usage: :lfo.depth [route_id] <-1.0..1.0 or -100..100>".into();
                    return;
                }
            },
            [] => {
                self.status_message =
                    "Usage: :lfo.depth [route_id] <-1.0..1.0 or -100..100>".into();
                return;
            }
        };
        let Ok(raw) = depth_str.parse::<f32>() else {
            self.status_message = format!("Invalid LFO depth: {depth_str}");
            return;
        };
        let depth = if raw.abs() > 1.0 && raw.abs() <= 100.0 {
            raw / 100.0
        } else {
            raw
        }
        .clamp(-1.0, 1.0);
        let Some(route) = self
            .timeline
            .modulation
            .routes
            .iter_mut()
            .find(|r| r.id == route_id)
        else {
            self.status_message = format!("LFO route #{route_id} not found");
            return;
        };
        route.depth = depth;
        self.publish_all_modulation();
        self.status_message = format!("〜 LFO route #{route_id} depth → {:+.0}%", depth * 100.0);
    }

    pub(in crate::ui) fn run_lfo_polarity(&mut self, args: &str) {
        let parts: Vec<&str> = args.split_whitespace().collect();
        let (lfo_id, pol_token) = match parts.as_slice() {
            [pol] => match self.timeline.modulation.lfos.last() {
                Some(lfo) => (lfo.id, *pol),
                None => {
                    self.status_message = "No LFOs created".into();
                    return;
                }
            },
            [id_str, pol, ..] => match id_str.parse::<u32>() {
                Ok(id) => (ModSourceId(id), *pol),
                Err(_) => {
                    self.status_message = "Usage: :lfo.polarity [id] <bipolar | unipolar>".into();
                    return;
                }
            },
            [] => {
                self.status_message = "Usage: :lfo.polarity [id] <bipolar | unipolar>".into();
                return;
            }
        };
        let Some(pol) = LfoPolarity::parse(pol_token) else {
            self.status_message = format!("Invalid polarity: {pol_token}");
            return;
        };
        let Some(lfo) = self.timeline.modulation.lfo_mut(lfo_id) else {
            self.status_message = format!("LFO #{} not found", lfo_id.0);
            return;
        };
        lfo.polarity = pol;
        self.publish_all_modulation();
        self.status_message = format!("〜 LFO #{} polarity → {}", lfo_id.0, pol.key());
    }

    pub(in crate::ui) fn run_lfo_remove(&mut self, args: &str) {
        let trimmed = args.trim();
        if trimmed.is_empty() {
            if let Some(track) = self.tracks.get(self.cursor_row) {
                let id = track.id;
                let before = self.timeline.modulation.routes.len();
                self.timeline.modulation.remove_track(id);
                let removed = before.saturating_sub(self.timeline.modulation.routes.len());
                self.publish_all_modulation();
                self.status_message = format!("〜 {removed} LFO route(s) removed from track");
            }
            return;
        }
        let Ok(id) = trimmed.parse::<u32>() else {
            self.status_message =
                "Usage: :lfo.remove [lfo_id] (without ID clears the current track)".into();
            return;
        };
        self.delete_lfo(ModSourceId(id));
    }

    pub(in crate::ui) fn run_lfo_list(&mut self) {
        if self.timeline.modulation.routes.is_empty() {
            self.status_message =
                "No active LFO routes · example: :lfo.add pan 1/4 0.6 sine".into();
            return;
        }
        let summary: Vec<String> = self
            .timeline
            .modulation
            .routes
            .iter()
            .take(4)
            .filter_map(|r| {
                let lfo = self.timeline.modulation.lfo(r.source)?;
                let track_name: &str = self
                    .tracks
                    .iter()
                    .find(|t| t.id == r.track)
                    .map(|t| t.name.as_ref())
                    .unwrap_or("Track");
                Some(format!(
                    "#{} {} ({} {}) → {} {} {:+.0}%",
                    lfo.id.0,
                    lfo.name,
                    lfo.shape.label(),
                    lfo.rate.label(),
                    track_name,
                    r.param.short_label(),
                    r.depth * 100.0
                ))
            })
            .collect();
        self.status_message = format!("〜 LFO: {}", summary.join(" · "));
    }

    fn resolve_lfo_target(&self, track_index: usize, token: &str) -> Option<AutomationParam> {
        let lower = token.trim().to_ascii_lowercase();
        match lower.as_str() {
            "vol" | "volume" | "volumen" => return Some(AutomationParam::Volume),
            "pan" | "paneo" => return Some(AutomationParam::Pan),
            _ => {}
        }
        if let Some(rest) = lower.strip_prefix("fx:") {
            let track = self.tracks.get(track_index)?;
            if let Some((raw_fx, raw_param)) = rest.split_once(':') {
                let fx = FxId(raw_fx.parse::<u64>().ok()?);
                let param = raw_param.parse::<u32>().ok()?;
                return Some(AutomationParam::FxParam { fx, param });
            }
            let param = rest.parse::<u32>().ok()?;
            // Targets the first effect in the track's rack if no FxId was specified.
            let fx = track
                .chain
                .nodes()
                .iter()
                .find(|n| matches!(n.kind, elevate::musical::fx::FxKind::Effect { .. }))
                .map(|n| n.id)?;
            return Some(AutomationParam::FxParam { fx, param });
        }
        if let Some(rest) = lower.strip_prefix("inst:") {
            return rest
                .parse::<u32>()
                .ok()
                .map(AutomationParam::InstrumentParam);
        }
        None
    }
}
