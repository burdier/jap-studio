use elevate::{
    musical::{
        clip::MidiClip,
        model::{InstrumentId, Pattern},
        time::{PPQ, Tick},
        track::{HiloMode, Track, TrackEdit, TrackKind, edit_tracks},
        weave::WeaveRule,
    },
    project::ProjectDoc,
};

#[test]
fn hilo_mode_and_group_clip_survive_project_roundtrip() {
    let mut group = Track::new("Hilo", TrackKind::Group);
    group.hilo = Some(HiloMode::RoundRobin);
    let mut first = Track::new("A", TrackKind::Synth);
    first.parent = Some(group.id);
    first.instrument = Some(InstrumentId(41));
    let mut second = Track::new("B", TrackKind::Synth);
    second.parent = Some(group.id);
    second.instrument = Some(InstrumentId(42));
    let mut pattern = Pattern::new(Tick(PPQ)).unwrap();
    pattern
        .add_note(InstrumentId(41), Tick(0), Tick(PPQ / 2), 60, 100)
        .unwrap();
    let clip = MidiClip::new("Secuencia", 0, 0.0, pattern);
    let snapshot = ProjectDoc::from_session("Hilo", &[group, first, second], &[clip])
        .unwrap()
        .snapshot()
        .unwrap();
    let (tracks, clips) = ProjectDoc::import(&snapshot)
        .unwrap()
        .materialize_midi_session()
        .unwrap();
    assert_eq!(tracks[0].hilo, Some(HiloMode::RoundRobin));
    assert_eq!(clips.len(), 1);
    assert_eq!(clips[0].track, 0);
}

#[test]
fn midi_route_to_one_of_multiple_hilos_survives_project_roundtrip() {
    let mut first_hilo = Track::new("Uno", TrackKind::Group);
    first_hilo.hilo = Some(HiloMode::RoundRobin);
    let mut second_hilo = Track::new("Dos", TrackKind::Group);
    second_hilo.hilo = Some(HiloMode::Layer);
    let mut first_a = Track::new("Uno A", TrackKind::Synth);
    first_a.parent = Some(first_hilo.id);
    first_a.instrument = Some(InstrumentId(41));
    let mut first_b = Track::new("Uno B", TrackKind::Synth);
    first_b.parent = Some(first_hilo.id);
    first_b.instrument = Some(InstrumentId(42));
    let mut second_a = Track::new("Dos A", TrackKind::Synth);
    second_a.parent = Some(second_hilo.id);
    second_a.instrument = Some(InstrumentId(43));
    let mut second_b = Track::new("Dos B", TrackKind::Synth);
    second_b.parent = Some(second_hilo.id);
    second_b.instrument = Some(InstrumentId(44));
    let lane = Track::new("Secuencia", TrackKind::Synth);
    let mut pattern = Pattern::new(Tick(PPQ)).unwrap();
    pattern
        .add_note(InstrumentId(41), Tick(0), Tick(PPQ / 2), 60, 100)
        .unwrap();
    let mut clip = MidiClip::new("Se queda aquí", 6, 0.0, pattern);
    clip.hilo_target = Some(second_hilo.id);
    let snapshot = ProjectDoc::from_session(
        "Rutas",
        &[
            first_hilo,
            first_a,
            first_b,
            second_hilo,
            second_a,
            second_b,
            lane,
        ],
        &[clip],
    )
    .unwrap()
    .snapshot()
    .unwrap();
    let (tracks, clips) = ProjectDoc::import(&snapshot)
        .unwrap()
        .materialize_midi_session()
        .unwrap();
    assert_eq!(clips[0].track, 6);
    assert_eq!(clips[0].hilo_target, Some(tracks[3].id));
    assert_ne!(clips[0].hilo_target, Some(tracks[0].id));
}

#[test]
fn independent_hilo_rules_survive_project_roundtrip() {
    let mut first_hilo = Track::new("Uno", TrackKind::Group);
    first_hilo.hilo = Some(HiloMode::RoundRobin);
    first_hilo.weave_rule = WeaveRule::parse_steps("1,2,1").unwrap();
    let mut first_a = Track::new("Uno A", TrackKind::Synth);
    first_a.parent = Some(first_hilo.id);
    first_a.instrument = Some(InstrumentId(51));
    let mut first_b = Track::new("Uno B", TrackKind::Synth);
    first_b.parent = Some(first_hilo.id);
    first_b.instrument = Some(InstrumentId(52));
    let mut second_hilo = Track::new("Dos", TrackKind::Group);
    second_hilo.hilo = Some(HiloMode::RoundRobin);
    second_hilo.weave_rule = WeaveRule::parse_steps("2,1").unwrap();
    let mut second_a = Track::new("Dos A", TrackKind::Synth);
    second_a.parent = Some(second_hilo.id);
    second_a.instrument = Some(InstrumentId(53));
    let mut second_b = Track::new("Dos B", TrackKind::Synth);
    second_b.parent = Some(second_hilo.id);
    second_b.instrument = Some(InstrumentId(54));
    let snapshot = ProjectDoc::from_session(
        "Reglas",
        &[
            first_hilo,
            first_a,
            first_b,
            second_hilo,
            second_a,
            second_b,
        ],
        &[],
    )
    .unwrap()
    .snapshot()
    .unwrap();
    let (tracks, _) = ProjectDoc::import(&snapshot)
        .unwrap()
        .materialize_midi_session()
        .unwrap();
    assert_eq!(tracks[0].weave_rule.as_ref().unwrap().steps(), &[0, 1, 0]);
    assert_eq!(tracks[3].weave_rule.as_ref().unwrap().steps(), &[1, 0]);
}

#[test]
fn tejer_marks_non_contiguous_tracks_in_place_and_survives_roundtrip() {
    let mut piano = Track::new("Piano", TrackKind::Synth);
    piano.instrument = Some(InstrumentId(71));
    let middle = Track::new("Audio intermedio", TrackKind::Audio);
    let mut synth = Track::new("Synth", TrackKind::Synth);
    synth.instrument = Some(InstrumentId(72));
    let ret = Track::new("Return A", TrackKind::Effect);
    let initial = vec![piano.clone(), middle.clone(), synth.clone(), ret.clone()];

    let (after, _) = edit_tracks(&initial, &[piano.id, synth.id], TrackEdit::Tejer, 0).unwrap();
    assert_eq!(after.len(), 5);
    assert_eq!(after[0].id, piano.id);
    assert_eq!(after[1].id, middle.id);
    assert_eq!(after[2].id, synth.id);
    assert_eq!(after[3].kind, TrackKind::Group);
    assert_eq!(after[3].hilo, Some(HiloMode::RoundRobin));
    assert_eq!(after[4].id, ret.id);
    let hilo_id = after[3].id;
    assert_eq!(after[0].parent, Some(hilo_id));
    assert_eq!(after[1].parent, None);
    assert_eq!(after[2].parent, Some(hilo_id));

    let snapshot = ProjectDoc::from_session("Tejer en sitio", &after, &[])
        .unwrap()
        .snapshot()
        .unwrap();
    let (reopened, _) = ProjectDoc::import(&snapshot)
        .unwrap()
        .materialize_midi_session()
        .unwrap();
    assert_eq!(reopened[0].id, piano.id);
    assert_eq!(reopened[1].id, middle.id);
    assert_eq!(reopened[2].id, synth.id);
    assert_eq!(reopened[0].parent, Some(hilo_id));
    assert_eq!(reopened[2].parent, Some(hilo_id));
    assert_eq!(reopened[3].hilo, Some(HiloMode::RoundRobin));
}

#[test]
fn insert_track_always_creates_root_track_outside_groups_and_hilos() {
    let a = Track::new("Uno", TrackKind::Audio);
    let b = Track::new("Dos", TrackKind::Audio);
    let (grouped, _) =
        edit_tracks(&[a.clone(), b.clone()], &[a.id, b.id], TrackEdit::Group, 0).unwrap();
    let group_id = grouped[0].id;

    // Cursor en la cabecera del grupo carpeta -> la pista nueva nace después del bloque, sin padre.
    let (after_group, _) = edit_tracks(&grouped, &[group_id], TrackEdit::Insert, 0).unwrap();
    assert_eq!(after_group.len(), 4);
    assert_eq!(after_group[3].parent, None);
    assert_eq!(after_group[3].name, "Nueva pista");

    // Cursor en un hijo dentro del grupo carpeta -> tampoco entra al grupo.
    let (after_child, _) = edit_tracks(&grouped, &[a.id], TrackEdit::Insert, 1).unwrap();
    assert_eq!(after_child.len(), 4);
    assert_eq!(after_child[3].parent, None);

    // Cursor en miembro de un Hilo Tejer -> la pista nueva se inserta justo debajo como raíz independiente.
    let mut s1 = Track::new("Lead", TrackKind::Synth);
    s1.instrument = Some(InstrumentId(81));
    let mut s2 = Track::new("Pad", TrackKind::Synth);
    s2.instrument = Some(InstrumentId(82));
    let (woven, _) = edit_tracks(
        &[s1.clone(), s2.clone()],
        &[s1.id, s2.id],
        TrackEdit::Tejer,
        0,
    )
    .unwrap();
    let (after_woven, _) = edit_tracks(&woven, &[s1.id], TrackEdit::Insert, 0).unwrap();
    assert_eq!(after_woven.len(), 4);
    assert_eq!(after_woven[1].parent, None);
    assert_eq!(after_woven[1].name, "Nueva pista");
    assert_eq!(after_woven[2].id, s2.id);
}
