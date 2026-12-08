//! Envelope Follower modulator controller & 60 Hz UI oscilloscope telemetry.
use super::{DawApp, modulation::ModulatorTab};
use elevate::musical::{
    env_follower::{EnvFollowerSpec, EnvInputSource},
    modulation::{LfoPolarity, ModSourceId},
    track::TrackId,
};
use std::collections::HashMap;

pub(in crate::ui) const ENV_SCOPE_LEN: usize = 64;

#[derive(Clone, Debug)]
pub(in crate::ui) struct EnvScopeHistory {
    pub env: [f32; ENV_SCOPE_LEN],
    pub peak: [f32; ENV_SCOPE_LEN],
    pub latest_env: f32,
    pub latest_peak: f32,
}

impl Default for EnvScopeHistory {
    fn default() -> Self {
        Self {
            env: [0.0; ENV_SCOPE_LEN],
            peak: [0.0; ENV_SCOPE_LEN],
            latest_env: 0.0,
            latest_peak: 0.0,
        }
    }
}

impl EnvScopeHistory {
    pub fn push(&mut self, env: f32, peak: f32) {
        let e = if env.is_finite() {
            env.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let p = if peak.is_finite() {
            peak.clamp(0.0, 1.0)
        } else {
            0.0
        };
        self.env.copy_within(1.., 0);
        self.peak.copy_within(1.., 0);
        self.env[ENV_SCOPE_LEN - 1] = e;
        self.peak[ENV_SCOPE_LEN - 1] = p;
        self.latest_env = e;
        self.latest_peak = p;
    }
}

#[derive(Default)]
pub(in crate::ui) struct EnvUiState {
    pub selected_env: Option<ModSourceId>,
    pub scopes: HashMap<u32, EnvScopeHistory>,
}

impl DawApp {
    pub(in crate::ui) fn env_tab_active(&self) -> bool {
        self.lfo_ui.tab == ModulatorTab::Env
    }

    pub(in crate::ui) fn track_env_count(&self, track_id: TrackId) -> usize {
        self.timeline
            .modulation
            .env_followers
            .iter()
            .filter(|env| {
                env.enabled
                    && (env.owner == track_id
                        || self
                            .timeline
                            .modulation
                            .routes
                            .iter()
                            .any(|r| r.source == env.id && r.track == track_id && r.enabled))
            })
            .count()
    }

    pub(in crate::ui) fn active_env_follower_id(&self) -> Option<ModSourceId> {
        if let Some(id) = self.env_ui.selected_env
            && self.timeline.modulation.env_follower(id).is_some()
        {
            return Some(id);
        }
        if let Some(track) = self.tracks.get(self.cursor_row) {
            if let Some(env) = self
                .timeline
                .modulation
                .env_followers
                .iter()
                .find(|e| e.owner == track.id)
            {
                return Some(env.id);
            }
            if let Some(route) = self.timeline.modulation.routes.iter().find(|r| {
                r.track == track.id && self.timeline.modulation.env_follower(r.source).is_some()
            }) {
                return Some(route.source);
            }
        }
        self.timeline.modulation.env_followers.last().map(|e| e.id)
    }

    pub(in crate::ui) fn open_env_follower_panel(&mut self, ensure_one: bool) {
        self.show_fx();
        self.lfo_ui.open = true;
        self.lfo_ui.tab = ModulatorTab::Env;
        if let Some(track) = self.tracks.get(self.cursor_row)
            && let Some(env) = self
                .timeline
                .modulation
                .env_followers
                .iter()
                .find(|e| e.owner == track.id)
        {
            self.env_ui.selected_env = Some(env.id);
        }
        if self.active_env_follower_id().is_none() && ensure_one {
            let _ = self.create_new_env_follower();
        }
    }

    pub(in crate::ui) fn toggle_env_follower_panel(&mut self) {
        if self.lfo_ui.open && self.env_tab_active() {
            self.close_lfo_panel();
        } else {
            self.open_env_follower_panel(true);
        }
    }

    pub(in crate::ui) fn create_new_env_follower(&mut self) -> Option<ModSourceId> {
        let Some(owner) = self.tracks.get(self.cursor_row).map(|t| t.id) else {
            self.status_message = self.tr("env.status.no_track").to_string();
            return None;
        };
        match self.timeline.modulation.add_env_follower(None, owner) {
            Ok(id) => {
                self.lfo_ui.open = true;
                self.lfo_ui.tab = ModulatorTab::Env;
                self.env_ui.selected_env = Some(id);
                self.lfo_ui.mapping_lfo = None;
                self.publish_all_modulation();
                self.status_message =
                    self.tr_fmt("env.status.created", &[("id", &id.0.to_string())]);
                Some(id)
            }
            Err(err) => {
                self.status_message = err;
                None
            }
        }
    }

    pub(in crate::ui) fn select_env_follower(&mut self, id: ModSourceId) {
        if self.timeline.modulation.env_follower(id).is_some() {
            self.lfo_ui.tab = ModulatorTab::Env;
            self.env_ui.selected_env = Some(id);
            if self.lfo_ui.mapping_lfo.is_some() {
                self.lfo_ui.mapping_lfo = Some(id);
            }
        }
    }

    pub(in crate::ui) fn set_env_enabled(&mut self, env_id: ModSourceId, enabled: bool) {
        if let Some(env) = self.timeline.modulation.env_follower_mut(env_id) {
            env.enabled = enabled;
            self.publish_all_modulation();
        }
    }

    pub(in crate::ui) fn set_env_input(&mut self, env_id: ModSourceId, input: EnvInputSource) {
        if let Some(env) = self.timeline.modulation.env_follower_mut(env_id) {
            env.input = input;
            self.publish_all_modulation();
        }
    }

    pub(in crate::ui) fn cycle_env_track_input(&mut self, env_id: ModSourceId, step: i32) {
        if self.tracks.is_empty() {
            return;
        }
        let current = self
            .timeline
            .modulation
            .env_follower(env_id)
            .map(|e| e.input);
        let next_idx = match current {
            Some(EnvInputSource::Track(tid)) => {
                let pos = self.tracks.iter().position(|t| t.id == tid).unwrap_or(0) as i32;
                (pos + step).rem_euclid(self.tracks.len() as i32) as usize
            }
            _ => 0,
        };
        let next_id = self.tracks[next_idx].id;
        self.set_env_input(env_id, EnvInputSource::Track(next_id));
    }

    pub(in crate::ui) fn set_env_gain(&mut self, env_id: ModSourceId, gain: f32) {
        if let Some(env) = self.timeline.modulation.env_follower_mut(env_id) {
            env.gain = if gain.is_finite() {
                gain.clamp(EnvFollowerSpec::MIN_GAIN, EnvFollowerSpec::MAX_GAIN)
            } else {
                1.0
            };
            self.publish_all_modulation();
        }
    }

    pub(in crate::ui) fn set_env_rise(&mut self, env_id: ModSourceId, rise_ms: f32) {
        if let Some(env) = self.timeline.modulation.env_follower_mut(env_id) {
            env.rise_ms = if rise_ms.is_finite() {
                rise_ms.clamp(EnvFollowerSpec::MIN_RISE_MS, EnvFollowerSpec::MAX_RISE_MS)
            } else {
                8.0
            };
            self.publish_all_modulation();
        }
    }

    pub(in crate::ui) fn set_env_fall(&mut self, env_id: ModSourceId, fall_ms: f32) {
        if let Some(env) = self.timeline.modulation.env_follower_mut(env_id) {
            env.fall_ms = if fall_ms.is_finite() {
                fall_ms.clamp(EnvFollowerSpec::MIN_FALL_MS, EnvFollowerSpec::MAX_FALL_MS)
            } else {
                140.0
            };
            self.publish_all_modulation();
        }
    }

    pub(in crate::ui) fn set_env_polarity(&mut self, env_id: ModSourceId, polarity: LfoPolarity) {
        if let Some(env) = self.timeline.modulation.env_follower_mut(env_id) {
            env.polarity = polarity;
            self.publish_all_modulation();
        }
    }

    pub(in crate::ui) fn delete_env_follower(&mut self, env_id: ModSourceId) {
        if self.lfo_ui.mapping_lfo == Some(env_id) {
            self.lfo_ui.mapping_lfo = None;
        }
        if self.timeline.modulation.remove_env_follower(env_id) {
            self.env_ui.scopes.remove(&env_id.0);
            self.env_ui.selected_env = self.timeline.modulation.env_followers.last().map(|e| e.id);
            self.publish_all_modulation();
            self.status_message =
                self.tr_fmt("env.status.deleted", &[("id", &env_id.0.to_string())]);
        }
    }

    pub(in crate::ui) fn env_input_label(&self, env: &EnvFollowerSpec) -> String {
        match env.input {
            EnvInputSource::SelfTrack => {
                let owner_name = self
                    .tracks
                    .iter()
                    .find(|t| t.id == env.owner)
                    .map(|t| t.name.as_ref())
                    .unwrap_or("Track");
                format!("{} ({owner_name})", self.tr("env.input.self"))
            }
            EnvInputSource::Drums => self.tr("env.input.drums").to_string(),
            EnvInputSource::Track(tid) => self
                .tracks
                .iter()
                .find(|t| t.id == tid)
                .map(|t| format!("Tr: {}", t.name))
                .unwrap_or_else(|| format!("Track #{}", tid.0)),
        }
    }

    /// Samples RT envelope-follower atomics from `Player` into scrolling scope buffers.
    pub(in crate::ui) fn poll_env_follower_telemetry(&mut self) {
        let envs = &self.timeline.modulation.env_followers;
        if envs.is_empty() {
            return;
        }
        for env in envs {
            let mut reading: Option<(f32, f32)> = None;
            if env.enabled
                && let Some(player) = &self.player
            {
                let mut candidate_tracks = vec![env.owner];
                for route in &self.timeline.modulation.routes {
                    if route.source == env.id
                        && route.enabled
                        && !candidate_tracks.contains(&route.track)
                    {
                        candidate_tracks.push(route.track);
                    }
                }
                'search: for track_id in candidate_tracks {
                    for (slot_id, level, peak) in player.track_env_levels(track_id) {
                        if slot_id == env.id.0 {
                            reading = Some((level, peak));
                            break 'search;
                        }
                    }
                }
            }
            let scope = self.env_ui.scopes.entry(env.id.0).or_default();
            if let Some((level, peak)) = reading {
                scope.push(level, peak);
            } else {
                scope.push(scope.latest_env * 0.84, scope.latest_peak * 0.80);
            }
        }
    }

    /// Command `:env.add [target]` or `:env`
    pub(in crate::ui) fn run_env_add(&mut self, args: &str) {
        let Some(env_id) = self.create_new_env_follower() else {
            return;
        };
        let token = args.split_whitespace().next().unwrap_or("");
        if token.is_empty() {
            return;
        }
        let Some(track) = self.tracks.get(self.cursor_row) else {
            return;
        };
        let track_id = track.id;
        let param = match token.to_ascii_lowercase().as_str() {
            "vol" | "volume" => elevate::musical::track_automation::AutomationParam::Volume,
            "pan" => elevate::musical::track_automation::AutomationParam::Pan,
            other => {
                if let Some(p) =
                    elevate::musical::track_automation::AutomationParam::from_suffix(other)
                {
                    p
                } else {
                    self.status_message = self.tr("env.status.usage").to_string();
                    return;
                }
            }
        };
        self.map_lfo_target(env_id, track_id, param);
    }
}
