//! Periodic background autosave and unexpected-exit recovery.
use super::{ProjectUi, Snapshot, effects};
use crate::ui::DawApp;
use gpui::{AppContext, Context, Div, MouseButton, div, prelude::*, px, rgb, rgba};
use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const AUTOSAVE_INTERVAL: Duration = Duration::from_secs(25);

pub(in crate::ui) fn autosave_path() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("hay-daw")
        .join("autosave")
        .join("recovery.loro")
}

pub(in crate::ui) fn detect_recovery() -> Option<(PathBuf, String)> {
    let path = autosave_path();
    let meta = fs::metadata(&path).ok()?;
    if meta.len() == 0 {
        return None;
    }
    let modified = meta.modified().ok().unwrap_or(SystemTime::now());
    let secs = modified
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let (_, mon, day, hour, min, _) = crate::ui::history::unix_to_calendar(secs);
    let stamp = format!("{day:02}/{mon:02} {hour:02}:{min:02}");
    Some((path, stamp))
}

impl ProjectUi {
    // A pending crash recovery belongs to another session. Saving or closing the
    // foreground project must not silently discard it.
    pub(super) fn clear_session_autosave(&mut self, path: &Path) {
        if self.recovery_available.is_none() {
            self.invalidate_autosave();
            let _ = fs::remove_file(path);
        }
    }

    fn invalidate_autosave(&mut self) {
        self.autosave_generation = self.autosave_generation.wrapping_add(1);
        self.autosave_hash = None;
        self.autosave_label = None;
        self.autosave_last = None;
    }

    // Only the final atomic rename runs with the session state. A background
    // write completed after Save, Open or Close cannot revive a stale recovery.
    pub(super) fn publish_autosave(
        &mut self,
        generation: u64,
        hash: u64,
        temp: &Path,
        dest: &Path,
    ) -> Result<(), String> {
        if generation != self.autosave_generation {
            let _ = fs::remove_file(temp);
            return Ok(());
        }
        fs::rename(temp, dest).map_err(|e| e.to_string())?;
        self.autosave_hash = Some(hash);
        self.autosave_label = Some(crate::ui::history::local_hhmm());
        Ok(())
    }

    pub(super) fn discard_pending_recovery(&mut self) -> std::io::Result<()> {
        if let Some((path, _)) = &self.recovery_available {
            if let Err(error) = fs::remove_file(path)
                && error.kind() != std::io::ErrorKind::NotFound
            {
                return Err(error);
            }
            self.recovery_available = None;
            self.invalidate_autosave();
        }
        Ok(())
    }

    pub(super) fn mark_recovered(&mut self) {
        self.recovery_available = None;
        self.path = None;
        self.recovered_unsaved = true;
        self.dirty = true;
    }
}

impl DawApp {
    pub(in crate::ui) fn project_busy_for_history(&self) -> bool {
        self.project.task.is_some()
    }

    pub(in crate::ui) fn tick_autosave(&mut self, cx: &mut Context<Self>) {
        if self.project.dirty {
            self.start_autosave(cx);
        }
    }

    fn start_autosave(&mut self, cx: &mut Context<Self>) {
        if self.project_busy() || self.project.autosave_task.is_some() || self.is_gesture_active() {
            return;
        }
        // Do not overwrite a pending recovery before the user decides
        if self.project.recovery_available.is_some() {
            return;
        }
        // Only autosave if the session has actual content
        let has_content = !self.tracks.is_empty()
            || self
                .pattern_editor
                .session
                .patterns
                .iter()
                .any(|p| !p.notes.notes().is_empty());
        if !has_content {
            return;
        }
        if self
            .project
            .autosave_last
            .is_some_and(|t| t.elapsed() < AUTOSAVE_INTERVAL)
        {
            return;
        }
        let hash = self.current_project_hash();
        if self.project.autosave_hash == Some(hash) {
            self.project.autosave_last = Some(Instant::now());
            return;
        }
        let mut snapshot = match self.session_snapshot() {
            Ok(snapshot) => snapshot,
            Err(error) => {
                self.status_message = format!("Autosave failed: {error}");
                self.project.autosave_last = Some(Instant::now());
                return;
            }
        };
        let refresh = self.request_live_vst_presets();
        // For emergency autosave, strip only instruments without capturable state
        // so the rest of the project (tracks, VST3, Hay Filter, MIDI, clips, mix) is saved.
        for track in &mut snapshot.tracks {
            if let Some(id) = track.instrument {
                let supported = snapshot.pianos.iter().any(|p| p.id == id)
                    || snapshot.synths.iter().any(|s| s.id == id)
                    || snapshot.samplers.iter().any(|s| s.id == id)
                    || snapshot.vsts.iter().any(|v| v.id == id);
                if !supported {
                    if self.is_vst_id(id) {
                        self.status_message =
                            format!("Autosave failed: missing VST3 state for {}", track.name);
                        self.project.autosave_last = Some(Instant::now());
                        return;
                    }
                    track.instrument = None;
                }
            }
            if crate::audio::effects::needs_rack(&track.chain)
                && effects::validate(track.chain.nodes()).is_err()
            {
                if crate::audio::effects::contains_vst(&track.chain) {
                    self.status_message =
                        format!("Autosave failed: invalid FX state for {}", track.name);
                    self.project.autosave_last = Some(Instant::now());
                    return;
                }
                track.chain = Default::default();
            }
        }
        self.project.autosave_last = Some(Instant::now());
        let base_doc = self.history_doc_bytes();
        let generation = self.project.autosave_generation;
        let dest = autosave_path();
        let tmp = dest.with_extension(format!("loro-{}.tmp", std::process::id()));
        let job = cx.background_spawn(async move {
            super::apply_refreshed_vst_presets(&mut snapshot, refresh?)?;
            if let Some(parent) = tmp.parent() {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            let _ = snapshot.resolve_piano_sources();
            let doc = snapshot.document_from("autosave", base_doc.as_deref())?;
            doc.commit_change("Autosave", crate::ui::history::unix_now_secs());
            doc.save(&tmp)?;
            Ok::<_, String>(tmp)
        });
        self.project.autosave_task = Some(cx.spawn(async move |this, cx| {
            let result = job.await;
            let _ = this.update(cx, |this, cx| {
                this.project.autosave_task = None;
                let result = result
                    .and_then(|tmp| this.project.publish_autosave(generation, hash, &tmp, &dest));
                if let Err(error) = result
                    && generation == this.project.autosave_generation
                {
                    this.status_message = format!("Autosave failed: {error}");
                }
                cx.notify();
            });
        }));
    }

    pub(in crate::ui) fn force_autosave_now(&mut self, cx: &mut Context<Self>) {
        self.project.autosave_last = None;
        self.project.autosave_hash = None;
        self.start_autosave(cx);
        self.status_message = "Autosave requested…".into();
    }

    pub(in crate::ui) fn recover_autosave(&mut self, cx: &mut Context<Self>) {
        let Some((path, _)) = self.project.recovery_available.clone() else {
            return;
        };
        if self.project_busy() || self.project.dialog.is_some() {
            return;
        }
        self.project.checked = None;
        self.refresh_project_dirty();
        if self.project.dirty {
            self.status_message = "Save current changes before recovering another session".into();
            return;
        }
        let before = self.session_signature();
        self.status_message = "Recovering autosaved session…".into();
        let config = self.settings.audio.saved.clone();
        let registry = self.lua_components.registry.clone();
        let rate = config.sample_rate.unwrap_or(48_000);
        let target = path.clone();
        let job = cx.background_spawn(async move {
            let (snapshot, audio, document) = Snapshot::load(&target)?;
            let effects =
                effects::prepare(&snapshot.tracks, &[], &snapshot.master_chain, None, &config)?;
            let components = effects::prepare_components(
                &snapshot.tracks,
                &snapshot.master_chain,
                &registry,
                rate,
            )?;
            let samplers = snapshot.prepare_samplers(&[])?;
            let vsts = snapshot.prepare_vsts(&config)?;
            let frozen = snapshot.prepare_frozen();
            Ok::<_, String>((
                snapshot, audio, document, effects, components, samplers, vsts, frozen,
            ))
        });
        self.project.task = Some(cx.spawn(async move |this, cx| {
            let result = job.await;
            let _ = this.update(cx, |this, cx| {
                this.project.task = None;
                if this.project_busy() || this.session_signature() != before {
                    this.status_message =
                        "Recovery cancelled: session changed while loading".into();
                    cx.notify();
                    return;
                }
                match result {
                    Ok((
                        snapshot,
                        audio,
                        document,
                        effects,
                        components,
                        samplers,
                        vsts,
                        frozen,
                    )) => {
                        match this.install_project(
                            snapshot, audio, path, document, effects, components, samplers, vsts,
                            frozen,
                        ) {
                            Ok(()) => {
                                // Leave path unset so Ctrl+S prompts where to save.
                                // `install_project` already loaded the full Loro history from `recovery.loro`.
                                this.project.mark_recovered();
                                this.status_message =
                                    "Session and Loro history recovered · use Ctrl+S to save"
                                        .into();
                            }
                            Err(e) => {
                                this.status_message = format!("Could not recover: {e}");
                            }
                        }
                    }
                    Err(e) => {
                        this.status_message = format!("Could not open autosave: {e}");
                    }
                }
                cx.notify();
            });
        }));
    }

    pub(in crate::ui) fn discard_recovery(&mut self) {
        if self.project.task.is_some() {
            return;
        }
        self.status_message = match self.project.discard_pending_recovery() {
            Ok(()) => "Autosave discarded".into(),
            Err(error) => format!("Could not discard autosave: {error}"),
        };
    }

    pub(in crate::ui) fn render_recovery_banner(&self, cx: &mut Context<Self>) -> Option<Div> {
        let (_, stamp) = self.project.recovery_available.as_ref()?;
        if self.project.task.is_some() {
            return None;
        }
        let ds = &self.ds;
        Some(
            div()
                .flex_shrink_0()
                .mb(px(4.))
                .px_3()
                .py(px(6.))
                .rounded(px(ds.radius_md))
                .bg(rgba((ds.warning << 8) | 0x22))
                .border_1()
                .border_color(rgba((ds.warning << 8) | 0x88))
                .flex()
                .items_center()
                .justify_between()
                .gap_3()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .text_xs()
                        .text_color(rgb(ds.text))
                        .child(div().text_color(rgb(ds.warning)).child("⚡"))
                        .child(format!(
                            "An autosave from {stamp} was found after an unexpected exit."
                        )),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .id("recovery-accept")
                                .px_2()
                                .py(px(3.))
                                .rounded(px(4.))
                                .bg(rgb(ds.warning))
                                .text_xs()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(rgb(ds.bg))
                                .cursor_pointer()
                                .child("Recover session")
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, _, cx| {
                                        this.recover_autosave(cx);
                                        cx.stop_propagation();
                                        cx.notify();
                                    }),
                                ),
                        )
                        .child(
                            div()
                                .id("recovery-discard")
                                .px_2()
                                .py(px(3.))
                                .rounded(px(4.))
                                .bg(rgba((ds.text << 8) | 0x14))
                                .hover(|b| b.bg(rgba((ds.danger << 8) | 0x35)))
                                .text_xs()
                                .text_color(rgb(ds.text))
                                .cursor_pointer()
                                .child("Discard")
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, _, cx| {
                                        this.discard_recovery();
                                        cx.stop_propagation();
                                        cx.notify();
                                    }),
                                ),
                        ),
                ),
        )
    }
}
