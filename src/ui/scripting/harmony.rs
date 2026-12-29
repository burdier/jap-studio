//! Named progressions write a single undoable edit. Lua only sees a private
//! snapshot, including the temporary guide used when there is no selection.
use super::{DawApp, MidiOptions, MidiScope, ScriptSource, presets::lua_preset};
use crate::ui::{
    CenterView,
    piano_roll::{navigation::RollViewport, score::Mode},
    workspace_focus::Panel,
};
use elevate::{
    musical::{
        clip::{ClipId, MidiClip},
        model::{InstrumentId, NoteId, Pattern},
        time::{PPQ, Tick},
    },
    scripting::{MidiEdit, MidiScriptTarget},
};
use gpui::{AppContext, Context};
use std::collections::HashSet;

const PACKAGE: &str = "hay.midi.harmonic_journeys";

fn render(
    source: ScriptSource,
    mut pattern: Pattern,
    mut selected: Vec<NoteId>,
    options: MidiOptions,
    instrument: InstrumentId,
    span: (Tick, Tick),
) -> Result<(MidiEdit, Vec<NoteId>), String> {
    let next = pattern.next_id();
    if selected.is_empty() {
        // The guide itself becomes the first chord's bass. It never reaches
        // playback, project history or the selection as an extra held note.
        let anchor = if pattern.notes().is_empty() { 55 } else { 48 };
        let id = pattern
            .add_note(instrument, span.0, span.1, anchor, 90)
            .map_err(|e| e.to_string())?;
        selected.push(id);
    }
    let edit = source.run_preset(&pattern, &selected, options)?;
    let guides: HashSet<_> = selected.into_iter().collect();
    let written = edit
        .pattern
        .notes()
        .iter()
        .filter(|n| n.id.0 >= next || guides.contains(&n.id))
        .map(|n| n.id)
        .collect();
    Ok((edit, written))
}

fn visible_span(clip: &MidiClip) -> (Tick, Tick) {
    let start = ((clip.trim_start * PPQ as f64).round() as i64).clamp(0, clip.pattern.length().0);
    let ticks = (clip.duration_beats() * PPQ as f64).round() as i64;
    (
        Tick(start),
        Tick(ticks.min(clip.pattern.length().0 - start)),
    )
}

fn frame_notes(clip: &MidiClip, written: &[NoteId], bar_beats: f64) -> RollViewport {
    let ids: HashSet<_> = written.iter().copied().collect();
    let mut viewport = RollViewport::for_clip(clip.pattern_beats(), bar_beats, clip.notes());
    let mut low = 127;
    let mut high = 0;
    let mut start = clip.pattern.length().0;
    let mut end = 0;
    for n in clip.notes().iter().filter(|n| ids.contains(&n.id)) {
        low = low.min(n.pitch);
        high = high.max(n.pitch);
        start = start.min(n.start.0);
        end = end.max(n.start.0 + n.duration.0);
    }
    if end > start {
        let span = f32::from(high - low) + 5.;
        let rows = viewport.visible_rows();
        viewport.vertical_zoom *= (rows / span).min(1.);
        viewport.vertical_zoom = viewport.vertical_zoom.max(1.);
        viewport.top_pitch = (f32::from(low) + f32::from(high) + viewport.visible_rows() - 1.) / 2.;
        viewport.top_pitch = viewport.bounded_top_pitch();
        let beats = clip.pattern_beats();
        viewport.zoom = viewport
            .zoom
            .min(beats * PPQ as f64 / (end - start) as f64)
            .max(1.);
        viewport.first_beat =
            (start as f64 / PPQ as f64).min((beats - beats / viewport.zoom).max(0.));
    }
    viewport
}

impl DawApp {
    pub(in crate::ui) fn explorer_insert_scope(&self, validate: bool) -> MidiScope {
        let scope = if validate {
            self.midi_preset_scope()
        } else {
            self.midi_preset_display_scope()
        };
        if scope != MidiScope::Empty
            || self.piano_roll.open
            || !self.piano_roll.selected_notes.is_empty()
            || !self.timeline.selected_midi.is_empty()
            || !self.timeline.selected_audio.is_empty()
            || self.timeline.time_selection.is_some()
            || self.timeline.is_dragging_clip()
            || self.timeline.clip_moved()
            || self.selected_tracks.len() > 1
        {
            return scope;
        }
        if self.tracks.is_empty() {
            return MidiScope::NewClip(None);
        }
        let row = self.cursor_row;
        if self.track_accepts_clips(row)
            && !self.tracks[row].is_return()
            && !self.is_pure_drum_track(row)
            && !self.timeline.midi_clips().any(|clip| clip.track == row)
            && !self.timeline.audio_clips().any(|clip| clip.track == row)
        {
            return MidiScope::NewClip(Some(self.tracks[row].id));
        }
        scope
    }

    pub(in crate::ui) fn insert_journey(
        &mut self,
        preset: &str,
        target: Option<ClipId>,
        scope: MidiScope,
        generation: u64,
        cx: &mut Context<Self>,
    ) {
        if self.script_task.is_some()
            || self.lua_tools.registry.generation() != generation
            || self.timeline.midi_clip.as_ref().map(|c| c.id) != target
            || self.explorer_insert_scope(true) != scope
            || matches!(scope, MidiScope::Locked | MidiScope::Empty)
        {
            self.status_message = self.tr("explorer.stale").into();
            return;
        }
        let (source, title) = match lua_preset(
            &self.lua_tools.registry,
            PACKAGE,
            preset,
            crate::ui::i18n::active_language().token(),
            self.tr("explorer.missing"),
        ) {
            Ok(preset) => preset,
            Err(e) => {
                self.status_message = e;
                return;
            }
        };
        let beat = self.timeline.edit_beat();
        let meter = self.timeline.meter;
        let (pattern, selected, span, snapshot, row) = if matches!(scope, MidiScope::NewClip(_)) {
            let length = Tick(4 * meter.ticks_per_bar());
            let Ok(pattern) = Pattern::new(length) else {
                return;
            };
            (
                pattern,
                Vec::new(),
                (Tick(0), length),
                None,
                self.cursor_row,
            )
        } else {
            self.ensure_piano_roll();
            let Some(clip) = self.timeline.midi_clip.as_ref() else {
                return;
            };
            (
                clip.pattern.clone(),
                self.piano_roll.selected_notes.clone(),
                visible_span(clip),
                Some(MidiScriptTarget::capture(clip)),
                clip.track,
            )
        };
        let instrument = self
            .tracks
            .get(row)
            .and_then(|track| track.instrument)
            .or_else(|| pattern.notes().first().map(|n| n.instrument))
            .unwrap_or(self.instrument.id());
        let options = self.midi_tool_options();
        let expected = selected.clone();
        let work = cx.background_spawn(async move {
            render(source, pattern, selected, options, instrument, span)
        });
        self.script_task = Some(cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                this.script_task = None;
                let valid = this.explorer_insert_scope(true) == scope
                    && this.lua_tools.registry.generation() == generation
                    && this.piano_roll.scale_root == options.scale_root
                    && match &snapshot {
                        Some(snapshot) => {
                            let current = this.timeline.midi_clip.as_ref();
                            this.piano_roll.selected_notes == expected
                                && snapshot.validate(current, false).is_ok()
                                && current
                                    .is_some_and(|c| c.track == row && visible_span(c) == span)
                        }
                        None => this.timeline.meter == meter && this.timeline.edit_beat() == beat,
                    };
                if !valid {
                    this.status_message = this.tr("explorer.stale").into();
                } else {
                    match result {
                        Err(error) => this.status_message = error,
                        Ok((edit, notes)) => this.commit_journey(edit, notes, title, scope, beat),
                    }
                }
                this.piano_roll.hint = this.status_message.clone();
                this.sync_windows(cx);
                cx.notify();
            });
        }));
    }

    fn commit_journey(
        &mut self,
        edit: MidiEdit,
        notes: Vec<NoteId>,
        title: String,
        scope: MidiScope,
        beat: f64,
    ) {
        self.commit_history_now("");
        if let MidiScope::NewClip(track) = scope {
            if track.is_none() {
                self.insert_audio_track_at_end();
                if self.tracks.is_empty() {
                    return;
                }
                self.tracks[0].name = title.clone().into();
            }
            let row = self.cursor_row;
            self.timeline
                .insert_midi_clip(MidiClip::new(&title, row, beat, edit.pattern));
            self.select_track(row, false, false);
            self.open_piano_roll();
            self.timeline.reveal_arrangement_beat(beat);
        } else if let Some(clip) = self.timeline.midi_clip.as_mut() {
            edit.apply(clip, &mut self.piano_roll.selected_notes);
        } else {
            return;
        }
        // Match MIDI import when the destination has no instrument yet.
        if let Some(clip) = &self.timeline.midi_clip
            && clip.hilo_target.is_none()
            && clip.drum_target.is_none()
            && let Some(track) = self.tracks.get(clip.track)
            && track.instrument.is_none()
            && track.hilo.is_none()
            && !track.is_return()
            && !track.is_pure_drum()
        {
            let piano = self.assign_piano_instance(clip.track);
            self.activate_piano(piano);
            self.instrument.set_coopiano(true);
            self.instrument.request_resources();
            self.track_revision = self.track_revision.wrapping_add(1);
            self.sync_midi_focus();
        }
        self.lua_tools.fx.print = None;
        self.timeline.mark_history_dirty();
        self.publish_clip_edit();
        self.commit_history_now(format!("MIDI · {title}"));
        if self.piano_roll_window.is_none() {
            self.set_center_view(CenterView::Arrangement);
            if self.workspace_focus.expanded != Some(Panel::PianoRoll) {
                self.workspace_focus.expanded = None;
            }
            self.reveal_piano_roll_tab();
        }
        let roll = &mut self.piano_roll;
        if matches!(roll.score.mode, Mode::Staff | Mode::Pages) {
            roll.score.mode = Mode::Both;
        }
        roll.selected = notes.first().copied();
        roll.selected_notes = notes;
        roll.selected_control = None;
        roll.motion.borrow_mut().clear();
        if let Some(clip) = &self.timeline.midi_clip {
            let bars = self.timeline.meter.ticks_per_bar() as f64 / PPQ as f64;
            roll.viewport = frame_notes(clip, &roll.selected_notes, bars);
        }
        self.status_message = format!("{title} · {}", self.tr("explorer.applied"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use elevate::{
        musical::automation::ControlLane,
        scripting::packages::{PackageDirectories, PackageRegistry},
    };

    fn registry() -> PackageRegistry {
        let mut packages = PackageRegistry::default();
        packages
            .reload(&PackageDirectories {
                bundled: std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("assets/scripts/tools/midi"),
                user: None,
            })
            .unwrap();
        packages
    }

    fn neblina() -> ScriptSource {
        lua_preset(&registry(), PACKAGE, "trap_01", "es", "missing")
            .unwrap()
            .0
    }

    #[test]
    fn each_named_journey_writes_only_real_chords_in_an_empty_pattern() {
        let packages = registry();
        let length = Tick(12 * PPQ);
        let recipes = &packages.get(PACKAGE).unwrap().descriptor().presets;
        assert_eq!(recipes.len(), 108);
        for recipe in recipes {
            let source = lua_preset(&packages, PACKAGE, &recipe.id, "en", "missing")
                .unwrap()
                .0;
            let blank = Pattern::new(length).unwrap();
            let (edit, ids) = render(
                source,
                blank.clone(),
                vec![],
                MidiOptions::default(),
                InstrumentId(42),
                (Tick(0), length),
            )
            .unwrap();
            let mut clip = MidiClip::new("Test", 0, 0., blank);
            edit.apply(&mut clip, &mut Vec::new());
            assert!(clip.operators.steps().is_empty());
            let chords = recipe.arguments[0].split_whitespace().count();
            let attacks: HashSet<_> = clip.notes().iter().map(|note| note.start.0).collect();
            assert_eq!(attacks.len(), chords);
            assert!(clip.notes().len() >= chords * 3);
            assert_eq!(clip.notes().len(), ids.len());
            assert!(clip.notes().iter().all(|n| ids.contains(&n.id)
                && n.instrument == InstrumentId(42)
                && n.duration.0 < length.0));
            assert!(
                clip.notes()
                    .iter()
                    .any(|n| n.start.0 + n.duration.0 == length.0)
            );
        }
    }

    #[test]
    fn keeping_melody_does_not_select_it_or_retrigger_a_held_pitch() {
        let mut pattern = Pattern::new(Tick(16 * PPQ)).unwrap();
        let id = InstrumentId(1);
        let key = pattern
            .add_note(id, Tick(0), pattern.length(), 48, 73)
            .unwrap();
        pattern
            .set_control(ControlLane::Cc(64), Tick(PPQ), 120)
            .unwrap();
        let mut clip = MidiClip::new("melody", 0, 0., pattern.clone());
        clip.trim_start = 4.;
        clip.trim_len = Some(8.);
        let (edit, ids) = render(
            neblina(),
            pattern.clone(),
            vec![],
            MidiOptions::default(),
            id,
            visible_span(&clip),
        )
        .unwrap();
        assert!(!ids.contains(&key));
        assert_eq!(ids.len(), 12);
        edit.apply(&mut clip, &mut Vec::new());
        assert_eq!(clip.notes().len(), 13);
        assert_eq!(clip.pattern.controls(), pattern.controls());
        assert_eq!(clip.notes()[0], pattern.notes()[0]);
        assert!(clip.notes()[1..].iter().all(|n| n.pitch != 48
            && n.start.0 >= 4 * PPQ
            && n.start.0 + n.duration.0 <= 12 * PPQ));
    }

    #[test]
    fn selected_guides_keep_their_rhythm_and_velocity_and_protect_other_notes() {
        let mut p = Pattern::new(Tick(4 * PPQ)).unwrap();
        let id = InstrumentId(1);
        let a = p.add_note(id, Tick(0), Tick(240), 50, 98).unwrap();
        let b = p.add_note(id, Tick(1000), Tick(360), 52, 75).unwrap();
        let rest = p.add_note(id, Tick(1440), Tick(240), 60, 67).unwrap();
        let options = MidiOptions {
            scale_root: 9,
            ..Default::default()
        };
        let (edit, ids) = render(
            neblina(),
            p.clone(),
            vec![a, b],
            options,
            id,
            (Tick(0), p.length()),
        )
        .unwrap();
        assert_eq!(ids.len(), 6);
        assert!(ids.contains(&a) && ids.contains(&b) && !ids.contains(&rest));
        assert_eq!(edit.pattern.notes().last(), p.notes().last());
        for (at, duration, velocity, expected) in
            [(0, 240, 98, [0, 4, 9]), (1000, 360, 75, [0, 5, 9])]
        {
            let mut pcs: Vec<_> = edit
                .pattern
                .notes()
                .iter()
                .filter(|n| n.start == Tick(at))
                .map(|n| {
                    assert_eq!((n.duration, n.velocity), (Tick(duration), velocity));
                    n.pitch % 12
                })
                .collect();
            pcs.sort_unstable();
            assert_eq!(pcs, expected);
        }
    }

    #[test]
    fn impossible_length_does_not_insert_a_placeholder() {
        let p = Pattern::new(Tick(3)).unwrap();
        assert!(
            render(
                neblina(),
                p.clone(),
                vec![],
                MidiOptions::default(),
                InstrumentId(1),
                (Tick(0), p.length())
            )
            .is_err()
        );
        assert!(p.notes().is_empty());
    }
}
