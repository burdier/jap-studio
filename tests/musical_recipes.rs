//! Load and exercise the Explorer presets directly from their bundled Lua package.

use elevate::{
    musical::{
        model::{InstrumentId, NoteId, Pattern},
        time::Tick,
    },
    scripting::{
        actions::MidiOptions,
        packages::{PackageDirectories, PackageRegistry, ToolRequest},
    },
};
use std::{collections::HashSet, path::PathBuf};

fn registry() -> PackageRegistry {
    let mut registry = PackageRegistry::default();
    registry
        .reload(&PackageDirectories {
            bundled: PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/scripts/tools/midi"),
            user: None,
        })
        .unwrap();
    registry
}

fn apply(
    reg: &PackageRegistry,
    number: impl std::fmt::Display,
    pattern: &Pattern,
    selection: &[NoteId],
) -> Pattern {
    let command = format!("midi.tool hay.midi.musical_recipes {number}");
    let ToolRequest::Invoke(tool) = reg.request(&command).unwrap().unwrap() else {
        panic!("Expected an immediate invocation for {command}");
    };
    let scale = MidiOptions {
        scale_root: 0,
        scale_intervals: 0x0ab5, // C major
        ..MidiOptions::default()
    };
    tool.edit_midi(pattern, selection, scale)
        .unwrap_or_else(|error| panic!("{command}: {error}"))
        .pattern
}

fn note(p: &mut Pattern, start: i64, duration: i64, pitch: u8, vel: u8) -> NoteId {
    p.add_note(InstrumentId(1), Tick(start), Tick(duration), pitch, vel)
        .unwrap()
}

#[test]
fn every_recipe_is_distinct_and_respects_the_selected_notes() {
    let reg = registry();
    let mut p = Pattern::new(Tick(7680)).unwrap();
    let mut selected = Vec::new();
    for (start, pitches) in [
        (480, &[67, 60, 64][..]),
        (1920, &[74][..]),
        (2880, &[65, 62, 69][..]),
        (4800, &[64, 71, 67][..]),
    ] {
        for &pitch in pitches {
            selected.push(note(&mut p, start, 720, pitch, 86));
        }
    }
    note(&mut p, 480, 360, 38, 32);
    p.add_note(InstrumentId(2), Tick(480), Tick(960), 95, 120)
        .unwrap();
    let presets = &reg
        .get("hay.midi.musical_recipes")
        .unwrap()
        .descriptor()
        .presets;
    assert_eq!(presets.len(), 40);
    assert_eq!(presets[0].id, "third_above");
    assert_eq!(presets[1].id, "third_below");
    assert_eq!(presets[16].id, "dembow");
    let mut ids = HashSet::new();
    let mut titles = HashSet::new();
    let mut results = Vec::new();
    for (index, preset) in presets.iter().enumerate() {
        let en = &preset.name;
        assert!(ids.insert(&preset.id));
        assert!(matches!(
            preset.group.as_str(),
            "harmony" | "rhythm" | "expression"
        ));
        assert!(!en.is_empty() && !preset.description.is_empty());
        assert!(titles.insert(("en", en)));
        for lang in ["es", "fr", "pt", "ja", "zh"] {
            let (title, detail) = &preset.translations[lang];
            assert!(
                !title.trim().is_empty() && !detail.trim().is_empty(),
                "{lang} / {en}"
            );
            assert!(
                titles.insert((lang, title)),
                "Duplicate title {lang} / {title}"
            );
        }
        assert_eq!(preset.arguments, [(index + 1).to_string()], "{en}");
        let result = apply(&reg, &preset.arguments[0], &p, &selected);
        assert_ne!(result, p, "No audible or expressive change in {en}");
        assert!(!results.contains(&result), "Duplicate result for {en}");
        for untouched in p.notes().iter().filter(|n| !selected.contains(&n.id)) {
            assert!(
                result.notes().contains(untouched),
                "Unselected note changed by {en}"
            );
        }
        for n in result.notes().iter().filter(|n| n.id.0 >= p.next_id()) {
            assert_eq!(n.instrument, InstrumentId(1), "{en}");
            assert_ne!(0x0ab5 & (1 << (n.pitch % 12)), 0, "Out of scale in {en}");
        }
        results.push(result);
    }
}

#[test]
fn fills_follow_the_rhythm_and_chord_order() {
    let reg = registry();
    let mut p = Pattern::new(Tick(3840)).unwrap();
    note(&mut p, 0, 3840, 60, 100);
    let onsets = |number| {
        apply(&reg, number, &p, &[])
            .notes()
            .iter()
            .map(|n| n.start.0)
            .collect::<Vec<_>>()
    };
    assert_eq!(onsets(14), [0, 1280, 2560]);
    assert_eq!(onsets(17), [0, 1440, 1920, 2880]);
    assert_eq!(onsets(18), [0, 720, 1440, 2400, 2880]);
    assert_eq!(
        onsets(20),
        [0, 480, 960, 1440, 1920, 2400, 2880, 3120, 3360, 3600]
    );
    for pitch in [67, 71, 64] {
        note(&mut p, 0, 3840, pitch, 100);
    }
    let pitches = |number| {
        apply(&reg, number, &p, &[])
            .notes()
            .iter()
            .map(|n| n.pitch)
            .collect::<Vec<_>>()
    };
    assert_eq!(pitches(29), [60, 64, 67, 71]);
    assert_eq!(pitches(30), [60, 71, 64, 67]);
}

#[test]
fn additions_stop_before_existing_notes_and_leave_other_instruments_independent() {
    let reg = registry();
    let mut p = Pattern::new(Tick(1920)).unwrap();
    let root = note(&mut p, 0, 960, 60, 77);
    note(&mut p, 480, 240, 64, 113);
    p.add_note(InstrumentId(2), Tick(0), Tick(480), 64, 66)
        .unwrap();
    let third = apply(&reg, 1, &p, &[root]);
    let added = third
        .notes()
        .iter()
        .find(|n| n.id.0 == p.next_id())
        .unwrap();
    assert_eq!(
        (added.pitch, added.duration.0, added.velocity),
        (64, 480, 77)
    );
    assert_eq!(apply(&reg, 1, &third, &[root]), third);
}

#[test]
fn every_recipe_handles_extreme_pitches_short_notes_and_clip_edges() {
    let reg = registry();
    let mut p = Pattern::new(Tick(961)).unwrap();
    for pitch in [0, 127] {
        note(&mut p, 0, 960, pitch, 1);
        note(&mut p, 960, 1, pitch, 127);
    }
    for id in 1..=40 {
        let result = apply(&reg, id, &p, &[]);
        assert_eq!(result.length(), p.length());
        for n in result.notes() {
            assert!(n.start.0 >= 0 && n.duration.0 > 0 && n.start.0 + n.duration.0 <= 961);
            assert!(n.pitch <= 127 && (1..=127).contains(&n.velocity) && n.expression.valid());
        }
    }
    for invalid in ["0", "1.5", "41"] {
        let cmd = format!("midi.tool hay.midi.musical_recipes {invalid}");
        assert!(reg.request(&cmd).unwrap().is_err());
    }
}
