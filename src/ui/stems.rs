//! Local, non-destructive clip separation. Keep the job tied to the source,
//! not to whichever clip happens to be selected when inference finishes.
mod drums;
mod separate;
mod worker;

use super::DawApp;
use crate::audio::{AudioClip, AudioFile};
use elevate::musical::{
    clip::{ClipId, ClipProps},
    track::{Track, TrackId, TrackKind},
};
use gpui::{AppContext, Context, Task};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU8, Ordering::Relaxed},
    },
    time::Duration,
};

#[derive(Default)]
struct Progress {
    percent: AtomicU8,
    cancelled: AtomicBool,
}

pub(super) struct Job {
    progress: Arc<Progress>,
    _task: Task<()>,
}
impl Drop for Job {
    fn drop(&mut self) {
        self.progress.cancelled.store(true, Relaxed);
    }
}
struct Source {
    clip: AudioClip,
    owner: TrackId,
    bpm: f64,
    // Frame indexes in the already processed audio file.
    first: usize,
    len: usize,
    offset: usize,
    whole: bool,
}
impl Source {
    fn matches(&self, current: &AudioClip, track: TrackId, bpm: f64) -> bool {
        let old = &self.clip;
        old.id == current.id
            && self.owner == track
            && self.bpm == bpm
            && Arc::ptr_eq(&old.file, &current.file)
            && old.trim_start == current.trim_start
            && old.trim_len == current.trim_len
            && old.start_beat == current.start_beat
            && old.props == current.props
    }

    fn beat(&self) -> f64 {
        self.clip.start_beat
            + self.offset as f64 / f64::from(self.clip.file.sample_rate) * self.bpm / 60.
    }
}

impl DawApp {
    pub(super) fn stems_button(&self) -> &'static str {
        self.tr(if self.stem_job.is_some() {
            "stems.cancel"
        } else {
            "stems.separate"
        })
    }
    fn stem_source(&self) -> Result<Source, String> {
        let clip = self
            .timeline
            .active_audio()
            .filter(|c| {
                self.timeline.focused_audio == Some(c.id)
                    || self.timeline.selected_audio.contains(&c.id)
            })
            .ok_or("Select an audio clip first")?;
        let owner = self
            .tracks
            .get(clip.track)
            .ok_or("Missing source track")?
            .id;
        let (lo, hi) = self.timeline.sample_editor.visible(clip);
        let selection = self
            .shown_sample()
            .and(self.timeline.sample_editor.selection);
        let (first, end) = self.timeline.sample_editor.span(clip, selection);
        let whole = (first, end) == (lo, hi);
        let rate = clip.file.sample_rate as usize;
        let len = if whole && clip.props.looped {
            (clip.length_seconds() * rate as f64).round() as usize
        } else {
            end - first
        };
        if rate == 0 || first >= end || len < 2 {
            return Err("Select a non-empty section of audio".into());
        }
        if len > (600 * rate).min(28_800_000) {
            return Err("Select a shorter passage (up to 10 minutes at 48 kHz)".into());
        }
        Ok(Source {
            clip: clip.clone(),
            owner,
            bpm: self.timeline.tempo.bpm(),
            first,
            len,
            offset: first - lo,
            whole,
        })
    }

    pub(super) fn toggle_stems(&mut self, cx: &mut Context<Self>) {
        if let Some(job) = &self.stem_job {
            job.progress.cancelled.store(true, Relaxed);
            self.status_message = "Cancelling stem separation…".into();
            cx.notify();
            return;
        }
        let source = match self.stem_source() {
            Ok(s) => s,
            Err(e) => {
                self.status_message = e;
                cx.notify();
                return;
            }
        };
        let folder = self.settings.export.saved.directory.clone();
        let project = self.project.path.clone();
        let progress = Arc::new(Progress::default());
        let signal = progress.clone();
        let name = source.clip.name.clone();
        self.status_message = format!("SCNet · {name} · 0%");
        let work = cx.background_spawn(async move {
            let result = worker::run(&source, folder, project.as_deref(), &signal);
            (source, result)
        });
        let ticker = Arc::downgrade(&progress);
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(250))
                    .await;
                let Some(p) = ticker.upgrade() else { break };
                if p.cancelled.load(Relaxed) {
                    break;
                }
                if this
                    .update(cx, |app, cx| {
                        if app
                            .stem_job
                            .as_ref()
                            .is_some_and(|j| Arc::ptr_eq(&j.progress, &p))
                        {
                            app.status_message =
                                format!("SCNet · {name} · {}%", p.percent.load(Relaxed));
                            cx.notify();
                        }
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        let task = cx.spawn(async move |this, cx| {
            let (source, result) = work.await;
            let _ = this.update(cx, |app, cx| {
                let cancelled = app
                    .stem_job
                    .take()
                    .is_none_or(|job| job.progress.cancelled.load(Relaxed));
                let msg = if cancelled {
                    Err(separate::CANCELLED.to_string())
                } else {
                    result.and_then(|batch| app.install_stems(source, batch, cx))
                };
                app.status_message = msg.unwrap_or_else(|e| format!("Stems · {e}"));
                cx.notify();
            });
        });
        self.stem_job = Some(Job {
            progress,
            _task: task,
        });
        cx.notify();
    }

    fn install_stems(
        &mut self,
        source: Source,
        mut batch: worker::Batch,
        cx: &mut Context<Self>,
    ) -> Result<String, String> {
        let bpm = self.timeline.tempo.bpm();
        let Some(original) = self
            .timeline
            .audio_clips()
            .find(|c| c.id == source.clip.id)
            .filter(|clip| {
                self.tracks
                    .get(clip.track)
                    .is_some_and(|t| source.matches(clip, t.id, bpm))
            })
        else {
            return Err(
                "Source or tempo changed during separation. Select the clip and try again.".into(),
            );
        };
        let first_track = self.tracks.len();
        let source_track = original.track;
        let audition = source.whole
            && !original.props.locked
            && !original.props.muted
            && !self.tracks[source_track].muted
            && !self.frozen_tracks.contains_key(&source.owner);
        let beat = source.beat();
        let names =
            ["stems.drums", "stems.bass", "stems.other", "stems.vocals"].map(|key| self.tr(key));
        let mut tracks = self.tracks.clone();
        let mut levels = self.track_levels.clone();
        let mut pans = self.track_pans.clone();
        let mut sources: Vec<_> = (0..first_track).map(Some).collect();
        for name in names {
            let mut t = Track::new(name, TrackKind::Audio);
            t.muted = !audition;
            tracks.push(t);
            sources.push(None);
            levels.push(self.track_levels[source_track]);
            pans.push(self.track_pans[source_track]);
        }
        let selected = vec![tracks[first_track].id];
        self.commit_history_now("Before stem separation");
        self.commit_track_plan(tracks, sources, levels, pans, selected, true, true, None);
        self.timeline.clear_pointer_selection();
        if audition
            && let Some(clip) = self
                .timeline
                .audio_clips_mut()
                .find(|c| c.id == source.clip.id)
        {
            clip.props.muted = true;
        }
        for (i, file) in batch.files.drain(..).enumerate() {
            self.timeline.insert_audio_clip(AudioClip {
                id: ClipId::fresh(),
                name: format!("{} · {}", source.clip.name, names[i]),
                file,
                processing: Default::default(),
                source_path_override: None,
                track: first_track + i,
                start_beat: beat,
                props: ClipProps {
                    gain_db: source.clip.props.gain_db,
                    ..Default::default()
                },
                trim_start: 0.,
                trim_len: None,
            });
        }
        let midi = batch
            .map
            .take()
            .unwrap_or_else(|| Err("Missing drum map".into()))
            .and_then(|map| {
                self.install_stem_chop(map, beat, format!("Hay Chop · {}", source.clip.name), cx)
            });
        batch.keep();
        let detail = match midi {
            Ok(()) => "Hay Chop MIDI muted".to_owned(),
            Err(e) => format!("Drum MIDI skipped · {e}"),
        };
        self.publish_routing_edit();
        self.refresh_project_dirty();
        self.commit_history_now("Separate stems + Hay Chop MIDI");
        let state = if audition {
            "Source clip muted"
        } else {
            "New tracks muted"
        };
        Ok(format!("4 stems · {state} · {detail}"))
    }
}
