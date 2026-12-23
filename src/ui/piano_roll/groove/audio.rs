//! Decode and analyze off the UI and audio threads. Completion only adds a
//! library entry, even when the user has selected a different clip meanwhile.
use crate::{
    audio::{
        AudioFile,
        groove::{self, Focus},
    },
    ui::DawApp,
};
use gpui::{AppContext, Context, PathPromptOptions};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

enum Source {
    File(PathBuf),
    Range(Arc<AudioFile>, String, usize, usize),
}

impl DawApp {
    pub(in crate::ui) fn pick_groove_audio(&mut self, cx: &mut Context<Self>) {
        if self.piano_roll.groove.job.is_some() {
            return;
        }
        let prompt = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(self.tr("groove.extract_audio").into()),
        });
        self.piano_roll.groove.job = Some(cx.spawn(async move |this, cx| {
            let result = prompt.await;
            let _ = this.update(cx, |this, cx| {
                this.piano_roll.groove.job = None;
                match result {
                    Ok(Ok(Some(paths))) => this.drop_groove_audio(&paths, cx),
                    Ok(Ok(None)) => {}
                    _ => this.groove_message(this.tr("groove.audio_error").into()),
                }
                cx.notify();
            });
        }));
    }

    pub(in crate::ui) fn drop_groove_audio(&mut self, paths: &[PathBuf], cx: &mut Context<Self>) {
        let [path] = paths else {
            self.groove_message(self.tr("groove.audio_error").into());
            return;
        };
        self.analyze_groove_audio(Source::File(path.clone()), self.piano_roll.groove.focus, cx);
    }

    pub(in crate::ui) fn extract_clip_groove(
        &mut self,
        use_selection: bool,
        focus: Focus,
        cx: &mut Context<Self>,
    ) {
        let Some(clip) = self.timeline.active_audio() else {
            return;
        };
        let editor = &self.timeline.sample_editor;
        let range = if use_selection && self.shown_sample().is_some() {
            editor.selection
        } else {
            None
        };
        let (a, b) = editor.span(clip, range);
        self.analyze_groove_audio(
            Source::Range(clip.file.clone(), clip.name.clone(), a, b),
            focus,
            cx,
        );
    }

    fn groove_message(&mut self, message: String) {
        self.status_message = message.clone();
        self.piano_roll.hint = message;
    }

    fn analyze_groove_audio(&mut self, source: Source, focus: Focus, cx: &mut Context<Self>) {
        let pool = &self.piano_roll.groove;
        if pool.job.is_some() {
            return;
        }
        let (grid, bars) = (pool.grid, pool.bars);
        let meter = self.timeline.meter;
        let tempo = self.timeline.tempo.bpm();
        let failure = self.tr(match focus {
            Focus::Kit => "groove.audio_error",
            Focus::Hats => "groove.hats_error",
            Focus::Kick => "groove.kick_error",
            Focus::Snare => "groove.snare_error",
        });
        let tag = match focus {
            Focus::Kit => "♪",
            Focus::Hats => "Hi-hats",
            Focus::Kick => self.tr("groove.kick"),
            Focus::Snare => self.tr("groove.snare"),
        };
        self.groove_message(self.tr("groove.analyzing").into());
        let work = cx.background_spawn(async move {
            let (file, name, a, b) = match source {
                Source::File(path) => {
                    let file = AudioFile::decode_bounded(&path, Some(groove::MAX_SECONDS))?;
                    let end = file.frames.len();
                    let name = Path::new(&file.name)
                        .file_stem()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned();
                    (Arc::new(file), name, 0, end)
                }
                Source::Range(file, name, a, b) => (file, name, a, b),
            };
            let data = file.frames.get(a..b).ok_or_else(|| failure.to_string())?;
            groove::analyze(
                focus,
                &format!("{tag} {name}"),
                data,
                file.sample_rate,
                meter,
                tempo,
                bars,
                grid,
            )
            .ok_or_else(|| failure.to_string())
        });
        self.piano_roll.groove.job = Some(cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                this.piano_roll.groove.job = None;
                let msg = match result.and_then(|a| {
                    let swing = a
                        .template
                        .swing()
                        .map_or_else(|| "—".to_string(), |v| format!("{v}%"));
                    let summary = format!(
                        "Groove Pool · {} · {} {} · {:.1} BPM · {} {} · Swing {swing}",
                        a.template.name,
                        this.tr("groove.bars"),
                        a.bars,
                        a.bpm,
                        a.hits,
                        this.tr("groove.hits")
                    );
                    this.piano_roll
                        .groove
                        .update(Some(Arc::new(a.template)), None)?;
                    Ok(summary)
                }) {
                    Ok(summary) => summary,
                    Err(err) => format!("Groove Pool · {err}"),
                };
                this.groove_message(msg);
                cx.notify();
            });
        }));
        cx.notify();
    }
}
