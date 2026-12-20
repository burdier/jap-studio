//! One immutable page set and its exact PDF from the same LilyPond run.
use super::{DawApp, Meter, Mode, Piano, Score, engrave};
use elevate::musical::{clip::ClipId, model::Pattern};
use gpui::{AppContext, Context, Image};
use std::sync::Arc;

pub(in crate::ui) struct Document {
    pub pages: Vec<Arc<Image>>,
    pub(super) pdf: Vec<u8>,
}

struct Input {
    clip: ClipId,
    pattern: Pattern,
    meter: Meter,
    piano: Option<Piano>,
    bass: bool,
}

#[derive(Default)]
pub(in crate::ui) struct Proof {
    input: Option<Arc<Input>>,
    pub index: usize,
    pub zoom: usize,
    pub document: Option<Result<Arc<Document>, String>>,
}

impl Proof {
    pub(in crate::ui) fn ready(&self) -> Option<&Arc<Document>> {
        self.document.as_ref()?.as_ref().ok()
    }
    pub(super) fn retry(&mut self) {
        self.input = None;
        self.document = None;
    }
}

impl DawApp {
    pub(super) fn sync_proof(&mut self, cx: &mut Context<Self>) {
        let Some(clip) = &self.timeline.midi_clip else {
            return;
        };
        let staff = &mut self.piano_roll.score;
        let meter = staff.meter(self.timeline.meter);
        let proof = &mut staff.proof;
        if let Some(old) = &proof.input {
            if old.clip == clip.id
                && old.meter == meter
                && old.piano == staff.reading.piano
                && old.bass == staff.reading.bass
                && old.pattern == clip.pattern
            {
                return;
            }
            if proof.document.is_none() {
                return;
            }
            if old.clip != clip.id {
                proof.index = 0;
            }
        }
        let input = Arc::new(Input {
            clip: clip.id,
            pattern: clip.pattern.clone(),
            meter,
            piano: staff.reading.piano,
            bass: staff.reading.bass,
        });
        proof.document = None;
        proof.input = Some(input.clone());
        let job = cx.background_spawn(async move {
            let score = Score::project(&input.pattern, input.meter, input.bass, None, input.piano);
            (input, engrave::pages(&score).map(Arc::new))
        });
        cx.spawn(async move |this, cx| {
            let (input, result) = job.await;
            let _ = this.update(cx, |this, cx| {
                let proof = &mut this.piano_roll.score.proof;
                if proof
                    .input
                    .as_ref()
                    .is_some_and(|key| Arc::ptr_eq(key, &input))
                {
                    if let Ok(doc) = &result {
                        proof.index = proof.index.min(doc.pages.len() - 1);
                    }
                    proof.document = Some(result);
                    cx.notify();
                }
            });
        })
        .detach();
    }
    pub(super) fn copy_score_source(&mut self, cx: &mut Context<Self>) {
        let Some(clip) = self.timeline.midi_clip.as_ref() else {
            return;
        };
        let staff = &self.piano_roll.score;
        let score = Score::project(
            &clip.pattern,
            staff.meter(self.timeline.meter),
            staff.reading.bass,
            None,
            staff.reading.piano,
        );
        self.piano_roll.hint = match score.lilypond(false) {
            Ok(source) => {
                cx.write_to_clipboard(gpui::ClipboardItem::new_string(source));
                self.tr("score.copied").into()
            }
            Err(error) => error,
        };
    }

    pub(super) fn export_score(&mut self, cx: &mut Context<Self>) {
        let Some(clip) = self.timeline.midi_clip.as_ref() else {
            return;
        };
        let staff = &self.piano_roll.score;
        let score = Score::project(
            &clip.pattern,
            staff.meter(self.timeline.meter),
            staff.reading.bass,
            None,
            staff.reading.piano,
        );
        let printed = if staff.mode == Mode::Pages
            && staff.proof.input.as_ref().is_some_and(|input| {
                input.clip == clip.id
                    && input.pattern == clip.pattern
                    && input.piano == staff.reading.piano
                    && input.bass == staff.reading.bass
                    && input.meter == score.meter
            }) {
            staff.proof.ready().cloned()
        } else {
            None
        };
        let dir = dirs::document_dir()
            .or_else(dirs::home_dir)
            .unwrap_or_default();
        let prompt = cx.prompt_for_new_path(&dir, Some("score.pdf"));
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(mut path))) = prompt.await else {
                return;
            };
            if path.extension().is_none() {
                path.set_extension("pdf");
            }
            let result = cx
                .background_spawn(async move {
                    if !path.extension().is_some_and(|e| {
                        e.eq_ignore_ascii_case("pdf") || e.eq_ignore_ascii_case("ly")
                    }) {
                        return Err("Choose a .pdf or .ly file".to_string());
                    }
                    if let Some(doc) = printed
                        && path
                            .extension()
                            .is_some_and(|e| e.eq_ignore_ascii_case("pdf"))
                    {
                        std::fs::write(&path, &doc.pdf).map_err(|e| e.to_string())?;
                    } else {
                        engrave::export(&score, &path)?;
                    }
                    Ok(format!("Score → {}", path.display()))
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.piano_roll.hint = result.unwrap_or_else(|error| error);
                cx.notify();
            });
        })
        .detach();
    }
}
