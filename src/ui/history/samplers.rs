//! Restore sampler content and SFZ region maps before changing the history cursor.
//! Keep live control edits synchronous, and reuse decoded samples across cut edits.
use super::{DawApp, ProjectSampler};
use crate::{
    audio::sampler::SfizzEngine,
    instruments::sampler::{SampleAsset, Sampler},
};
use elevate::devices::sampler::{PARAMS, SamplerParams, live_control};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

pub(super) struct Load {
    state: ProjectSampler,
    path: PathBuf,
    cached: Option<Arc<SampleAsset>>,
}

pub(super) struct Prepared {
    state: ProjectSampler,
    asset: Arc<SampleAsset>,
    engine: SfizzEngine,
}

impl Load {
    pub(super) fn prepare(self) -> Result<Prepared, String> {
        let asset = match self.cached {
            Some(asset) => asset,
            None => SampleAsset::load(&self.path)
                .map_err(|e| format!("Sample {}: {e}", self.path.display()))?,
        };
        let engine = Sampler::prepare(asset.clone(), self.state.params.clone())?;
        Ok(Prepared {
            state: self.state,
            asset,
            engine,
        })
    }
}

fn live_edit(current: &SamplerParams, next: &SamplerParams) -> bool {
    current.region_config() == next.region_config()
}

fn source_path(source: &str, project: Option<&Path>) -> PathBuf {
    project
        .and_then(Path::parent)
        .map_or_else(|| PathBuf::from(source), |dir| dir.join(source))
}

impl DawApp {
    pub(super) fn history_sampler_changes(
        &self,
        targets: Vec<ProjectSampler>,
    ) -> (Vec<ProjectSampler>, Vec<Load>) {
        let mut controls = Vec::new();
        let mut loads = Vec::new();
        for state in targets {
            let current = if state.id == self.active_sampler_id {
                Some(&self.sampler)
            } else {
                self.sampler_instances.get(&state.id)
            };
            let path = source_path(&state.source, self.project.path.as_deref());
            let cached = current
                .and_then(|s| s.asset.as_ref())
                .filter(|asset| asset.source == path)
                .cloned();
            if cached.is_some()
                && let Some(sampler) = current.filter(|s| s.ready())
            {
                if sampler.params == state.params {
                    continue;
                }
                if live_edit(&sampler.params, &state.params) {
                    controls.push(state);
                    continue;
                }
            }
            loads.push(Load {
                state,
                path,
                cached,
            });
        }
        (controls, loads)
    }

    pub(super) fn apply_history_samplers(
        &mut self,
        controls: Vec<ProjectSampler>,
        ready: Vec<Prepared>,
    ) {
        for Prepared {
            state,
            asset,
            engine,
        } in ready
        {
            let sampler = if state.id == self.active_sampler_id {
                &mut self.sampler
            } else {
                self.sampler_instances.entry(state.id).or_default()
            };
            sampler.configure_audio(self.settings.audio.saved.clone());
            sampler.params = state.params;
            sampler.install(asset, engine);
        }
        for state in controls {
            let sampler = if state.id == self.active_sampler_id {
                &mut self.sampler
            } else if let Some(sampler) = self.sampler_instances.get_mut(&state.id) {
                sampler
            } else {
                continue;
            };
            if state.source.is_empty() {
                sampler.stop();
                sampler.asset = None;
                if state.id == self.active_sampler_id {
                    self.sampler_ui.wave_zoom = None;
                    self.sampler_ui.wave_hover = None;
                    self.sampler_ui.drums.clear();
                }
                continue;
            }
            if let Some(player) = &self.player
                && player.has_instrument(state.id)
            {
                for i in 0..PARAMS.len() {
                    if sampler.params.get(i) != state.params.get(i)
                        && let Some((cc, value)) = live_control(&state.params, i)
                    {
                        player.send_sampler_control(state.id, cc, value);
                    }
                }
            }
            sampler.params = state.params;
            sampler.update_live();
        }
        // A standalone audition belongs to its track, even if the MIDI clip
        // has just been removed by undo. Retain the instance for a quick redo.
        if !self
            .tracks
            .iter()
            .any(|t| t.instrument == Some(self.active_sampler_id))
        {
            self.sampler.silence();
        }
        for (id, sampler) in &mut self.sampler_instances {
            if !self.tracks.iter().any(|t| t.instrument == Some(*id)) {
                sampler.silence();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use elevate::devices::sampler::{ATTACK, FADE_IN, FADE_OUT, GAIN, PAN, TUNE};

    #[test]
    fn control_edits_reuse_the_engine_but_new_slice_maps_do_not() {
        let old = SamplerParams::new_chop();
        let mut next = old.clone();
        next.set(PAN, -30.);
        next.set(GAIN, -4.);
        next.set(ATTACK, 3.);
        assert!(live_edit(&old, &next));
        next.chop.as_mut().unwrap().replace([8., 56.]);
        assert!(!live_edit(&old, &next));
        for i in [FADE_IN, FADE_OUT, TUNE] {
            let mut next = old.clone();
            next.set(i, 3.);
            assert!(!live_edit(&old, &next));
        }
    }

    #[test]
    fn collected_sampler_paths_follow_the_open_project_folder() {
        let root = std::env::temp_dir().join("Caja con swing");
        let project = root.join("Song.loro");
        let path = root.join("Audio/drm-pads.wav");
        assert_eq!(source_path("Audio/drm-pads.wav", Some(&project)), path);
        assert_eq!(source_path(path.to_str().unwrap(), Some(&project)), path);
    }
}
