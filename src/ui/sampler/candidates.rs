//! A search belongs to one sampler, source and cut. Audition never edits the project.
use crate::{
    audio::{
        drum_candidates::{self, Matches, pad_range, render_hit},
        sample_preview::PreparedSamplePreview,
    },
    instruments::sampler::{SampleAsset, Sampler},
    ui::DawApp,
};
use elevate::{
    devices::sampler::{END, START, SamplerParams, chop::Chop},
    musical::model::InstrumentId,
    paths::{AppPaths, PathGroup},
};
use gpui::{AppContext, Context, Task};
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc, Weak,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};

#[derive(Clone)]
struct Query {
    owner: InstrumentId,
    source: Weak<SampleAsset>,
    pad: usize,
    start: f32,
    end: f32,
    chop: Option<Chop>,
}

#[derive(Default)]
pub(in crate::ui) struct DrumSearch {
    pub(super) pad: usize,
    query: Option<Query>,
    search: Option<Task<()>>,
    abort: Arc<AtomicBool>,
    preview: Option<Task<()>>,
    pub(super) result: Matches,
    pub(super) selected: usize,
    pub(super) message: String,
    // Undo/redo can reconstruct the sample allocation. Key by the derived WAV.
    originals: std::collections::HashMap<PathBuf, PathBuf>,
}

impl Drop for DrumSearch {
    fn drop(&mut self) {
        self.abort.store(true, Ordering::Relaxed);
    }
}

impl DrumSearch {
    pub(super) fn clear(&mut self) {
        self.abort.store(true, Ordering::Relaxed);
        self.search = None;
        self.preview = None;
        self.query = None;
        self.message.clear();
        self.result = Matches::default();
        self.selected = 0;
        self.pad = 0;
    }
    pub(super) fn searching(&self) -> bool {
        self.search.is_some()
    }
    pub(super) fn listening(&self) -> bool {
        self.preview.is_some()
    }
    pub(super) fn current(&self, app: &DawApp) -> bool {
        let p = &app.sampler.params;
        self.query.as_ref().is_some_and(|q| {
            q.owner == app.active_sampler_id
                && app.tracks.get(app.cursor_row).and_then(|t| t.instrument) == Some(q.owner)
                && q.pad == self.pad
                && q.start == p.get(START)
                && q.end == p.get(END)
                && q.chop == p.chop
                && app
                    .sampler
                    .asset
                    .as_ref()
                    .is_some_and(|src| q.source.as_ptr() == Arc::as_ptr(src))
        })
    }
    pub(super) fn restore_source(&self, app: &DawApp) -> Option<&Path> {
        self.originals
            .get(&app.sampler.asset.as_ref()?.source)
            .map(PathBuf::as_path)
    }
}

impl DawApp {
    pub(super) fn select_drum_pad(&mut self, pad: usize) {
        let drums = &mut self.sampler_ui.drums;
        if drums.pad != pad {
            drums.clear();
            drums.pad = pad;
        }
        drums.preview = None;
    }

    pub(super) fn find_drum_candidates(&mut self, cx: &mut Context<Self>) {
        let Some(asset) = self.sampler.asset.clone() else {
            self.status_message = "Load a sample first, then select a hit".into();
            return;
        };
        let p = self.sampler.params.clone();
        let pad = self.sampler_ui.drums.pad.min(p.active_cuts().count());
        let mut roots = self.explorer.view.read(cx).library_roots().to_vec();
        let cancel = self.sampler_ui.drums.searching() && self.sampler_ui.drums.current(self);
        let drums = &mut self.sampler_ui.drums;
        drums.clear();
        drums.pad = pad;
        if cancel {
            return;
        }
        drums.query = Some(Query {
            owner: self.active_sampler_id,
            source: Arc::downgrade(&asset),
            pad,
            start: p.get(START),
            end: p.get(END),
            chop: p.chop,
        });
        drums.abort = Arc::default();
        let abort = drums.abort.clone();
        let work = cx.background_spawn(async move {
            roots.extend(AppPaths::effective_paths(PathGroup::Samples));
            drum_candidates::search(roots, &asset, &p, pad, &abort)
        });
        drums.search = Some(cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |app, cx| {
                if !app.sampler_ui.drums.current(app) {
                    app.sampler_ui.drums.clear();
                    return;
                }
                let state = &mut app.sampler_ui.drums;
                state.search = None;
                match result {
                    Ok(found) => {
                        state.result = found;
                        app.listen_candidate(0, cx);
                    }
                    Err(message) => state.message = message,
                }
                cx.notify();
            });
        }));
    }

    pub(super) fn listen_candidate(&mut self, step: isize, cx: &mut Context<Self>) {
        let Some(asset) = self.sampler.asset.clone() else {
            return;
        };
        if !self.sampler_ui.drums.current(self) {
            return;
        }
        let state = &mut self.sampler_ui.drums;
        let n = state.result.files.len();
        if n == 0 {
            return;
        }
        let playing = state.preview.take().is_some();
        if step == 0 && playing {
            return;
        }
        state.selected = (state.selected as isize + step).rem_euclid(n as isize) as usize;
        let path = state.result.files[state.selected].clone();
        let params = self.sampler.params.clone();
        let pad = state.pad;
        let audio = self.settings.audio.saved.clone();
        let job = cx.background_spawn(async move {
            let mut frames = render_hit(&asset, pad_range(&asset, &params, pad)?, &path)?;
            if params.reverse {
                frames.reverse();
            }
            PreparedSamplePreview::from_frames(frames, asset.file.sample_rate, &audio, false)
        });
        state.preview = Some(cx.spawn(async move |this, cx| {
            let result = job.await;
            let Ok(Some(stream)) = this.update(cx, |app, cx| {
                if !app.sampler_ui.drums.current(app) {
                    app.sampler_ui.drums.preview = None;
                    return None;
                }
                match result.and_then(|p| p.start(80)) {
                    Ok(stream) => Some(stream),
                    Err(e) => {
                        app.status_message = e;
                        app.sampler_ui.drums.preview = None;
                        cx.notify();
                        None
                    }
                }
            }) else {
                return;
            };
            while matches!(stream.finished(), Ok(false)) {
                cx.background_executor()
                    .timer(Duration::from_millis(40))
                    .await;
            }
            let _ = this.update(cx, |app, cx| {
                app.sampler_ui.drums.preview = None;
                cx.notify();
            });
        }));
    }

    pub(super) fn swap_drum_pad(&mut self, restore: bool, cx: &mut Context<Self>) {
        if self.project_busy() {
            self.status_message = "Wait for the current edit to finish".into();
            return;
        }
        let Some(asset) = self.sampler.asset.clone() else {
            return;
        };
        let state = &self.sampler_ui.drums;
        let path = if restore {
            state.restore_source(self).map(Path::to_owned)
        } else if state.current(self) {
            state.result.files.get(state.selected).cloned()
        } else {
            None
        };
        let Some(path) = path else {
            return;
        };
        let owner = self.active_sampler_id;
        let source = state
            .restore_source(self)
            .unwrap_or(&asset.source)
            .to_owned();
        let params = self.sampler.params.clone();
        let before = params.clone();
        let pad = state.pad;
        let input = asset.clone();
        let project = self.project.path.clone();
        self.sampler_ui.drums.preview = None;
        self.sampler_ui.busy = true;
        self.status_message = if restore {
            "Restoring original sample…"
        } else {
            "Preparing a copy with the new hit…"
        }
        .into();
        let work = cx.background_spawn(async move {
            let target = if restore {
                path
            } else {
                replace_hit(&input, &params, pad, &path, project.as_deref())?
            };
            let asset = SampleAsset::load(&target)?;
            let engine = Sampler::prepare(asset.clone(), params)?;
            Ok::<_, String>((asset, engine))
        });
        self.sampler_ui.task = Some(cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |app, cx| {
                app.sampler_ui.busy = false;
                app.sampler_ui.task = None;
                if app.active_sampler_id != owner
                    || app.sampler.params != before
                    || app
                        .sampler
                        .asset
                        .as_ref()
                        .is_none_or(|a| !Arc::ptr_eq(a, &asset))
                    || app.tracks.get(app.cursor_row).and_then(|t| t.instrument) != Some(owner)
                    || app.sampler_ui.drums.pad != pad
                {
                    app.status_message = "Pad changed · kept the original".into();
                } else {
                    match result {
                        Ok((asset, engine)) => {
                            let state = &mut app.sampler_ui.drums;
                            state.clear();
                            state.pad = pad;
                            if !restore {
                                state.originals.insert(asset.source.clone(), source);
                            }
                            app.sampler.install(asset, engine);
                            app.track_revision = app.track_revision.wrapping_add(1);
                            app.publish_routing_edit();
                            app.commit_history_now(if restore {
                                "Restore Hay Chop source"
                            } else {
                                "Replace Hay Chop hit"
                            });
                            app.status_message = if restore {
                                "Original sample restored"
                            } else {
                                "Hit replaced in a copy · cuts and MIDI kept"
                            }
                            .into();
                        }
                        Err(e) => app.status_message = e,
                    }
                }
                if app.sampler_ui.pending {
                    app.prepare_sampler(cx);
                }
                cx.notify();
            });
        }));
    }
}

fn replace_hit(
    source: &SampleAsset,
    params: &SamplerParams,
    pad: usize,
    path: &Path,
    project: Option<&Path>,
) -> Result<PathBuf, String> {
    let range = pad_range(source, params, pad)?;
    let replacement = render_hit(source, range.clone(), path)?;
    let mut frames = source.file.frames.clone();
    let target = &mut frames[range];
    target.fill([0.; 2]);
    target[..replacement.len()].copy_from_slice(&replacement);
    let dir = if let Some(parent) = project.and_then(Path::parent) {
        parent.join("Samples")
    } else {
        dirs::data_local_dir()
            .ok_or("Choose a project folder first")?
            .join("jap-studio/samples")
    };
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let file = dir.join(format!("Hay Chop - Pad {} - {stamp}.wav", pad + 1));
    crate::ui::clip_actions::write_new_wav_f32(&file, source.file.sample_rate, &frames)?;
    if let Err(err) = crate::audio::sampler::append_snap_map(&file, source, params) {
        let _ = std::fs::remove_file(&file);
        return Err(err);
    }
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::AudioFile;
    use crate::ui::clip_actions::write_wav_f32;

    #[test]
    fn search_uses_sound_and_swap_keeps_source_and_neighbour_pads() {
        let folder = std::env::temp_dir().join(format!(
            "jap-match-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&folder).unwrap();
        let one_shot = |hz: f32, volume: f32| -> Vec<[f32; 2]> {
            (0..4800)
                .map(|i| {
                    let t = i as f32 / 48000.;
                    [volume * (std::f32::consts::TAU * hz * t).sin() * (-35. * t).exp(); 2]
                })
                .collect()
        };
        let source = folder.join("loop.wav");
        let original = [
            one_shot(6000., 0.5),
            one_shot(75., 0.4),
            one_shot(1500., 0.7),
        ]
        .concat();
        let similar = folder.join("unnamed.wav");
        write_wav_f32(&source, 48000, &original).unwrap();
        write_wav_f32(&similar, 48000, &one_shot(70., 0.2)).unwrap();
        write_wav_f32(&folder.join("kick.wav"), 48000, &one_shot(9000., 0.7)).unwrap();
        std::fs::write(folder.join("damaged.wav"), b"broken").unwrap();
        let asset = SampleAsset::load(&source).unwrap();
        let mut params = SamplerParams::new_chop();
        let chop = params.chop.as_mut().unwrap();
        chop.snap = false;
        chop.replace([100. / 3., 200. / 3.]);
        let found = drum_candidates::search(
            vec![folder.clone()],
            &asset,
            &params,
            1,
            &AtomicBool::new(false),
        )
        .unwrap();
        assert_eq!(found.analyzed, 2);
        assert_eq!(found.files[0], similar);
        let rendered = replace_hit(
            &asset,
            &params,
            1,
            &similar,
            Some(&folder.join("test.loro")),
        )
        .unwrap();
        let output = AudioFile::decode(&rendered).unwrap().frames;
        assert_eq!(AudioFile::decode(&source).unwrap().frames, original);
        assert_eq!(output.len(), original.len());
        assert_eq!(output[..4800], original[..4800]);
        assert_eq!(output[9600..], original[9600..]);
        assert_ne!(output[4800..9600], original[4800..9600]);
        // After the swap the new tail can move the next pad's zero crossing.
        // Loading the derived WAV must preserve the exact original boundaries.
        params.chop.as_mut().unwrap().snap = true;
        let copied = replace_hit(
            &asset,
            &params,
            1,
            &similar,
            Some(&folder.join("test.loro")),
        )
        .unwrap();
        let reload = SampleAsset::load(&copied).unwrap();
        assert_eq!(
            pad_range(&reload, &params, 2),
            pad_range(&asset, &params, 2)
        );
        let mut moved = params.clone();
        moved.chop.as_mut().unwrap().move_to(1, 75.);
        assert!(pad_range(&reload, &moved, 2).unwrap().start > 10_600);
        std::fs::remove_dir_all(folder).unwrap();
    }
}
