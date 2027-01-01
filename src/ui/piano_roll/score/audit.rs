//! Explicit full-clip check off the UI thread. External source text is never executed.
use super::{AppContext, Arc, ClipId, Context, DawApp, Meter, Reading, Score, engrave};
use elevate::musical::{
    fidelity::{self, Comparison},
    lilypond,
    model::Pattern,
};
use gpui::{ClipboardItem, PathPromptOptions};
use std::{io::Read, path::Path};

struct Input {
    clip: ClipId,
    pattern: Pattern,
    meter: Meter,
    reading: Reading,
}
#[derive(Default)]
pub(in crate::ui) struct Audit {
    input: Option<Arc<Input>>,
    pub open: bool,
    pub report: Option<Result<Report, String>>,
}
pub(in crate::ui) struct Report {
    pub label: String,
    pub summary: String,
    pub exact: bool,
    details: String,
}
impl Audit {
    pub(super) fn invalidate(&mut self, id: ClipId, p: &Pattern, m: Meter, r: Reading) {
        if self
            .input
            .as_ref()
            .is_some_and(|a| a.clip != id || a.meter != m || a.reading != r || a.pattern != *p)
        {
            *self = Self::default();
        }
    }
    pub(in crate::ui) fn pending(&self) -> bool {
        self.input.is_some() && self.report.is_none()
    }
}
fn reference(path: &Path, pattern: &Pattern) -> Result<Comparison, String> {
    let source = pattern
        .original_lilypond()
        .ok_or("No original LilyPond source")?;
    let mut data = Vec::new();
    let f = std::fs::File::open(path).map_err(|e| e.to_string())?;
    if !f.metadata().map_err(|e| e.to_string())?.is_file() {
        return Err("Choose a regular MIDI file".into());
    }
    f.take(16_777_217)
        .read_to_end(&mut data)
        .map_err(|e| e.to_string())?;
    if data.len() > 16_777_216 {
        return Err("Reference MIDI exceeds 16 MiB".into());
    }
    let notes = fidelity::midi(&data)?;
    let parsed = lilypond::parse(source, "Reference")?;
    let imported = parsed
        .parts
        .iter()
        .flat_map(|p| fidelity::events(&p.pattern))
        .collect::<Vec<_>>();
    Ok(fidelity::compare(&notes, &imported))
}
fn check(input: &Input, path: Option<&Path>) -> Result<Report, String> {
    let p = &input.pattern;
    let (label, check) = if let Some(path) = path {
        ("Import · all parts vs reference MIDI", reference(path, p)?)
    } else {
        let s = Score::read(p, input.meter, None, input.reading);
        (
            if input.reading.performance.is_some() {
                "Performance · original vs written timing"
            } else {
                "Render · clip vs LilyPond MIDI"
            },
            fidelity::compare(&fidelity::events(p), &engrave::audit(&s)?),
        )
    };
    let mut summary = check.summary();
    if let Some(&(tick, pitch, duration)) = check.missing.first().or_else(|| check.extra.first()) {
        let side = if check.missing.is_empty() {
            "Extra"
        } else {
            "Expected"
        };
        summary.push_str(&format!(
            " · {side} MIDI {pitch} at tick {tick} for {duration} ticks"
        ));
    }
    let mut details = format!(
        "{label}\nPitch, start and duration only. Layout, expression and tempo are unverified.\n"
    );
    details.push_str(&check.details(input.meter.ticks_per_bar()));
    Ok(Report {
        label: format!(
            "{} {}/{}",
            if path.is_some() { "Import" } else { "Render" },
            check.exact,
            check.expected
        ),
        summary: format!("{label} · {summary}"),
        exact: check.matches_all(),
        details,
    })
}
impl DawApp {
    pub(super) fn check_score(&mut self, external: bool, cx: &mut Context<Self>) {
        let Some(clip) = &self.timeline.midi_clip else {
            return;
        };
        let staff = &mut self.piano_roll.score;
        if staff.audit.pending() {
            return;
        }
        let input = Arc::new(Input {
            clip: clip.id,
            pattern: clip.pattern.clone(),
            meter: staff.meter(self.timeline.meter),
            reading: staff.reading,
        });
        staff.audit = Audit {
            input: Some(input.clone()),
            open: true,
            report: None,
        };
        let prompt = external.then(|| {
            cx.prompt_for_paths(PathPromptOptions {
                files: true,
                directories: false,
                multiple: false,
                prompt: Some("Choose original score MIDI".into()),
            })
        });
        cx.spawn(async move |this, cx| {
            let path = if let Some(p) = prompt {
                p.await
                    .ok()
                    .and_then(Result::ok)
                    .flatten()
                    .and_then(|v| v.into_iter().next())
            } else {
                None
            };
            let key = input.clone();
            let result = cx
                .background_spawn(async move {
                    if external && path.is_none() {
                        return Err("Reference MIDI not selected".into());
                    }
                    check(&input, path.as_deref())
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                let audit = &mut this.piano_roll.score.audit;
                if audit.input.as_ref().is_some_and(|i| Arc::ptr_eq(i, &key)) {
                    audit.report = Some(result);
                    cx.notify();
                }
            });
        })
        .detach();
    }
    pub(super) fn copy_audit(&mut self, original: bool, cx: &mut Context<Self>) {
        let text = if original {
            self.timeline
                .midi_clip
                .as_ref()
                .and_then(|c| c.pattern.original_lilypond())
        } else {
            self.piano_roll
                .score
                .audit
                .report
                .as_ref()
                .and_then(|r| r.as_ref().ok())
                .map(|r| r.details.as_str())
        };
        if let Some(text) = text {
            cx.write_to_clipboard(ClipboardItem::new_string(text.to_string()));
            self.piano_roll.hint = "Copied to clipboard".into();
        }
    }
}
