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
    let mut group = Track::new("Thread", TrackKind::Group);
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
    let clip = MidiClip::new("Sequence", 0, 0.0, pattern);
    let snapshot = ProjectDoc::from_session("Thread", &[group, first, second], &[clip])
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
    let mut first_hilo = Track::new("One", TrackKind::Group);
    first_hilo.hilo = Some(HiloMode::RoundRobin);
    let mut second_hilo = Track::new("Two", TrackKind::Group);
    second_hilo.hilo = Some(HiloMode::Layer);
    let mut first_a = Track::new("One A", TrackKind::Synth);
    first_a.parent = Some(first_hilo.id);
    first_a.instrument = Some(InstrumentId(41));
    let mut first_b = Track::new("One B", TrackKind::Synth);
    first_b.parent = Some(first_hilo.id);
    first_b.instrument = Some(InstrumentId(42));
    let mut second_a = Track::new("Two A", TrackKind::Synth);
    second_a.parent = Some(second_hilo.id);
    second_a.instrument = Some(InstrumentId(43));
    let mut second_b = Track::new("Two B", TrackKind::Synth);
    second_b.parent = Some(second_hilo.id);
    second_b.instrument = Some(InstrumentId(44));
    let lane = Track::new("Sequence", TrackKind::Synth);
    let mut pattern = Pattern::new(Tick(PPQ)).unwrap();
    pattern
        .add_note(InstrumentId(41), Tick(0), Tick(PPQ / 2), 60, 100)
        .unwrap();
    let mut clip = MidiClip::new("Stays here", 6, 0.0, pattern);
    clip.hilo_target = Some(second_hilo.id);
    let snapshot = ProjectDoc::from_session(
        "Routes",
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
    let mut first_hilo = Track::new("One", TrackKind::Group);
    first_hilo.hilo = Some(HiloMode::RoundRobin);
    first_hilo.weave_rule = WeaveRule::parse_steps("1,2,1").unwrap();
    let mut first_a = Track::new("One A", TrackKind::Synth);
    first_a.parent = Some(first_hilo.id);
    first_a.instrument = Some(InstrumentId(51));
    let mut first_b = Track::new("One B", TrackKind::Synth);
    first_b.parent = Some(first_hilo.id);
    first_b.instrument = Some(InstrumentId(52));
    let mut second_hilo = Track::new("Two", TrackKind::Group);
    second_hilo.hilo = Some(HiloMode::RoundRobin);
    second_hilo.weave_rule = WeaveRule::parse_steps("2,1").unwrap();
    let mut second_a = Track::new("Two A", TrackKind::Synth);
    second_a.parent = Some(second_hilo.id);
    second_a.instrument = Some(InstrumentId(53));
    let mut second_b = Track::new("Two B", TrackKind::Synth);
    second_b.parent = Some(second_hilo.id);
    second_b.instrument = Some(InstrumentId(54));
    let snapshot = ProjectDoc::from_session(
        "Rules",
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
    let middle = Track::new("Middle audio", TrackKind::Audio);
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

    let snapshot = ProjectDoc::from_session("Weave in place", &after, &[])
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
    let a = Track::new("One", TrackKind::Audio);
    let b = Track::new("Two", TrackKind::Audio);
    let (grouped, _) =
        edit_tracks(&[a.clone(), b.clone()], &[a.id, b.id], TrackEdit::Group, 0).unwrap();
    let group_id = grouped[0].id;

    // Cursor on the folder group header -> the new track is created after the block, without a parent.
    let (after_group, _) = edit_tracks(&grouped, &[group_id], TrackEdit::Insert, 0).unwrap();
    assert_eq!(after_group.len(), 4);
    assert_eq!(after_group[3].parent, None);
    assert_eq!(after_group[3].name, "New Track");

    // Cursor on a child inside the folder group -> also does not enter the group.
    let (after_child, _) = edit_tracks(&grouped, &[a.id], TrackEdit::Insert, 1).unwrap();
    assert_eq!(after_child.len(), 4);
    assert_eq!(after_child[3].parent, None);

    // Cursor on a Weave Thread member -> the new track is inserted right below as an independent root.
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
    assert_eq!(after_woven[1].name, "New Track");
    assert_eq!(after_woven[2].id, s2.id);
}

#[test]
fn rack_replaces_a_branch_without_redirecting_saved_steps_or_moving_lanes() {
    use elevate::musical::track::set_thread_members;
    let tracks: Vec<_> = (1..=4)
        .map(|n| {
            let mut t = Track::new("Piano", TrackKind::Synth);
            t.instrument = Some(InstrumentId(n));
            t
        })
        .collect();
    let [a, b, c, d] = std::array::from_fn(|i| tracks[i].id);
    let (mut linked, _, bus) =
        set_thread_members(&tracks, None, &[a, b, d], HiloMode::RoundRobin).unwrap();
    linked[4].weave_rule = WeaveRule::parse_steps("3,2,1,2").unwrap();
    let (edited, sources, id) =
        set_thread_members(&linked, Some(bus), &[b, c, d], HiloMode::Layer).unwrap();
    assert_eq!(id, bus);
    assert_eq!(sources, (0..5).map(Some).collect::<Vec<_>>());
    assert_eq!(edited[0].parent, None);
    assert_eq!(edited[2].parent, Some(bus));
    assert_eq!(edited[4].hilo, Some(HiloMode::Layer));
    assert_eq!(edited[4].weave_rule.as_ref().unwrap().steps(), &[2, 0, 0]);
    assert!(set_thread_members(&edited, None, &[a, b], HiloMode::Layer).is_err());
    assert!(set_thread_members(&edited, Some(bus), &[b], HiloMode::Layer).is_err());
    let (folder, sources) = edit_tracks(&edited, &[bus], TrackEdit::DisableThread, 4).unwrap();
    assert_eq!(sources, vec![Some(0), Some(4), Some(1), Some(2), Some(3)]);
    assert_eq!(folder[1].id, bus);
    assert_eq!(folder[1].hilo, None);
    assert_eq!(folder[1].weave_rule, None);
}
