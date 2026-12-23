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
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

pub(in crate::ui) struct TrackTuner {
    pub track: TrackId,
    effect: Arc<Effect>,
    hz: Arc<AtomicU64>,
}
impl TrackTuner {
    pub(in crate::ui) fn reading(&self) -> String {
        let hz = f64::from_bits(self.hz.load(Ordering::Relaxed));
        let pitch = 69. + 12. * (hz / 440.).log2();
        let key = pitch.round();
        if !key.is_finite() || !(0.0..=127.0).contains(&key) {
            return "No pitch".into();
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
        const CLASS: &str = "2046504473616C636E75545300000000";
        if self.tuner_enabled() {
            self.set_track_tuner(None);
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
            return;
        };
        let target = track.id;
        let config = self.settings.audio.saved.clone();
        let expected = config.clone();
        self.status_message = format!("Opening StompTuner · {}", track.name);
        let work = cx.background_spawn(async move {
            let plugin = elevate::catalog::plugins::discover_instruments()
                .into_iter()
                .find(|p| !p.bridged && p.name.eq_ignore_ascii_case("StompTuner"))
                .ok_or("Install StompTuner.vst3 in a Linux VST3 folder")?;
            let effect = Effect::prepare(&plugin.bundle, CLASS, &config)?;
            let hz = effect.editor.watch_parameter("Frequency")?;
            Ok::<_, String>(TrackTuner {
                track: target,
                effect,
                hz,
            })
        });
        self.vst_effects.tuner_task = Some(cx.spawn(async move |this, cx| {
            let result = work.await;
            let observed = this.update(cx, |this, cx| {
                match result {
                    Ok(tuner)
                        if this.settings.audio.saved == expected
                            && this.tracks.iter().any(|t| t.id == target) =>
                    {
                        this.set_track_tuner(Some(tuner));
                        this.status_message = "Tuner active".into();
                    }
                    Ok(_) => this.status_message = "Tuner target changed".into(),
                    Err(e) => this.status_message = format!("StompTuner · {e}"),
                }
                cx.notify();
                let observed = this.vst_effects.tuner.as_ref().map(|t| t.hz.clone());
                if observed.is_none() {
                    this.vst_effects.tuner_task = None;
                }
                observed
            });
            let Ok(Some(hz)) = observed else {
                return;
            };
            let mut last = 0;
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(75))
                    .await;
                let next = hz.load(Ordering::Relaxed);
                if next != last && this.update(cx, |_, cx| cx.notify()).is_err() {
                    break;
                }
                last = next;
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
