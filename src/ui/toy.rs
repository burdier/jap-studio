//! Hey Toy owns its draft and preview independently of the editor. Only Keep commits a track to the project.
use crate::{
    audio::{
        piano::VoiceSource,
        sample_preview::{PreparedSamplePreview, SamplePreview},
    },
    instruments::Piano,
    ui::{DawApp, workspace_focus::Panel},
};
use elevate::musical::{
    clip::MidiClip,
    model::InstrumentId,
    time::Meter,
    toy::{Feel, Recipe, Sketch},
    track::{Track, TrackKind},
};
use gpui::{AppContext, Context, Task};

#[derive(Clone, Copy)]
pub(in crate::ui) enum Edit {
    Open,
    Pad(Feel),
    Pin,
    Next,
    Back,
    Listen,
    Keep,
}

pub(in crate::ui) struct Toy {
    pub feel: Feel,
    pub take: u32,
    pub knobs: [u8; 3],
    pub pinned: Option<Recipe>,
    settle: Option<Task<()>>,
    resume: bool,
    pub sketch: Option<Sketch>,
    pub job: Option<Task<()>>,
    pub preview: Option<SamplePreview>,
    pub error: Option<String>,
    source: Option<(MidiClip, Meter, f64)>,
}

impl Default for Toy {
    fn default() -> Self {
        Self {
            feel: Feel::default(),
            take: 0,
            knobs: Recipe::DEFAULTS,
            pinned: None,
            sketch: None,
            settle: None,
            resume: false,
            preview: None,
            job: None,
            error: None,
            source: None,
        }
    }
}

impl Toy {
    fn recipe(&self) -> Recipe {
        Recipe {
            feel: self.feel,
            seed: self.take,
            knobs: self.knobs,
        }
    }

    pub(in crate::ui) fn stop(&mut self) {
        self.settle = None;
        self.resume = false;
        self.job = None;
        self.preview = None;
    }
    fn reset(&mut self) {
        self.stop();
        self.sketch = None;
        self.source = None;
        self.pinned = None;
        self.take = 0;
        self.error = None;
    }
}

impl DawApp {
    pub(in crate::ui) fn toggle_toy(&mut self, cx: &mut Context<Self>) {
        if self.piano_roll.inspector_tab == 9 {
            self.toy.stop();
            self.piano_roll.inspector_tab = 0;
        } else if self
            .timeline
            .midi_clip
            .as_ref()
            .is_some_and(|c| c.drum_target.is_none())
        {
            self.piano_roll.inspector_tab = 9;
            self.edit_toy(Edit::Open, cx);
        }
    }

    pub(in crate::ui) fn poll_toy(&mut self) {
        if self.piano_roll.inspector_tab == 9
            && self
                .timeline
                .midi_clip
                .as_ref()
                .is_none_or(|c| c.drum_target.is_some())
        {
            self.toy.reset();
            self.piano_roll.inspector_tab = 0;
            return;
        }

        let toy = &self.toy;
        let Some((src, meter, bpm)) = &toy.source else {
            return;
        };
        if self.piano_roll.inspector_tab != 9 || !self.piano_roll.open {
            self.toy.stop();
            return;
        }
        if self.timeline.midi_clip.as_ref() != Some(src)
            || self.timeline.meter != *meter
            || self.timeline.tempo.bpm() != *bpm
        {
            self.toy.reset();
            return;
        }
        if toy.job.is_none() && toy.preview.is_none() && toy.settle.is_none() {
            return;
        }
        if !matches!(
            self.piano_roll.score.mode,
            super::piano_roll::score::Mode::Grid | super::piano_roll::score::Mode::Both
        ) || !self.panel_showing(Panel::PianoRoll)
            || toy
                .preview
                .as_ref()
                .is_some_and(|p| p.finished().unwrap_or(true))
        {
            self.toy.stop();
        }
    }

    // Coalesce pointer motion before scheduling a sketch. No piano render
    // during a silent edit, and at most one restart once the drag settles.
    pub(in crate::ui) fn toy_slider(
        &mut self,
        index: usize,
        value: Option<u8>,
        cx: &mut Context<Self>,
    ) {
        self.poll_toy();
        let toy = &mut self.toy;
        let Some(knob) = toy.knobs.get_mut(index) else {
            return;
        };
        let amount = value.unwrap_or(Recipe::DEFAULTS[index]).min(100);
        if *knob == amount {
            return;
        }
        *knob = amount;
        let resume = toy.preview.is_some() || toy.resume;
        toy.stop();
        toy.resume = resume;
        toy.sketch = None;
        let id = self.timeline.midi_clip.as_ref().map(|c| c.id);
        toy.settle = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(135))
                .await;
            let _ = this.update(cx, |this, cx| {
                this.toy.settle = None;
                if this.piano_roll.open
                    && this.piano_roll.inspector_tab == 9
                    && this.timeline.midi_clip.as_ref().map(|c| c.id) == id
                {
                    this.edit_toy(if resume { Edit::Listen } else { Edit::Open }, cx);
                    cx.notify();
                }
            });
        }));
    }

    pub(in crate::ui) fn edit_toy(&mut self, edit: Edit, cx: &mut Context<Self>) {
        self.poll_toy();
        let Some(clip) = self.timeline.midi_clip.as_ref() else {
            return;
        };
        if clip.drum_target.is_some() {
            return;
        }
        let transport_hint = self.tr("toy.transport");
        let toy = &mut self.toy;
        let busy = toy.job.is_some() || toy.preview.is_some();
        toy.stop();
        if matches!(edit, Edit::Listen) && busy {
            return;
        }
        if matches!(edit, Edit::Keep) {
            if let Err(e) = self.keep_toy() {
                self.toy.error = Some(e)
            }
            return;
        }
        match edit {
            Edit::Pin => {
                if toy.pinned.is_some() {
                    toy.pinned = None;
                } else if toy.sketch.is_some()
                    && (clip.duration_beats() * elevate::musical::time::PPQ as f64).round() as i64
                        >= 2 * self.timeline.meter.ticks_per_bar()
                {
                    toy.pinned = Some(toy.recipe());
                } else {
                    return;
                }
            }
            Edit::Pad(feel) => toy.feel = feel,
            Edit::Next => toy.take = toy.take.saturating_add(1).min(9998),
            Edit::Back => toy.take = toy.take.saturating_sub(1),
            _ => {}
        }
        let bpm = self.timeline.tempo.bpm();
        let meter = self.timeline.meter;
        let (recipe, pinned) = (toy.recipe(), toy.pinned);
        toy.error = None;
        toy.sketch = None;
        if clip.pattern.notes().len() > 16384 {
            toy.error = Some("Split the clip into a shorter phrase".into());
            return;
        }
        toy.source = Some((clip.clone(), meter, bpm));
        let src = clip.clone();
        let config = self.settings.audio.saved.clone();
        let listen =
            !matches!(edit, Edit::Open) && self.player.is_none() && self.file_playback.is_none();
        let transport_active = !matches!(edit, Edit::Open) && !listen;
        let job = cx.background_spawn(async move {
            let sketch = Sketch::generate(&src, meter, recipe, pinned)?;
            let render = || {
                let pattern = sketch.pattern(InstrumentId(1), true)?;
                let clip = MidiClip::new("Hey Toy", 0, 0., pattern);
                let track = Track::new("Hey Toy", TrackKind::Synth);
                let voice = VoiceSource::Piano(Piano::new().export_snapshot()?);
                PreparedSamplePreview::instrument_phrase(clip, track, bpm, voice, &config)
            };
            let sound = listen.then(render);
            Ok::<_, String>((sketch, sound))
        });
        toy.job = Some(cx.spawn(async move |this, cx| {
            let result = job.await;
            let _ = this.update(cx, |this, cx| {
                this.poll_toy();
                let toy = &mut this.toy;
                if toy.job.take().is_none() {
                    return;
                }
                match result {
                    Ok((sketch, sound)) => {
                        toy.sketch = Some(sketch);
                        if transport_active {
                            toy.error = Some(transport_hint.to_string());
                        }
                        if let Some(prepared) = sound {
                            match prepared.and_then(|s| s.start(85)) {
                                Ok(stream) => toy.preview = Some(stream),
                                Err(e) => toy.error = Some(e),
                            }
                        }
                    }
                    Err(e) => toy.error = Some(e),
                }
                cx.notify();
            });
        }));
    }

    fn keep_toy(&mut self) -> Result<(), String> {
        let toy = &self.toy;
        let sketch = toy.sketch.as_ref().ok_or("Pick a pad first")?;
        let start = toy.source.as_ref().ok_or("Pick a clip first")?.0.start_beat;
        let id = InstrumentId::fresh();
        let pattern = sketch.pattern(id, false)?;
        let feel = self.tr(match toy.feel {
            Feel::Space => "toy.space",
            Feel::Answer => "toy.answer",
            Feel::Tension => "toy.tension",
        });
        let label = format!("Hey Toy · {feel} {:02}", toy.take + 1);
        let mut tracks = self.tracks.clone();
        let index = tracks.len();
        let mut track = Track::new(label.clone(), TrackKind::Synth);
        let selected = track.id;
        track.instrument = Some(id);
        tracks.push(track);
        let sources = (0..index).map(Some).chain([None]).collect();
        let mut levels = self.track_levels.clone();
        let mut pans = self.track_pans.clone();
        levels.push(75);
        pans.push(50);
        let mut piano = Piano::new_with_id(id);
        piano.configure_audio(self.settings.audio.saved.clone());
        self.piano_instances.insert(id, piano);
        self.commit_track_plan(
            tracks,
            sources,
            levels,
            pans,
            vec![selected],
            true,
            true,
            None,
        );
        self.activate_piano(id);
        self.timeline
            .insert_midi_clip(MidiClip::new(label.clone(), index, start, pattern));
        self.timeline.selected_audio.clear();
        self.select_track(index, false, false);
        self.toy.reset();
        self.piano_roll.inspector_tab = 0;
        self.open_piano_roll();
        self.publish_routing_edit();
        self.commit_history_now("Hey Toy accompaniment");
        self.piano_roll.hint = format!("{label} · {}", self.tr("toy.editable"));
        Ok(())
    }
}
