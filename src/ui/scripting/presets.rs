//! Explorer shortcuts resolve to the same tools, scale and grid as the Piano Roll.
use super::{Context, DawApp, MidiOptions, MidiTool, ScriptSource};
use crate::ui::{piano_roll::PianoRoll, timeline::Timeline};
use elevate::scripting::packages::PackageRegistry;
use std::collections::HashSet;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::ui) enum MidiPreset {
    Triad,
    Seventh,
    Open,
    Scale,
    Swing,
    Push,
    Subdivide,
    Accent,
    Humanize,
    Gate,
}

impl MidiPreset {
    pub(in crate::ui) const ALL: [Self; 10] = [
        Self::Triad,
        Self::Seventh,
        Self::Open,
        Self::Scale,
        Self::Swing,
        Self::Push,
        Self::Subdivide,
        Self::Accent,
        Self::Humanize,
        Self::Gate,
    ];

    pub(in crate::ui) fn requires_notes(self) -> bool {
        matches!(
            self,
            Self::Triad | Self::Seventh | Self::Open | Self::Subdivide
        )
    }

    fn prepare(
        self,
        registry: &PackageRegistry,
        mut options: MidiOptions,
        missing: &str,
    ) -> Result<(ScriptSource, MidiOptions), String> {
        let package = |id: &str, args: &[&str]| {
            let args: Vec<_> = args.iter().map(|arg| (*arg).to_owned()).collect();
            registry
                .get(id)
                .ok_or_else(|| format!("{missing} · {id}"))?
                .invoke(&args)
                .map(ScriptSource::Tool)
                .map_err(|error| error.to_string())
        };
        let source = match self {
            Self::Triad => package("hay.midi.note_midi_to_chord", &[])?,
            Self::Seventh => package(
                "hay.midi.chord_utility",
                &["scale7", "0", "close", "false", "0"],
            )?,
            Self::Open => package(
                "hay.midi.chord_utility",
                &["scale", "0", "open", "false", "0"],
            )?,
            Self::Scale => ScriptSource::Builtin(MidiTool::ClampScale),
            Self::Swing | Self::Push => {
                options.amount = if self == Self::Swing { 30 } else { 60 };
                ScriptSource::Builtin(MidiTool::Swing)
            }
            Self::Subdivide => package("hay.midi.subdivide", &[])?,
            Self::Accent => package("hay.midi.accent", &["12"])?,
            Self::Humanize => {
                options.amount = 50;
                ScriptSource::Builtin(MidiTool::Humanize)
            }
            Self::Gate => {
                options.amount = 60;
                ScriptSource::Builtin(MidiTool::Gate)
            }
        };
        Ok((source, options))
    }
}

/// Always resolve both IDs against the live registry. A Lua reload can reorder
/// entries or remove an item already on screen.
pub(super) fn lua_preset(
    registry: &PackageRegistry,
    package_id: &str,
    preset_id: &str,
    language: &str,
    missing: &str,
) -> Result<(ScriptSource, String), String> {
    let package = registry
        .get(package_id)
        .ok_or_else(|| format!("{missing} · {package_id}"))?;
    let preset = package
        .descriptor()
        .presets
        .iter()
        .find(|p| p.id == preset_id)
        .ok_or_else(|| format!("{missing} · {package_id} · {preset_id}"))?;
    let title = preset
        .translations
        .get(language)
        .map_or(&preset.name, |(name, _)| name);
    let invocation = package
        .invoke(&preset.arguments)
        .map_err(|e| e.to_string())?;
    Ok((ScriptSource::Tool(invocation), title.clone()))
}

#[derive(Default, Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::ui) enum MidiScope {
    #[default]
    Empty,
    Locked,
    Blank,
    NewClip(Option<elevate::musical::track::TrackId>),
    Clip,
    Selection(usize),
}

impl MidiScope {
    fn resolve(
        timeline: &Timeline,
        roll: &PianoRoll,
        cursor_row: usize,
        validate_ids: bool,
    ) -> Self {
        let Some(clip) = &timeline.midi_clip else {
            return Self::Empty;
        };
        // The active pattern can outlive the selection. Note IDs are local to each
        // pattern, so even a complete match of IDs cannot establish its identity.
        let in_roll = roll.open && roll.opened_clip.as_ref().is_some_and(|c| c.id == clip.id);
        if !timeline.selected_audio.is_empty()
            || timeline.single_focused_audio(cursor_row).is_some()
            || timeline.keyboard_track_target.is_some()
            || timeline.time_selection.is_some()
            || timeline.is_dragging_clip()
            || timeline.clip_moved()
            || roll.drag.is_some()
            || roll.pitch_drag.is_some()
            || roll.control_drag
            || roll.paint_stroke.is_some()
            || (roll.open && !in_roll)
            || !(timeline.selected_midi == [clip.id]
                || (timeline.selected_midi.is_empty() && in_roll))
        {
            return Self::Empty;
        }
        if clip.props.locked {
            return Self::Locked;
        }
        let selected = &roll.selected_notes;
        if selected.is_empty() {
            return if roll.selected.is_some() {
                Self::Empty
            } else if clip.notes().is_empty() {
                Self::Blank
            } else {
                Self::Clip
            };
        }
        if !in_roll || selected.len() > clip.notes().len() {
            return Self::Empty;
        }
        if !validate_ids {
            return Self::Selection(selected.len());
        }
        let mut pending: HashSet<_> = selected.iter().copied().collect();
        if pending.len() != selected.len() {
            return Self::Empty;
        }
        for note in clip.notes() {
            pending.remove(&note.id);
            if pending.is_empty() {
                return Self::Selection(selected.len());
            }
        }
        Self::Empty
    }
}

impl DawApp {
    /// Paint only. Checking each note ID is reserved for dispatch and commit.
    pub(in crate::ui) fn midi_preset_display_scope(&self) -> MidiScope {
        MidiScope::resolve(&self.timeline, &self.piano_roll, self.cursor_row, false)
    }

    pub(in crate::ui) fn midi_preset_scope(&self) -> MidiScope {
        MidiScope::resolve(&self.timeline, &self.piano_roll, self.cursor_row, true)
    }

    pub(in crate::ui) fn apply_midi_preset(&mut self, preset: MidiPreset, cx: &mut Context<Self>) {
        self.run_midi_preset(
            preset.requires_notes(),
            |app| {
                let (source, options) = preset.prepare(
                    &app.lua_tools.registry,
                    app.midi_tool_options(),
                    app.tr("explorer.missing"),
                )?;
                Ok((source, options, preset.title().to_owned()))
            },
            cx,
        );
    }

    pub(in crate::ui) fn apply_lua_preset(
        &mut self,
        package_id: &str,
        preset_id: &str,
        cx: &mut Context<Self>,
    ) {
        self.run_midi_preset(
            false,
            |app| {
                let (source, title) = lua_preset(
                    &app.lua_tools.registry,
                    package_id,
                    preset_id,
                    crate::ui::i18n::active_language().token(),
                    app.tr("explorer.missing"),
                )?;
                Ok((source, app.midi_tool_options(), title))
            },
            cx,
        );
    }

    fn run_midi_preset(
        &mut self,
        requires_notes: bool,
        prepare: impl FnOnce(&Self) -> Result<(ScriptSource, MidiOptions, String), String>,
        cx: &mut Context<Self>,
    ) {
        let problem = match self.midi_preset_scope() {
            MidiScope::Empty if !self.piano_roll.selected_notes.is_empty() => {
                Some("explorer.stale")
            }
            MidiScope::Empty | MidiScope::NewClip(_) => Some("explorer.need_clip"),
            MidiScope::Blank => Some("explorer.need_notes"),
            MidiScope::Locked => Some("explorer.locked"),
            MidiScope::Clip if requires_notes => Some("explorer.need_notes"),
            _ => None,
        };
        if let Some(key) = problem {
            self.piano_roll.hint = self.tr(key).into();
            self.status_message = self.piano_roll.hint.clone();
            cx.notify();
            return;
        }
        // Opening a selected arrangement clip sets its imported key before
        // building the options. An existing note selection always stays open.
        self.ensure_piano_roll();
        match prepare(self) {
            Ok((source, options, title)) => self.append_operator(source, options, title, cx),
            Err(error) => {
                self.piano_roll.hint = error.clone();
                self.status_message = error;
            }
        }
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::{MidiPreset::*, *};
    use elevate::{
        musical::{
            clip::MidiClip,
            grid::NoteGrid,
            model::{InstrumentId, NoteId, Pattern},
            time::{PPQ, Tick},
        },
        scripting::packages::PackageDirectories,
    };

    fn registry() -> PackageRegistry {
        let mut registry = PackageRegistry::default();
        registry
            .reload(&PackageDirectories {
                bundled: std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("assets/scripts/tools/midi"),
                user: None,
            })
            .unwrap();
        registry
    }

    fn clip(pitch: u8) -> MidiClip {
        let mut p = Pattern::new(Tick(PPQ * 4)).unwrap();
        p.add_note(InstrumentId(1), Tick(PPQ / 2), Tick(PPQ), pitch, 90)
            .unwrap();
        p.add_note(InstrumentId(1), Tick(3 * PPQ), Tick(PPQ), 74, 80)
            .unwrap();
        MidiClip::new("Phrase", 0, 0.0, p)
    }

    fn major() -> MidiOptions {
        MidiOptions {
            scale_intervals: 0x0ab5,
            grid: NoteGrid::new(8).unwrap(),
            ..Default::default()
        }
    }

    #[test]
    fn presets_use_real_tools_and_leave_unselected_notes_intact() {
        let registry = registry();
        for preset in MidiPreset::ALL {
            let original = clip(if preset == Scale { 61 } else { 60 });
            let root = &original.notes()[0];
            let rest = &original.notes()[1];
            let (tool, options) = preset.prepare(&registry, major(), "missing").unwrap();
            let edit = tool
                .run_preset(&original.pattern, &[root.id], options)
                .unwrap();
            let notes = edit.pattern.notes();
            assert_eq!(
                notes.iter().find(|n| n.id == rest.id),
                Some(rest),
                "{preset:?}"
            );
            let note = notes.iter().find(|n| n.id == root.id).unwrap();
            let mut pitches: Vec<_> = notes
                .iter()
                .filter(|n| n.id != rest.id)
                .map(|n| n.pitch)
                .collect();
            pitches.sort_unstable();
            match preset {
                Triad => assert_eq!(pitches, [60, 64, 67]),
                Seventh => assert_eq!(pitches, [60, 64, 67, 71]),
                Open => assert_eq!(pitches, [60, 67, 76]),
                Scale => assert_eq!(note.pitch, 60),
                Swing => assert_eq!(note.start, Tick(PPQ / 2 + 72)),
                Push => assert_eq!(note.start, Tick(PPQ / 2 + 144)),
                Subdivide => {
                    assert_eq!(pitches, [60, 60]);
                    assert_eq!(note.duration, Tick(PPQ / 2));
                }
                Accent => assert_eq!(note.velocity, 102),
                Humanize => {
                    assert_ne!(note, root);
                    assert!(note.start.0.abs_diff(root.start.0) <= 6);
                    assert!(note.velocity.abs_diff(root.velocity) <= 4);
                }
                Gate => assert_eq!(note.duration, Tick(PPQ * 60 / 100)),
            }
        }
    }

    #[test]
    fn lua_presets_resolve_ids_titles_and_arguments_when_invoked() {
        let registry = registry();
        let bank = "hay.midi.musical_recipes";
        let p = clip(60).pattern;
        let root = &p.notes()[0];
        let other = &p.notes()[1];
        for (id, pitch) in [("third_above", 64), ("third_below", 57)] {
            let (tool, title) = lua_preset(&registry, bank, id, "es", "missing").unwrap();
            let (_, fallback) = lua_preset(&registry, bank, id, "unknown", "missing").unwrap();
            let descriptor = registry.get(bank).unwrap().descriptor();
            let preset = descriptor.presets.iter().find(|p| p.id == id).unwrap();
            assert_eq!(title, preset.translations["es"].0);
            assert_eq!(fallback, preset.name);
            let edit = tool.run_preset(&p, &[root.id], major()).unwrap();
            let notes = edit.pattern.notes();
            assert_eq!(notes.len(), 3);
            assert!(notes.contains(other));
            assert!(
                notes
                    .iter()
                    .any(|n| n.start == root.start && n.pitch == pitch)
            );
        }
        let (tool, _) = lua_preset(&registry, bank, "dembow", "en", "missing").unwrap();
        let edit = tool.run_preset(&p, &[], major()).unwrap();
        assert_eq!(edit.pattern.notes().len(), 8);
        assert!(lua_preset(&registry, bank, "removed", "es", "missing").is_err());
        assert!(lua_preset(&registry, "unknown", "third_above", "es", "missing").is_err());
    }

    #[test]
    fn a_lua_preset_cannot_override_selection_or_edit_clip_controllers() {
        let p = clip(60).pattern;
        let selected = [p.notes()[0].id];
        for script in [
            "notes[2].velocity = 40",
            "notes[2].cuts = {3000}",
            "controls[1] = {start = 0, lane = 'cc1', value = 40}",
        ] {
            let edit = elevate::scripting::edit_midi(script, &p, &selected, major()).unwrap();
            assert!(ScriptSource::validate_preset_scope(&p, &selected, &edit.pattern).is_err());
            assert!(ScriptSource::validate_preset_scope(&p, &[], &edit.pattern).is_ok());
        }
        let edit = elevate::scripting::edit_midi("notes[1].velocity = 40", &p, &selected, major())
            .unwrap();
        assert!(ScriptSource::validate_preset_scope(&p, &selected, &edit.pattern).is_ok());
    }

    #[test]
    fn whole_clip_and_selection_requirements_are_explicit() {
        let registry = registry();
        let p = clip(60).pattern;
        assert_eq!(
            MidiPreset::ALL
                .into_iter()
                .filter(|preset| preset.requires_notes())
                .collect::<Vec<_>>(),
            [Triad, Seventh, Open, Subdivide]
        );
        let (tool, options) = Accent.prepare(&registry, major(), "missing").unwrap();
        let edit = tool.run_preset(&p, &[], options).unwrap();
        assert_eq!(
            edit.pattern
                .notes()
                .iter()
                .map(|n| n.velocity)
                .collect::<Vec<_>>(),
            [102, 92]
        );
        assert!(
            Triad
                .prepare(&PackageRegistry::default(), major(), "missing")
                .is_err()
        );
    }

    #[test]
    fn blank_midi_target_is_distinct_from_a_stale_selection() {
        let mut timeline = Timeline::new(80.0);
        let mut roll = PianoRoll::default();
        let blank = MidiClip::new("Blank", 0, 0.0, Pattern::new(Tick(4 * PPQ)).unwrap());
        timeline.insert_midi_clip(blank.clone());
        assert_eq!(
            MidiScope::resolve(&timeline, &roll, 0, true),
            MidiScope::Blank
        );
        roll.open = true;
        roll.opened_clip = Some(blank);
        roll.selected_notes.push(NoteId(1));
        assert_eq!(
            MidiScope::resolve(&timeline, &roll, 0, true),
            MidiScope::Empty
        );
        roll.selected_notes.clear();
        timeline.midi_clip.as_mut().unwrap().props.locked = true;
        assert_eq!(
            MidiScope::resolve(&timeline, &roll, 0, true),
            MidiScope::Locked
        );
    }

    #[test]
    fn stale_ids_or_ambiguous_clip_never_expand_to_whole_clip() {
        let mut timeline = Timeline::new(80.0);
        let mut roll = PianoRoll::default();
        let first = clip(60);
        timeline.insert_midi_clip(first.clone());
        assert_eq!(
            MidiScope::resolve(&timeline, &roll, 0, true),
            MidiScope::Clip
        );
        roll.open = true;
        roll.opened_clip = Some(first.clone());
        roll.selected_notes = vec![first.notes()[0].id];
        assert_eq!(
            MidiScope::resolve(&timeline, &roll, 0, true),
            MidiScope::Selection(1)
        );
        timeline.midi_clip.as_mut().unwrap().props.locked = true;
        assert_eq!(
            MidiScope::resolve(&timeline, &roll, 0, true),
            MidiScope::Locked
        );
        timeline.midi_clip.as_mut().unwrap().props.locked = false;
        roll.selected_notes.push(NoteId(9999));
        assert_eq!(
            MidiScope::resolve(&timeline, &roll, 0, false),
            MidiScope::Selection(2)
        );
        assert_eq!(
            MidiScope::resolve(&timeline, &roll, 0, true),
            MidiScope::Empty
        );
        roll.selected_notes.pop();
        let second = clip(67);
        timeline.selected_midi.push(second.id);
        assert_eq!(
            MidiScope::resolve(&timeline, &roll, 0, true),
            MidiScope::Empty
        );
        assert_eq!(first.notes()[0].id, second.notes()[0].id);
        timeline.insert_midi_clip(second);
        assert_eq!(
            MidiScope::resolve(&timeline, &roll, 0, true),
            MidiScope::Empty
        );
    }
}
