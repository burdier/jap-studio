//! Range and zoom belong to the window. Only confirmed processing enters Loro.
use super::{DawApp, timeline::DragKind};
mod navigation;
mod waveform;
use crate::audio::{
    AudioClip,
    sample_edit::Processing,
    sample_preview::{PreparedSamplePreview, SamplePreview},
};
use elevate::musical::{
    clip::ClipId,
    sample_edit::{Bell, Process, RangeEdit, SampleEdit},
};
use gpui::{AppContext, Bounds, Context, Pixels, Task};
use std::{cell::Cell, rc::Rc, sync::Arc};

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub(super) enum AudioPage {
    #[default]
    Edit,
    Extract,
    Eq,
    Warp,
    Chop,
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub(super) enum SampleTool {
    #[default]
    Select,
    Scissors,
}

struct BatchSampleEditSpec {
    id: ClipId,
    original: Arc<crate::audio::AudioFile>,
    prev_pitch: i8,
    expected: SampleEdit,
    edit: SampleEdit,
}

pub(super) struct ChordDraft {
    id: ClipId,
    file: Arc<crate::audio::AudioFile>,
    visible: (usize, usize),
    pub cuts: Vec<usize>,
    pub dragging: Option<usize>,
}
impl ChordDraft {
    fn append(&self, edit: &mut SampleEdit) {
        for (i, pair) in self.cuts.windows(2).enumerate() {
            edit.ranges.push(RangeEdit {
                first: pair[0],
                end: pair[1],
                op: if i == 0 {
                    Process::ChordStart
                } else {
                    Process::ChordNext
                },
            });
        }
    }
}
#[derive(Default)]
pub(super) struct SampleEditor {
    pub id: Option<ClipId>,
    pub pending: Option<(DragKind, ClipId)>,
    pub tab: AudioPage,
    pub waveform: waveform::WaveCache,
    pub navigating: bool,
    pub overview: Rc<Cell<Bounds<Pixels>>>,
    pub tool: SampleTool,
    pub hover_frame: Option<usize>,
    pub selection: Option<(usize, usize)>,
    pub zoom: Option<(usize, usize)>,
    pub anchor: Option<usize>,
    pub bounds: Rc<Cell<Bounds<Pixels>>>,
    pub draft: Option<Bell>,
    pub chords: Option<ChordDraft>,
    pub tuning: Option<(i8, i8)>,
    pub preview_range: Option<(usize, usize)>,
    pub job: Option<Task<()>>,
    pub audition: Option<SamplePreview>,
    pub listening: Option<Task<()>>,
    pub looping: bool,
}
impl SampleEditor {
    pub fn chord_draft(&self, c: &AudioClip) -> Option<&ChordDraft> {
        self.chords.as_ref().filter(|d| {
            d.id == c.id
                && Arc::ptr_eq(&d.file, &c.file)
                && d.visible == self.visible(c)
                && !c.props.locked
        })
    }
    pub fn visible(&self, c: &AudioClip) -> (usize, usize) {
        let rate = f64::from(c.file.sample_rate);
        let len = c.file.frames.len();
        let first = ((c.trim_start * rate).round() as usize).min(len);
        let end = (((c.trim_start + c.length_seconds()) * rate).round() as usize).clamp(first, len);
        (first, end)
    }
    pub fn span(&self, c: &AudioClip, range: Option<(usize, usize)>) -> (usize, usize) {
        let (lo, hi) = self.visible(c);
        range
            .map(|(a, b)| (a.clamp(lo, hi), b.clamp(lo, hi)))
            .filter(|(a, b)| a < b)
            .unwrap_or((lo, hi))
    }
    pub fn silence(&mut self) {
        self.preview_range = None;
        self.audition = None;
        self.listening = None;
    }
}
impl DawApp {
    pub(in crate::ui) fn analyze_chords(&mut self, cx: &mut Context<Self>) {
        let Some(c) = self.shown_sample() else { return };
        let e = &self.timeline.sample_editor;
        if c.props.locked || e.job.is_some() {
            return;
        }
        let id = c.id;
        let file = c.file.clone();
        let source = file.clone();
        let visible = e.visible(c);
        let (a, b) = e.span(c, e.selection);
        let job = cx.background_spawn(async move {
            crate::audio::chord_slices::boundaries(&source.frames[a..b], source.sample_rate)
        });
        let e = &mut self.timeline.sample_editor;
        e.chords = None;
        e.silence();
        self.status_message = "Searching for chord changes…".into();
        e.job = Some(cx.spawn(async move |this, cx| {
            let result = job.await;
            let _ = this.update(cx, |this, cx| {
                this.timeline.sample_editor.job = None;
                if let Some(c) = this.shown_sample()
                    && c.id == id
                    && Arc::ptr_eq(&c.file, &file)
                    && !c.props.locked
                    && this.timeline.sample_editor.visible(c) == visible
                {
                    match result {
                        Ok(cuts)
                            if cuts.len() - 1 + c.processing.edit.ranges.len()
                                <= SampleEdit::LIMIT =>
                        {
                            let e = &mut this.timeline.sample_editor;
                            e.chords = Some(ChordDraft {
                                id,
                                file,
                                visible,
                                cuts: cuts.into_iter().map(|i| i + a).collect(),
                                dragging: None,
                            });
                            e.zoom = Some((a, b));
                            e.anchor = None;
                            this.status_message =
                                "Drag the markers to adjust slice positions".into();
                        }
                        Ok(_) => {
                            this.status_message = "Too many slices. Select a shorter range".into()
                        }
                        Err(error) => this.status_message = error,
                    }
                }
                cx.notify();
            });
        }));
    }
    pub(in crate::ui) fn apply_chords(&mut self, cx: &mut Context<Self>) {
        let Some(c) = self.shown_sample() else { return };
        let Some(draft) = self.timeline.sample_editor.chord_draft(c) else {
            return;
        };
        let mut edit = c.processing.edit.clone();
        let pitch = c.props.pitch_semitones;
        draft.append(&mut edit);
        self.timeline.sample_editor.silence();
        self.timeline.sample_editor.chords = None;
        self.prepare_sample_edit(edit, pitch, cx);
    }
    pub(in crate::ui) fn sample_operation(&mut self, op: Option<Process>, cx: &mut Context<Self>) {
        let Some(c) = self.shown_sample() else { return };
        let e = &self.timeline.sample_editor;
        let mut edit = c.processing.edit.clone();
        if let Some(op) = op {
            let (first, end) = e.span(c, e.selection);
            if first >= end {
                return;
            }
            edit.ranges.push(RangeEdit { first, end, op });
        } else {
            while edit
                .ranges
                .last()
                .is_some_and(|r| r.op == Process::ChordNext)
            {
                edit.ranges.pop();
            }
            if edit.ranges.pop().is_none() {
                return;
            }
        }
        self.prepare_sample_edit(edit, c.props.pitch_semitones, cx);
    }
    pub(in crate::ui) fn commit_bell(&mut self, bell: Bell, cx: &mut Context<Self>) {
        let Some(c) = self.shown_sample() else { return };
        let mut edit = c.processing.edit.clone();
        edit.bell = bell;
        self.prepare_sample_edit(edit, c.props.pitch_semitones, cx);
    }
    pub(in crate::ui) fn apply_sample_tuning(&mut self, cx: &mut Context<Self>) {
        let Some((semitones, fine)) = self.timeline.sample_editor.tuning.take() else {
            return;
        };
        let Some(c) = self.shown_sample() else { return };
        let mut edit = c.processing.edit.clone();
        edit.fine_cents = fine;
        self.prepare_sample_edit(edit, semitones, cx);
    }
    pub(in crate::ui) fn apply_sample_warp(
        &mut self,
        warp: elevate::musical::sample_edit::WarpSettings,
        cx: &mut Context<Self>,
    ) {
        let Some(c) = self.shown_sample() else { return };
        let mut edit = c.processing.edit.clone();
        edit.warp = warp;
        self.prepare_sample_edit(edit, c.props.pitch_semitones, cx);
    }
    pub(in crate::ui) fn rewarp_audio_clips_for_tempo(&mut self, bpm: f64) {
        use elevate::musical::sample_edit::WarpMode;
        let mut changed = false;
        for clip in self.timeline.audio_clips_mut() {
            if clip.processing.edit.warp.mode == WarpMode::Off {
                continue;
            }
            let original = clip.original_file().clone();
            let edit = clip.processing.edit.clone();
            if let Ok((file, processing)) =
                Processing::prepare_for_bpm(original, edit, clip.props.pitch_semitones, bpm)
            {
                clip.file = file;
                clip.processing = processing;
                changed = true;
            }
        }
        if changed {
            self.publish_clip_edit();
        }
    }
    /// Instantly reverses (or un-reverses) the focused audio clip or selected audio group (`R`).
    pub(in crate::ui) fn reverse_focused_audio_clip(&mut self, cx: &mut Context<Self>) -> bool {
        let target_ids: Vec<ClipId> = if !self.timeline.selected_audio.is_empty() {
            self.timeline.selected_audio.clone()
        } else {
            self.timeline
                .active_audio()
                .filter(|c| Some(c.id) == self.timeline.focused_audio)
                .map(|c| vec![c.id])
                .unwrap_or_default()
        };
        if target_ids.is_empty() {
            return false;
        }
        if self.timeline.sample_editor.job.is_some() {
            self.status_message = "Clip locked or processing in progress".into();
            return true;
        }
        let mut specs = Vec::with_capacity(target_ids.len());
        let mut any_locked = false;
        let mut toggled_off_only = false;
        for c in self
            .timeline
            .audio_clips()
            .filter(|c| target_ids.contains(&c.id))
        {
            if c.props.locked {
                any_locked = true;
                continue;
            }
            let (first, end) = self.timeline.sample_editor.visible(c);
            if first >= end {
                continue;
            }
            let mut edit = c.processing.edit.clone();
            let toggled_off = if edit
                .ranges
                .last()
                .is_some_and(|r| r.op == Process::Reverse && r.first == first && r.end == end)
            {
                edit.ranges.pop();
                true
            } else {
                edit.ranges.push(RangeEdit {
                    first,
                    end,
                    op: Process::Reverse,
                });
                false
            };
            toggled_off_only = toggled_off;
            specs.push(BatchSampleEditSpec {
                id: c.id,
                original: c.original_file().clone(),
                prev_pitch: c.props.pitch_semitones,
                expected: c.processing.edit.clone(),
                edit,
            });
        }
        if specs.is_empty() {
            if any_locked {
                self.status_message = "Clip locked or processing in progress".into();
                return true;
            }
            return false;
        }
        if specs.len() == 1 {
            let spec = specs.pop().unwrap();
            self.prepare_sample_edit_for(
                spec.id,
                spec.original,
                spec.prev_pitch,
                spec.expected,
                spec.edit,
                spec.prev_pitch,
                cx,
            );
            self.status_message = if toggled_off_only {
                "⇄ Clip restored to forward direction".into()
            } else {
                "⇄ Reverse applied to audio clip".into()
            };
            return true;
        }
        self.prepare_batch_sample_edits(specs, cx);
        true
    }

    fn prepare_batch_sample_edits(
        &mut self,
        specs: Vec<BatchSampleEditSpec>,
        cx: &mut Context<Self>,
    ) {
        let project_bpm = self.timeline.tempo.bpm();
        let job = cx.background_spawn(async move {
            specs
                .into_iter()
                .map(|spec| {
                    let result = Processing::prepare_for_bpm(
                        spec.original.clone(),
                        spec.edit,
                        spec.prev_pitch,
                        project_bpm,
                    );
                    (
                        spec.id,
                        spec.original,
                        spec.prev_pitch,
                        spec.expected,
                        result,
                    )
                })
                .collect::<Vec<_>>()
        });
        self.timeline.sample_editor.job = Some(cx.spawn(async move |this, cx| {
            let results = job.await;
            let _ = this.update(cx, |this, cx| {
                this.timeline.sample_editor.job = None;
                let mut applied = 0usize;
                for (id, original, prev_pitch, expected, result) in results {
                    if let (Some(c), Ok((file, processing))) =
                        (this.timeline.audio_clips_mut().find(|c| c.id == id), result)
                        && !c.props.locked
                        && c.props.pitch_semitones == prev_pitch
                        && c.processing.edit == expected
                        && Arc::ptr_eq(c.original_file(), &original)
                    {
                        c.processing = processing;
                        c.file = file;
                        applied += 1;
                    }
                }
                if applied > 0 {
                    this.timeline.sample_editor.silence();
                    this.timeline.mark_history_dirty();
                    this.publish_clip_edit();
                    this.commit_history_now("Reverse audio clips");
                    this.status_message = format!("⇄ Reverse toggled for {applied} audio clips");
                }
                cx.notify();
            });
        }));
    }

    fn prepare_sample_edit(&mut self, edit: SampleEdit, semitones: i8, cx: &mut Context<Self>) {
        let Some(c) = self.shown_sample() else { return };
        if c.props.locked || self.timeline.sample_editor.job.is_some() {
            self.status_message = "Clip locked or processing in progress".into();
            return;
        }
        if c.processing.edit == edit && c.props.pitch_semitones == semitones {
            return;
        }
        let id = c.id;
        let original = c.original_file().clone();
        let previous_pitch = c.props.pitch_semitones;
        let expected = c.processing.edit.clone();
        self.prepare_sample_edit_for(id, original, previous_pitch, expected, edit, semitones, cx);
    }

    #[allow(clippy::too_many_arguments)]
    fn prepare_sample_edit_for(
        &mut self,
        id: ClipId,
        original: Arc<crate::audio::AudioFile>,
        previous_pitch: i8,
        expected: SampleEdit,
        edit: SampleEdit,
        semitones: i8,
        cx: &mut Context<Self>,
    ) {
        let work_file = original.clone();
        let project_bpm = self.timeline.tempo.bpm();
        let job = cx.background_spawn(async move {
            Processing::prepare_for_bpm(work_file, edit, semitones, project_bpm)
        });
        self.timeline.sample_editor.job = Some(cx.spawn(async move |this, cx| {
            let result = job.await;
            let _ = this.update(cx, |this, cx| {
                this.timeline.sample_editor.job = None;
                let found = this.timeline.audio_clips_mut().find(|c| c.id == id);
                match (found, result) {
                    (Some(c), Ok((file, processing)))
                        if !c.props.locked
                            && c.props.pitch_semitones == previous_pitch
                            && c.processing.edit == expected
                            && Arc::ptr_eq(c.original_file(), &original) =>
                    {
                        c.props.pitch_semitones = semitones;
                        c.processing = processing;
                        c.file = file;
                        let resume = this.shown_sample().is_some_and(|c| c.id == id)
                            && this
                                .timeline
                                .sample_editor
                                .audition
                                .as_ref()
                                .is_some_and(|a| a.finished() == Ok(false) && !a.paused());
                        this.timeline.sample_editor.silence();
                        this.publish_clip_edit();
                        if resume {
                            this.listen_sample(cx)
                        }
                    }
                    (_, Err(error)) => this.status_message = error,
                    _ => {
                        this.status_message =
                            "Clip changed during preparation; apply the edit again".into()
                    }
                }
                cx.notify();
            });
        }));
    }
    pub(in crate::ui) fn listen_sample(&mut self, cx: &mut Context<Self>) {
        let Some(c) = self.shown_sample() else { return };
        let editor = &self.timeline.sample_editor;
        let draft = editor.chord_draft(c);
        let (a, b) = draft
            .map(|d| (d.cuts[0], *d.cuts.last().unwrap()))
            .unwrap_or_else(|| editor.span(c, editor.selection));
        let preview_edit = draft.map(|d| {
            let mut edit = c.processing.edit.clone();
            d.append(&mut edit);
            (c.original_file().clone(), edit, c.props.pitch_semitones)
        });
        let e = &mut self.timeline.sample_editor;
        if e.listening.take().is_some() {
            return;
        }
        if let Some(play) = &e.audition
            && play.finished() == Ok(false)
            && e.preview_range == Some((a, b))
        {
            play.set_paused(!play.paused());
            return;
        }
        e.silence();
        let Some(c) = self.shown_sample() else { return };
        let e = &self.timeline.sample_editor;
        let file = c.file.clone();
        let id = c.id;
        let looping = e.looping;
        let gain = c.props.gain_linear();
        let config = self.settings.audio.saved.clone();
        let project_bpm = self.timeline.tempo.bpm();
        let job = cx.background_spawn(async move {
            let file = match preview_edit {
                Some((original, edit, pitch)) => {
                    Processing::prepare_for_bpm(original, edit, pitch, project_bpm)?.0
                }
                None => file,
            };
            let mut frames = file.frames[a..b].to_vec();
            for v in frames.iter_mut().flatten() {
                *v *= gain
            }
            PreparedSamplePreview::from_frames(frames, file.sample_rate, &config, looping)
        });
        self.timeline.sample_editor.listening = Some(cx.spawn(async move |this, cx| {
            let stream = job.await;
            let _ = this.update(cx, |this, cx| {
                this.timeline.sample_editor.listening = None;
                if this.shown_sample().is_some_and(|c| c.id == id) {
                    match stream.and_then(|s| s.start(90)) {
                        Ok(play) => {
                            play.set_looping(this.timeline.sample_editor.looping);
                            this.timeline.sample_editor.preview_range = Some((a, b));
                            this.timeline.sample_editor.audition = Some(play)
                        }
                        Err(e) => this.status_message = e,
                    }
                }
                cx.notify();
            });
        }));
    }
}
