//! Reconcile the current editor with the journal before installing any remote revision.
use super::*;
impl DawApp {
    pub(super) fn flush_shared_project(&mut self, cx: &mut Context<Self>) {
        self.publish_presence();
        if self.project_busy()
            || self.timeline.editing_project_clips()
            || self.piano_roll.drag.is_some()
            || self.piano_roll.pitch_drag.is_some()
            || self.piano_roll.control_drag
            || self.piano_roll.paint_stroke.is_some()
            || self.pattern_editor.editing_project_drums()
            || self.track_control_drag.is_some()
            || self.track_reorder_drag.is_some()
        {
            return;
        }
        let Some(mut shared) = self.project.shared.take() else {
            return;
        };
        let result = self.sync_shared_project(&mut shared, cx);
        self.project.shared = Some(shared);
        if let Err(error) = result {
            self.leave_shared_project();
            self.show_share_error(error);
            cx.notify();
        }
    }

    fn sync_shared_project(
        &mut self,
        shared: &mut SharedProject,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        if shared.prepare.is_some() || (!shared.connected && !shared.reconnecting) {
            return Ok(());
        }
        let local = self.session_snapshot()?;
        if shared.initialized && local != shared.last {
            // The editable project is the offline buffer. Publish its diff before
            // installing remote changes, including edits made during preparation.
            if (!shared.connected && shared.inbox.is_empty() && shared.prepared.is_none())
                || shared.room.available() == 0
            {
                return Ok(());
            }
            self.publish_shared_snapshot(shared, local)?;
            if let Some((update, _)) = shared.prepared.take() {
                // There is a new edit since preparation started.
                shared.inbox.push_front(update);
            }
            cx.notify();
        } else if let Some((_, result)) = shared.prepared.take() {
            let prepared = result?;
            self.install_shared_snapshot(
                &local,
                prepared.snapshot,
                prepared.audio,
                prepared.effects,
                prepared.frozen,
                prepared.components,
                prepared.samplers,
                prepared.vsts,
            )?;
            shared.preserved_vsts = prepared.missing_vsts;
            shared.last = self.session_snapshot()?;
            shared.document = prepared.document;
            if shared.clear_cut_after_updates && shared.inbox.is_empty() {
                if let Some(peer) = &mut shared.peer {
                    peer.band_cut = None;
                }
                shared.clear_cut_after_updates = false;
            }
            if prepared.initial {
                shared.initialized = true;
                self.shared_project_connected();
            } else if prepared.force_sync {
                self.status_message = "Session synced by host".into();
            }
            if !prepared.warnings.is_empty() {
                self.status_message = format!("Warning: {}", prepared.warnings.join(" · "));
            }
            cx.notify();
        } else if let Some(update) = shared.inbox.pop_front() {
            self.prepare_shared_update(shared, update, cx)?;
        }
        Ok(())
    }

    fn publish_shared_snapshot(
        &mut self,
        shared: &mut SharedProject,
        local: Snapshot,
    ) -> Result<(), String> {
        let mut persisted = local.clone();
        persisted.validate_support()?;
        if persisted.pianos != shared.last.pianos {
            persisted.resolve_piano_sources()?;
        }
        let mut sent = shared.sent_assets.clone();
        let new_assets = canonicalize_snapshot_assets(
            &mut persisted,
            &shared.root,
            &mut shared.asset_paths,
            &mut shared.path_to_asset,
            &mut sent,
            false,
        )?;
        let candidate = shared.document.collaboration_fork();
        let version = candidate.collaboration_version();
        persisted.write_document(&candidate)?;
        self.credit_shared_edits(&candidate, &shared.last, &local)?;
        if candidate.collaboration_version() != version {
            if new_assets.len() > 255 {
                return Err("Too many new audio files at once".into());
            }
            if shared.room.available() <= new_assets.len() {
                return Ok(());
            }
            for asset in new_assets {
                shared.room.send(Packet::Asset(asset))?;
            }
            let bytes = candidate.collaboration_updates(&version)?;
            let base = shared.document.collaboration_frontiers().encode();
            shared.room.send(Packet::Changes { base, bytes })?;
            shared.sent_assets = sent;
            shared.document = candidate;
        }
        shared.last = local;
        self.project.checked = None;
        Ok(())
    }

    fn prepare_shared_update(
        &self,
        shared: &mut SharedProject,
        update: Incoming,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let document = shared.document.collaboration_fork();
        let expected_origin = shared.origin;
        let root = shared.root.clone();
        let asset_paths = shared.asset_paths.clone();
        let pianos = shared.last.pianos.clone();
        let previous_samplers = shared.last.samplers.clone();
        let previous_vsts = shared.last.vsts.clone();
        let previous_tracks = shared.last.tracks.clone();
        let previous_master = shared.last.master_chain.clone();
        let previous_frozen = shared.last.frozen_tracks.clone();
        let config = self.settings.audio.saved.clone();
        let registry = self.lua_components.registry.clone();
        let rate = config.sample_rate.unwrap_or(48_000);
        let previous: Vec<_> = self.timeline.audio_clips().cloned().collect();
        let files = self
            .timeline
            .audio_clips()
            .filter_map(|clip| {
                let source = clip
                    .source_path_override
                    .as_ref()
                    .or(clip.file.source_path.as_ref())?;
                Some((source.clone(), clip.original_file().clone()))
            })
            .collect();
        let job = cx.background_spawn(async move {
            let result = (|| {
                let initial = update.base.is_none() && !update.force_sync;
                let force_sync = update.force_sync;
                let (document, recovery) = if let Some(base) = &update.base {
                    merge_shared_update(document, base, &update.bytes)?
                } else {
                    if force_sync {
                        let mut merged = document;
                        merged.merge(&update.bytes)?;
                        (merged, None)
                    } else {
                        (ProjectDoc::import(&update.bytes)?, None)
                    }
                };
                if expected_origin != 0 && document.collaboration_origin()? != expected_origin {
                    return Err("Shared project origin changed".into());
                }
                let mut snapshot = Snapshot::from_document(&document)?;
                let (audio, mut warnings) = snapshot.prepare_resources_with_assets(
                    &root,
                    files,
                    &pianos,
                    &previous,
                    &asset_paths,
                    true,
                )?;
                let (effects, fx_warnings) = super::super::effects::prepare_tolerant(
                    &snapshot.tracks,
                    &previous_tracks,
                    &snapshot.master_chain,
                    Some(&previous_master),
                    &config,
                )?;
                let frozen = (snapshot.frozen_tracks != previous_frozen
                    || (!previous_frozen.is_empty() && snapshot.tracks != previous_tracks))
                    .then(|| snapshot.prepare_frozen());
                if let Some(frozen) = &frozen {
                    warnings.extend(frozen.warnings.iter().cloned());
                }
                warnings.extend(fx_warnings);
                if let Some(path) = recovery {
                    warnings.push(format!(
                        "Concurrent edits merged · Previous copy: {}",
                        path.display()
                    ));
                }
                let components = super::super::effects::prepare_components(
                    &snapshot.tracks,
                    &snapshot.master_chain,
                    &registry,
                    rate,
                )?;
                let samplers = snapshot.prepare_samplers(&previous_samplers)?;
                let (vsts, missing_vsts, vst_warnings) =
                    snapshot.prepare_vsts_tolerant(&previous_vsts, &config);
                warnings.extend(vst_warnings);
                Ok(Prepared {
                    frozen,
                    effects,
                    components,
                    samplers,
                    vsts,
                    missing_vsts,
                    warnings,
                    initial,
                    force_sync,
                    document,
                    snapshot,
                    audio,
                })
            })();
            (update, result)
        });
        shared.prepare = Some(cx.spawn(async move |this, cx| {
            let result = job.await;
            let _ = this.update(cx, |this, cx| {
                if let Some(shared) = &mut this.project.shared {
                    shared.prepare = None;
                    shared.prepared = Some(result);
                    this.flush_shared_project(cx);
                }
            });
        }));
        Ok(())
    }
}
