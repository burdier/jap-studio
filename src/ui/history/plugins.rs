//! Prepare changed plugins before moving the history cursor. Live instances remain
//! available if a bundle is missing or the new audio stream cannot be started.
use super::*;
use crate::instruments::vst::VstInstrument;
use crate::ui::project::{effects, instruments};
use gpui::AppContext;

#[derive(Default)]
pub(super) struct Restored {
    pub instruments: Vec<VstInstrument>,
    pub effects: effects::PreparedEffects,
    pub controls: Vec<ProjectSampler>,
    pub samplers: Vec<samplers::Prepared>,
}

impl DawApp {
    pub(super) fn restore_history(
        &mut self,
        index: usize,
        message: Option<String>,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let commit = self
            .history
            .commits
            .get(index)
            .ok_or("Missing history entry")?
            .clone();
        let historical = self
            .history
            .doc
            .as_ref()
            .ok_or("No history")?
            .checkout_commit(&commit.frontiers)?;
        let (tracks, _) = historical.materialize_midi_session()?;
        let master = historical.master_chain()?;
        let (before, hash) = self.capture_summary();
        let live = before.vsts?;
        let saved = historical.samplers()?;
        let (mut controls, loads) = self.history_sampler_changes(saved.clone());
        // The document only stores samplers with files. On undoing the first
        // drop, retain the empty device on the track but unload the new WAV.
        for mut state in self.collect_project_samplers(&tracks) {
            if !state.source.is_empty() && !saved.iter().any(|s| s.id == state.id) {
                state.source.clear();
                controls.push(state);
            }
        }
        let mut states = historical.vst_instruments()?;
        states.retain(|v| tracks.iter().any(|t| t.instrument == Some(v.id)) && !live.contains(v));
        let changed_fx = (crate::audio::effects::contains_vst(&master)
            && master.nodes() != before.master_chain.nodes())
            || tracks.iter().any(|t| {
                crate::audio::effects::contains_vst(&t.chain)
                    && !before
                        .tracks
                        .iter()
                        .any(|old| old.id == t.id && old.chain.nodes() == t.chain.nodes())
            });
        if states.is_empty() && !changed_fx && loads.is_empty() {
            self.apply_history(
                index,
                message,
                historical,
                Restored {
                    controls,
                    ..Default::default()
                },
            );
            return Ok(());
        }
        let expected = self.settings.audio.saved.clone();
        let config = expected.clone();
        let job = cx.background_spawn(async move {
            let samplers = loads
                .into_iter()
                .map(samplers::Load::prepare)
                .collect::<Result<Vec<_>, _>>()?;
            let prepared = instruments::prepare_instruments(&states, &config)?;
            let effects = if changed_fx {
                effects::prepare(
                    &tracks,
                    &before.tracks,
                    &master,
                    Some(&before.master_chain),
                    &config,
                )?
            } else {
                Default::default()
            };
            Ok::<_, String>((prepared, effects, samplers))
        });
        self.status_message = "Restoring instruments and effects…".into();
        self.project.task = Some(cx.spawn(async move |this, cx| {
            let result = job.await;
            let _ = this.update(cx, |this, cx| {
                this.project.task = None;
                let staged = result.and_then(|(prepared, effects, samplers)| {
                    if this.sampler_ui.busy
                        || this.settings.audio.saved != expected
                        || this.current_project_hash() != hash
                        || this
                            .history
                            .commits
                            .get(index)
                            .is_none_or(|c| c.frontiers != commit.frontiers)
                    {
                        return Err("Project changed while restoring instruments".into());
                    }
                    let mut instruments = Vec::new();
                    for (id, prepared, name, bundle, class) in prepared {
                        let mut inst = VstInstrument::new(id);
                        inst.install(
                            prepared,
                            name,
                            bundle,
                            class,
                            0.,
                            0.,
                            1.,
                            this.utility.clone(),
                        )?;
                        instruments.push(inst);
                    }
                    Ok(Restored {
                        instruments,
                        effects,
                        samplers,
                        controls,
                    })
                });
                match staged {
                    Ok(restored) => this.apply_history(index, message, historical, restored),
                    Err(error) => this.status_message = format!("History: {error}"),
                }
                cx.notify();
            });
        }));
        Ok(())
    }
}
