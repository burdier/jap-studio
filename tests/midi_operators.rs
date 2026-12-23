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
