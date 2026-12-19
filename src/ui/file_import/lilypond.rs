//! One import publishes a complete arrangement addition, including all piano routes.
use super::{DawApp, EntryKind, MidiClip, Track, TrackKind, UNITY_LEVEL};
use crate::instruments::Piano;
use elevate::musical::lilypond::{self, Imported};
use gpui::{AppContext, Context, PathPromptOptions};
use std::{
    io::Read,
    path::{Path, PathBuf},
};

fn read_score(path: &Path) -> Result<Imported, String> {
    if EntryKind::for_file(path) != EntryKind::LilyPond {
        return Err("Choose a LilyPond file (.ly)".into());
    }
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut source = String::new();
    file.take(lilypond::MAX_BYTES as u64 + 1)
        .read_to_string(&mut source)
        .map_err(|e| e.to_string())?;
    let title = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("LilyPond");
    lilypond::parse(&source, title)
}

impl DawApp {
    pub(in crate::ui) fn lilypond_command(
        &mut self,
        command: &str,
        cx: &mut Context<Self>,
    ) -> bool {
        if command.split_whitespace().next() != Some("lilypond.import") {
            return false;
        }
        if self.project_busy() {
            self.status_message = "Wait for the current import or recording to finish".into();
            return true;
        }
        let beat = self.timeline.edit_beat();
        match elevate::actions::tokenize(command).as_deref() {
            Ok([_]) => {
                let prompt = cx.prompt_for_paths(PathPromptOptions {
                    files: true,
                    directories: false,
                    multiple: false,
                    prompt: None,
                });
                self.import_task = Some(cx.spawn(async move |this, cx| {
                    let selected = prompt.await;
                    let _ = this.update(cx, |this, cx| {
                        this.import_task = None;
                        match selected {
                            Ok(Ok(Some(paths))) => {
                                if let Some(path) = paths.into_iter().next() {
                                    this.import_lilypond(path, beat, cx);
                                }
                            }
                            Ok(Ok(None)) => {}
                            _ => {
                                this.status_message =
                                    "Could not open the LilyPond file picker".into()
                            }
                        }
                        cx.notify();
                    });
                }));
            }
            Ok([_, path]) => self.import_lilypond(path.into(), beat, cx),
            _ => self.status_message = "Usage: lilypond.import \"path/to/score.ly\"".into(),
        }
        true
    }

    pub(in crate::ui) fn import_lilypond(
        &mut self,
        path: PathBuf,
        beat: f64,
        cx: &mut Context<Self>,
    ) {
        if self.project_busy() {
            self.status_message = "Wait for the current import or recording to finish".into();
            cx.notify();
            return;
        }
        self.status_message = format!("Reading LilyPond · {}", path.display());
        let work = cx.background_spawn(async move { read_score(&path) });
        self.import_task = Some(cx.spawn(async move |this, cx| {
            let score = work.await;
            let _ = this.update(cx, |this, cx| {
                this.import_task = None;
                this.status_message = match score.and_then(|score| this.install_score(score, beat))
                {
                    Ok((parts, notes)) => format!("LilyPond · {parts} × Hay Piano · {notes} notes"),
                    Err(message) => format!("LilyPond · {message}"),
                };
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn install_score(&mut self, score: Imported, beat: f64) -> Result<(usize, usize), String> {
        if self.project_busy() {
            return Err("Project busy, please retry".into());
        }
        let start = self.tracks.len();
        let count = score.parts.len();
        if start + count > 256 {
            return Err("Arrangement supports up to 256 tracks".into());
        }
        let Some(first) = score.parts.first().map(|p| p.instrument) else {
            return Err("No parts".into());
        };
        let mut tracks = self.tracks.clone();
        let mut sources: Vec<_> = (0..start).map(Some).collect();
        let mut levels = self.track_levels.clone();
        let mut pans = self.track_pans.clone();
        let mut clips = Vec::with_capacity(count);
        let mut notes = 0;
        for part in score.parts {
            let mut track = Track::new(part.name.clone(), TrackKind::Synth);
            let mut piano = Piano::new_with_id(part.instrument);
            piano.configure_audio(self.settings.audio.saved.clone());
            self.piano_instances.insert(part.instrument, piano);
            track.instrument = Some(part.instrument);
            let mut clip = MidiClip::new(part.name, tracks.len(), beat, part.pattern);
            clip.score_setup.manual = Some(part.reading);
            notes += clip.pattern.notes().len();
            clips.push(clip);
            tracks.push(track);
            sources.push(None);
            levels.push(UNITY_LEVEL);
            pans.push(50);
        }
        if start == 0 {
            if let Some(meter) = score.meter {
                self.set_meter(meter.numerator(), meter.denominator());
            }
            if let Some(tempo) = score.tempo {
                self.set_tempo(tempo.bpm());
            }
        }
        self.commit_track_plan(tracks, sources, levels, pans, Vec::new(), true, true, None);
        self.activate_piano(first);
        self.timeline.selected_audio.clear();
        for clip in clips.into_iter().rev() {
            self.timeline.insert_midi_clip(clip);
        }
        self.timeline.set_edit_beat(beat);
        if self.piano_roll.open {
            self.open_piano_roll();
        }
        self.sync_roll_cursor_from_timeline();
        self.sync_midi_focus();
        self.publish_clip_edit();
        self.timeline.mark_history_dirty();
        self.commit_history_now("Import LilyPond");
        Ok((count, notes))
    }
}
