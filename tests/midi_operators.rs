//! Real installed tools, including selection ancestry and the dry fallback.
use elevate::{
    musical::{
        clip::MidiClip,
        grid::NoteGrid,
        model::{InstrumentId, Pattern},
        operators::{Operators, Step},
        time::{PPQ, Tick},
    },
    scripting::{
        operators::prepare,
        packages::{PackageDirectories, PackageRegistry},
    },
};
fn setup() -> (PackageRegistry, MidiClip, Vec<Step>) {
    let mut reg = PackageRegistry::default();
    reg.reload(&PackageDirectories {
        bundled: std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("assets/scripts/tools/midi"),
        user: None,
    })
    .unwrap();
    let mut p = Pattern::new(Tick(4 * PPQ)).unwrap();
    p.add_note(InstrumentId(1), Tick(0), Tick(PPQ), 60, 90)
        .unwrap();
    p.add_note(InstrumentId(1), Tick(PPQ * 2), Tick(PPQ), 74, 80)
        .unwrap();
    let chord = Step {
        title: "Chord".into(),
        tool: "hay.midi.note_midi_to_chord".into(),
        arguments: vec![],
        enabled: true,
        roots: vec![p.notes()[0].id],
        grid: NoteGrid::new(8).unwrap(),
        amount: 50,
        root: 0,
        intervals: 0xab5,
    };
    let accent = Step {
        title: "Accent".into(),
        tool: "hay.midi.accent".into(),
        arguments: vec![("amount".into(), "12".into())],
        ..chord.clone()
    };
    (reg, MidiClip::new("Test", 0, 0., p), vec![chord, accent])
}
#[test]
fn virtual_chords_follow_selection_and_print_exactly_once() {
    let (reg, mut c, steps) = setup();
    let original = c.pattern.clone();
    c.operators = Operators::new(steps, false).unwrap();
    prepare(&mut c, &reg);
    assert_eq!(c.operators.error(&c), None);
    let wet = c.playback_pattern();
    assert_eq!(wet.notes().len(), 4);
    assert_eq!(wet.notes().iter().filter(|n| n.velocity == 102).count(), 3);
    assert_eq!(&wet.notes()[3], &original.notes()[1]);
    assert_eq!(c.pattern, original);
    let mut copy = c.clone();
    copy.print_operators().unwrap();
    assert!(copy.operators.steps().is_empty());
    assert!(copy.print_operators().is_err());
    assert_eq!(copy.playback_pattern(), wet);
    assert_eq!(c.pattern, original);
    assert_eq!(c.operators.steps().len(), 2);
}
#[test]
fn midi_fx_bypass_mute_and_deleting_the_root_never_expand_scope() {
    let (reg, mut c, mut steps) = setup();
    let root = steps[0].roots[0];
    c.operators = Operators::new(steps.clone(), true).unwrap();
    prepare(&mut c, &reg);
    assert_eq!(c.playback_pattern(), c.pattern);
    steps[0].enabled = false;
    c.operators = Operators::new(steps.clone(), false).unwrap();
    prepare(&mut c, &reg);
    let wet = c.playback_pattern();
    assert_eq!(wet.notes().len(), 2);
    assert_eq!(wet.notes()[0].velocity, 102);
    steps[0].enabled = true;
    c.operators = Operators::new(steps, false).unwrap();
    prepare(&mut c, &reg);
    c.muted_notes.insert(root);
    assert!(c.operators.pending(&c, reg.generation()));
    prepare(&mut c, &reg);
    assert_eq!(c.playback_pattern().notes().len(), 1);
    c.muted_notes.clear();
    c.pattern.remove_note(root).unwrap();
    assert!(c.print_operators().is_err());
    prepare(&mut c, &reg);
    assert_eq!(c.playback_pattern(), c.pattern);
}
#[test]
fn missing_midi_fx_fails_dry_without_partial_output() {
    let (reg, mut c, mut steps) = setup();
    steps[1].tool = "unavailable.user.tool".into();
    c.operators = Operators::new(steps, false).unwrap();
    prepare(&mut c, &reg);
    assert!(
        c.operators
            .error(&c)
            .unwrap()
            .contains("unavailable.user.tool")
    );
    assert_eq!(c.playback_pattern(), c.pattern);
    assert!(c.print_operators().is_err());
    assert!(!c.operators.pending(&c, reg.generation()));
}

#[test]
fn explorer_journey_keeps_the_seed_and_prints_one_chord_per_bar() {
    let (reg, _, mut steps) = setup();
    let tool = reg.get("hay.midi.harmonic_journeys").unwrap();
    let preset = tool
        .descriptor()
        .presets
        .iter()
        .find(|p| p.id == "trap_01")
        .unwrap();
    let mut pat = Pattern::new(Tick(16 * PPQ)).unwrap();
    let guide = pat
        .add_note(InstrumentId(1), Tick(0), Tick(16 * PPQ), 60, 101)
        .unwrap();
    let outside = pat
        .add_note(InstrumentId(1), Tick(PPQ), Tick(PPQ), 96, 77)
        .unwrap();
    let mut clip = MidiClip::new("Guide", 0, 0., pat.clone());
    let step = Step {
        title: preset.name.clone(),
        tool: tool.descriptor().id.clone(),
        arguments: vec![("degrees".into(), preset.arguments[0].clone())],
        roots: vec![guide],
        root: 2,
        ..steps.remove(0)
    };
    clip.operators = Operators::new(vec![step], false).unwrap();
    prepare(&mut clip, &reg);
    assert_eq!(clip.operators.error(&clip), None);
    assert_eq!(clip.pattern, pat);
    let mut printed = clip.clone();
    printed.print_operators().unwrap();
    assert_eq!(printed.pattern.notes().len(), 13);
    assert_eq!(
        printed.pattern.notes().iter().find(|n| n.id == outside),
        pat.notes().iter().find(|n| n.id == outside)
    );
    for (bar, expected) in [[2, 5, 9], [2, 5, 10], [0, 5, 9], [0, 4, 7]]
        .iter()
        .enumerate()
    {
        let mut pcs: Vec<_> = printed
            .pattern
            .notes()
            .iter()
            .filter(|n| n.start == Tick(bar as i64 * 4 * PPQ))
            .map(|n| {
                assert_eq!(n.duration, Tick(4 * PPQ));
                assert_eq!(n.velocity, 101);
                n.pitch % 12
            })
            .collect();
        pcs.sort_unstable();
        assert_eq!(&pcs[..], expected);
    }
    assert_eq!(clip.pattern, pat);
}

#[test]
fn journey_keeps_an_untouched_voice_clear_and_uses_the_whole_guide_chord() {
    use elevate::scripting::actions::MidiOptions;
    let (reg, _, _) = setup();
    let tool = reg.get("hay.midi.harmonic_journeys").unwrap();
    let inv = tool.invoke(&["I IV".to_owned()]).unwrap();
    let mut p = Pattern::new(Tick(4 * PPQ)).unwrap();
    let id = InstrumentId(1);
    let low = p.add_note(id, Tick(0), Tick(PPQ / 8), 48, 70).unwrap();
    let long = p.add_note(id, Tick(0), Tick(4 * PPQ), 55, 80).unwrap();
    let other = p.add_note(id, Tick(0), Tick(4 * PPQ), 52, 92).unwrap();
    let edit = inv
        .edit_midi(
            &p,
            &[low, long],
            MidiOptions {
                scale_root: 0,
                ..Default::default()
            },
        )
        .unwrap();
    let notes = edit.pattern.notes();
    let fixed = p.notes().iter().find(|n| n.id == other).unwrap();
    assert!(notes.contains(fixed));
    assert_eq!(notes.iter().filter(|n| n.pitch == 52).count(), 1);
    assert_eq!(notes.iter().filter(|n| n.start == Tick(2 * PPQ)).count(), 3);
    assert!(
        notes
            .iter()
            .any(|n| n.start == Tick(0) && n.pitch == 64 && n.duration == Tick(2 * PPQ))
    );
}
