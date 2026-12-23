//! External effects adapter: catalog/actions → same FX tree and audio routes.
mod routes;
use crate::{
    audio::effects::{self, Effect, Rack},
    ui::{DawApp, fx::FxTarget},
};
use elevate::{
    catalog::plugins::InstalledInstrument,
    musical::{
        fx::{FxEdit, FxId, FxKind, FxNode},
        track::{TrackDevice, TrackId},
    },
};
use gpui::{AppContext, Context};
use std::{
    collections::{BTreeMap, HashMap},
    sync::Arc,
};

pub(in crate::ui) struct TrackTuner {
    pub track: TrackId,
    tap: Arc<crate::audio::analyzer::tap::Tap>,
    hz: f64,
}
impl TrackTuner {
    pub(in crate::ui) fn reading(&self) -> String {
        let hz = self.hz;
        let pitch = 69. + 12. * (hz / 440.).log2();
        let key = pitch.round();
        if !key.is_finite() || !(0.0..=127.0).contains(&key) {
            return "— Hz · Play / MON".into();
        }
        let cents = ((pitch - key) * 100.).round() as i32;
        format!(
            "{}   {hz:.2} Hz   {cents:+} ¢",
            elevate::musical::pitch::note_name(key as u8)
        )
    }
}
#[derive(Default)]
pub(in crate::ui) struct VstEffects {
    pub instances: BTreeMap<FxId, Arc<Effect>>,
    racks: HashMap<TrackId, (u64, Arc<Rack>)>,
    pub(in crate::ui) tuner: Option<TrackTuner>,
    tuner_task: Option<gpui::Task<()>>,
    band_monitors: HashMap<TrackId, (Option<FxId>, Option<(FxId, u16)>)>,
    pub task: Option<gpui::Task<()>>,
}
impl VstEffects {
    pub(in crate::ui) fn invalidate_racks(&mut self) {
        for (revision, _) in self.racks.values_mut() {
            *revision = u64::MAX;
        }
    }
}
impl DawApp {
    pub(in crate::ui) fn invalidate_changed_fx(
        &mut self,
        tracks: &[elevate::musical::track::Track],
    ) {
        for track in tracks {
            if self
                .tracks
                .iter()
                .find(|t| t.id == track.id)
                .is_some_and(|t| {
                    t.chain.nodes() != track.chain.nodes()
                        || t.chain.wiring() != track.chain.wiring()
                })
            {
                if let Some((rev, _)) = self.vst_effects.racks.get_mut(&track.id) {
                    *rev = u64::MAX;
                }
            }
        }
    }
    pub(in crate::ui) fn effect_rack(&self, index: usize) -> Option<Arc<Rack>> {
        self.tracks
            .get(index)
            .and_then(|t| self.vst_effects.racks.get(&t.id))
            .map(|(_, rack)| rack.clone())
    }
    pub(in crate::ui) fn master_effect_rack(&self) -> Option<Arc<Rack>> {
        self.vst_effects
            .racks
            .get(&elevate::musical::track::MASTER_TRACK_ID)
            .map(|(_, rack)| rack.clone())
    }

    pub(in crate::ui) fn load_vst_effect_path(
        &mut self,
        path: std::path::PathBuf,
        target: FxTarget,
        cx: &mut Context<Self>,
    ) {
        if self.vst_effects.task.is_some() {
            self.status_message = "Wait for the effect to finish loading".into();
            return;
        }
        let work = cx.background_spawn(async move {
            let candidate = InstalledInstrument {
                name: String::new(),
                bridged: false,
                bundle: path,
                class_id: String::new(),
                instrument: false,
            };
            crate::audio::vst3::scan::inspect(&candidate)?
                .into_iter()
                .find(|p| !p.instrument)
                .ok_or("Bundle does not contain a VST3 effect".into())
        });
        self.vst_effects.task = Some(cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                this.vst_effects.task = None;
                match result {
                    Ok(plugin) => this.load_vst_effect(plugin, target, cx),
                    Err(error) => this.status_message = error,
                }
                cx.notify();
            });
        }));
    }
    pub(in crate::ui) fn load_vst_effect(
        &mut self,
        plugin: InstalledInstrument,
        target: FxTarget,
        cx: &mut Context<Self>,
    ) {
        if self.vst_effects.task.is_some() {
            self.status_message = "Wait for the effect to finish loading".into();
            return;
        }
        if self.fx_chain(target.track).is_none() {
            self.status_message = "Target track no longer exists".into();
            return;
        }
        let config = self.settings.audio.saved.clone();
        let expected = config.clone();
        self.status_message = format!("Loading effect {}…", plugin.name);
        let work = cx.background_spawn(async move {
            Effect::prepare(&plugin.bundle, &plugin.class_id, &config).map(|effect| {
                // An effect that does not support state capture can still be used locally.
                let _ = effect.editor.watch_state(None);
                (effect, plugin.class_id)
            })
        });
        self.vst_effects.task = Some(cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                this.vst_effects.task = None;
                if this.settings.audio.saved != expected {
                    this.status_message = "Output changed; reload the effect".into();
                    cx.notify();
                    return;
                }
                let result = result.and_then(|(effect, class_id)| {
                    let chain = this
                        .fx_chain(target.track)
                        .ok_or("Track no longer exists")?;
                    if target.node.is_some_and(|id| chain.find(id).is_none()) {
                        return Err("FX destination removed".into());
                    }
                    let placement = chain.insertion_after(target.node);
                    let node = FxNode::new(
                        effect.name.clone(),
                        FxKind::Effect {
                            plugin_id: TrackDevice::Vst3 { class_id },
                            parameters: Default::default(),
                        },
                    );
                    let id = node.id;
                    this.vst_effects.instances.insert(id, effect.clone());
                    if let Err(error) = this.edit_fx(target.track, FxEdit::Insert(node, placement))
                    {
                        this.vst_effects.instances.remove(&id);
                        return Err(error);
                    }
                    effect.editor.open();
                    let dest_name = if target.track == elevate::musical::track::MASTER_TRACK_ID {
                        "Master FX"
                    } else {
                        "Track FX"
                    };
                    this.status_message = format!(
                        "{} added to {dest_name} · double-click: native editor",
                        effect.name
                    );
                    Ok(())
                });
                if let Err(error) = result {
                    this.status_message = format!("VST3: {error}");
                }
                cx.notify();
            });
        }));
    }
    pub(in crate::ui) fn tuner_enabled(&self) -> bool {
        self.vst_effects.tuner.is_some() || self.vst_effects.tuner_task.is_some()
    }
    pub(in crate::ui) fn toggle_track_tuner(&mut self, cx: &mut Context<Self>) {
        if self.tuner_enabled() {
            self.set_track_tuner(None);
            self.sync_vst_effects();
            self.sync_input_monitor();
            self.status_message = "Tuner closed".into();
            cx.notify();
            return;
        }
        let Some(track) = self
            .tracks
            .get(self.cursor_row)
            .filter(|t| t.accepts_clips())
        else {
            self.status_message = "Select an audio or MIDI track".into();
            cx.notify();
            return;
        };
        let target = track.id;
        let (tap, mut input) = crate::audio::analyzer::tap::Tap::new();
        tap.activate(true);
        self.status_message = format!("Tuner · {} · Play one note or enable MON", track.name);
        self.set_track_tuner(Some(TrackTuner {
            track: target,
            tap,
            hz: 0.,
        }));
        self.sync_vst_effects();
        self.sync_input_monitor();
        cx.notify();
        self.vst_effects.tuner_task = Some(cx.spawn(async move |this, cx| {
            let mut detector = crate::audio::analyzer::tuner::Tuner::default();
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(50))
                    .await;
                let next;
                (detector, input, next) = cx
                    .background_executor()
                    .spawn(async move {
                        let next = detector.poll(&mut input);
                        (detector, input, next)
                    })
                    .await;
                if let Some(hz) = next
                    && this
                        .update(cx, |this, cx| {
                            if let Some(tuner) = &mut this.vst_effects.tuner
                                && tuner.track == target
                                && (tuner.hz - hz).abs() >= 0.005
                            {
                                tuner.hz = hz;
                                cx.notify();
                            }
                        })
                        .is_err()
                {
                    break;
                }
            }
        }));
    }

    fn set_track_tuner(&mut self, next: Option<TrackTuner>) {
        if next.is_none() {
            self.vst_effects.tuner_task = None;
        }
        let previous = std::mem::replace(&mut self.vst_effects.tuner, next);
        for tuner in previous.iter().chain(&self.vst_effects.tuner) {
            if let Some((rev, _)) = self.vst_effects.racks.get_mut(&tuner.track) {
                *rev = u64::MAX;
            }
        }
    }
}
