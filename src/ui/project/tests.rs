use super::snapshot::Snapshot;
use crate::instruments::Piano;
use elevate::{
    musical::{
        clip::{ClipId, ClipProps, MidiClip},
        model::{InstrumentId, Pattern},
        time::{Meter, Tempo, Tick},
        track::{Track, TrackKind},
    },
    project::ProjectAudioClip,
};
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "hay-project-open-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir(&path).unwrap();
        Self(std::fs::canonicalize(&path).unwrap_or(path))
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn snapshot() -> Snapshot {
    let tracks = vec![
        Track::new("Audio", TrackKind::Audio),
        Track::new("Notes", TrackKind::Synth),
    ];
    let mut pattern = Pattern::new(Tick(3840)).unwrap();
    pattern
        .add_note(InstrumentId(1), Tick(240), Tick(480), 64, 93)
        .unwrap();
    Snapshot {
        tracks,
        midi: vec![MidiClip::new("Melody", 1, 3.0, pattern)],
        audio: vec![],
        pianos: vec![],
        samplers: vec![],
        synths: vec![],
        vsts: vec![],
        drums: Default::default(),
        tempo: Tempo::new(97.5).unwrap(),
        meter: Meter::new(7, 8).unwrap(),
        utility: Default::default(),
        master_chain: Default::default(),
        navigation: Default::default(),
        automation: Default::default(),
        modulation: Default::default(),
        midi_bindings: elevate::musical::midi_map::MidiMapper::new()
            .bindings()
            .to_vec(),
        levels: vec![63, 82],
        pans: vec![12, 74],
        track_colors: Default::default(),
        frozen_tracks: Vec::new(),
    }
}
fn wav(path: &std::path::Path) {
    let mut bytes = Vec::new();
    bytes.extend(b"RIFF");
    bytes.extend(40u32.to_le_bytes());
    bytes.extend(b"WAVEfmt ");
    bytes.extend(16u32.to_le_bytes());
    bytes.extend(1u16.to_le_bytes());
    bytes.extend(1u16.to_le_bytes());
    bytes.extend(48000u32.to_le_bytes());
    bytes.extend(96000u32.to_le_bytes());
    bytes.extend(2u16.to_le_bytes());
    bytes.extend(16u16.to_le_bytes());
    bytes.extend(b"data");
    bytes.extend(4u32.to_le_bytes());
    bytes.extend([0, 0, 0, 32]);
    std::fs::write(path, bytes).unwrap();
}

#[test]
fn saved_arrangement_reopens_after_folder_move_with_shared_audio_and_stable_ids() {
    let fixture = Fixture::new();
    let original = fixture.0.join("original");
    std::fs::create_dir(&original).unwrap();
    wav(&original.join("take.wav"));
    let mut before = snapshot();
    before.midi[0].props.takes = elevate::musical::takes::Takes::new(1., 2., 0.);
    for beat in [2., 8.] {
        before.audio.push(ProjectAudioClip {
            edit: Default::default(),
            id: ClipId::fresh(),
            track: before.tracks[0].id,
            source: "take.wav".into(),
            name: "Take".into(),
            start_beat: beat,
            trim_start: 0.00001,
            trim_len: Some(0.00002),
            props: ClipProps {
                takes: elevate::musical::takes::Takes::new(0.00003, 0.00006, 0.),
                gain_db: -6.,
                ..Default::default()
            },
        });
    }
    before
        .document("Test")
        .unwrap()
        .save(&original.join("session.loro"))
        .unwrap();
    let moved = fixture.0.join("moved");
    std::fs::rename(original, &moved).unwrap();
    let (after, audio, _) = Snapshot::load(&moved.join("session.loro")).unwrap();
    assert_eq!(
        after.tracks.iter().map(|t| t.id).collect::<Vec<_>>(),
        before.tracks.iter().map(|t| t.id).collect::<Vec<_>>()
    );
    assert_eq!(after.midi[0].id, before.midi[0].id);
    assert_eq!(after.midi[0].props.takes, before.midi[0].props.takes);
    assert_eq!(after.midi[0].pattern, before.midi[0].pattern);
    assert_eq!(
        (after.tempo, after.meter, after.levels, after.pans),
        (before.tempo, before.meter, before.levels, before.pans)
    );
    assert!(Arc::ptr_eq(&audio[0].file, &audio[1].file));
    assert_eq!(audio[1].id, before.audio[1].id);
    assert_eq!(
        (
            audio[1].start_beat,
            audio[1].trim_start,
            audio[1].trim_len,
            audio[1].props
        ),
        (8., 0.00001, Some(0.00002), before.audio[1].props)
    );
    assert_eq!(
        audio[0].file.source_path.as_ref().unwrap(),
        &moved.join("take.wav")
    );
    std::fs::remove_file(moved.join("take.wav")).unwrap();
    assert!(
        Snapshot::load(&moved.join("session.loro"))
            .err()
            .unwrap()
            .contains("Missing audio")
    );
}

#[test]
fn piano_parameters_survive_disk_reload_and_missing_soundfont_is_rejected() {
    let fixture = Fixture::new();
    let mut before = snapshot();
    let id = InstrumentId::fresh();
    let mut piano = Piano::new_with_id(id);
    piano.set_coopiano(false);
    let legacy = piano.project_state();
    assert!(legacy.source.is_empty());
    assert!(!Piano::restore_project(&legacy).unwrap().is_coopiano());
    piano.set_param(crate::instruments::piano_params::ParamId::Cutoff, 2345.);
    before.tracks[1].instrument = Some(id);
    before.pianos.push(piano.project_state());
    before.resolve_piano_sources().unwrap();
    let source = fixture.0.join("piano.sf2");
    std::fs::copy(&before.pianos[0].source, &source).unwrap();
    before.pianos[0].source = source.to_str().unwrap().into();
    let path = fixture.0.join("session.loro");
    before.document("Piano").unwrap().save(&path).unwrap();
    let (after, _, _) = Snapshot::load(&path).unwrap();
    assert_eq!(after.pianos, before.pianos);
    let restored = Piano::restore_project(&after.pianos[0]).unwrap();
    assert_eq!(
        restored.param(crate::instruments::piano_params::ParamId::Cutoff),
        2345.
    );
    assert!(InstrumentId::fresh().0 > id.0);
    std::fs::remove_file(source).unwrap();
    assert!(Snapshot::load(&path).err().unwrap().contains("SoundFont"));
}

#[test]
fn unsupported_instrument_and_corrupt_project_fail_before_publication() {
    let fixture = Fixture::new();
    let mut state = snapshot();
    state.tracks[0].instrument = Some(InstrumentId(2));
    assert!(state.validate_support().unwrap_err().contains("instrument"));
    let path = fixture.0.join("bad.loro");
    std::fs::write(&path, b"not a project").unwrap();
    assert!(Snapshot::load(&path).is_err());
}

#[test]
fn vst_instrument_and_master_utility_round_trip_through_loro() {
    let fixture = Fixture::new();
    let mut state = snapshot();
    let vst_id = InstrumentId::fresh();
    state.tracks[1].instrument = Some(vst_id);
    state.vsts.push(elevate::project::ProjectVstInstrument {
        id: vst_id,
        name: "Vital".into(),
        class_id: "0123456789abcdef0123456789abcdef".into(),
        bundle: "/tmp/Vital.vst3".into(),
        preset: elevate::musical::fx::VstPreset::new(
            b"JVS1\xff\xff\xff\xff\xff\xff\xff\xff".to_vec(),
        )
        .unwrap(),
    });
    state.utility = elevate::devices::utility_slot::UtilityState {
        inserted: true,
        gain: 1.25,
        bypassed: false,
    };
    state.validate_support().unwrap();
    let path = fixture.0.join("vst_session.loro");
    state.document("VST").unwrap().save(&path).unwrap();
    let (loaded, _, _) = Snapshot::load(&path).unwrap();
    assert_eq!(loaded.vsts, state.vsts);
    assert_eq!(loaded.utility, state.utility);
}

#[test]
fn subsequent_save_reconciles_existing_document_after_track_removal() {
    let fixture = Fixture::new();
    let before = snapshot();
    let first = before.document("First").unwrap().snapshot().unwrap();
    let mut next = snapshot();
    next.midi.clear();
    next.tracks.truncate(1);
    next.levels.truncate(1);
    next.pans.truncate(1);
    let doc = next.document_from("Second", Some(&first)).unwrap();
    let path = fixture.0.join("session.loro");
    doc.save(&path).unwrap();
    let (loaded, _, _) = Snapshot::load(&path).unwrap();
    assert_eq!(loaded.tracks.len(), 1);
    assert_eq!(loaded.tracks[0].id, next.tracks[0].id);
    assert!(loaded.midi.is_empty());
    assert_eq!(
        elevate::project::ProjectDoc::load(&path)
            .unwrap()
            .name()
            .unwrap(),
        "Second"
    );
}

#[test]
fn track_automation_round_trips_through_loro() {
    use elevate::musical::{fx::FxId, track::TrackId, track_automation::AutomationParam};
    let fixture = Fixture::new();
    let mut state = snapshot();
    let id = state.tracks[0].id;
    state
        .automation
        .lane_mut(id, AutomationParam::Volume)
        .upsert(0.0, 0.25);
    state
        .automation
        .lane_mut(id, AutomationParam::Volume)
        .upsert(4.0, 0.85);
    state
        .automation
        .lane_mut(id, AutomationParam::Pan)
        .upsert(2.0, 0.15);
    state
        .automation
        .lane_mut(id, AutomationParam::Send(TrackId(9)))
        .upsert(1.0, 0.65);
    state
        .automation
        .lane_mut(
            id,
            AutomationParam::FxParam {
                fx: FxId(55),
                param: 2,
            },
        )
        .upsert(3.0, 0.4);
    state
        .automation
        .lane_mut(id, AutomationParam::InstrumentParam(11))
        .upsert(0.5, 0.9);
    let lfo = state
        .modulation
        .add_lfo(
            Some("Wobble".into()),
            elevate::musical::modulation::LfoShape::Triangle,
            elevate::musical::modulation::LfoRate::Sync(
                elevate::musical::modulation::LfoDivision::Eighth,
            ),
        )
        .unwrap();
    state
        .modulation
        .add_route(
            lfo,
            id,
            AutomationParam::FxParam {
                fx: FxId(55),
                param: 0,
            },
            0.45,
        )
        .unwrap();
    let path = fixture.0.join("auto_session.loro");
    state.document("Auto").unwrap().save(&path).unwrap();
    let (loaded, _, _) = Snapshot::load(&path).unwrap();
    assert_eq!(loaded.automation, state.automation);
    assert_eq!(loaded.modulation, state.modulation);
}

#[test]
fn master_chain_round_trips_through_loro() {
    use elevate::musical::{
        fx::{FxEdit, FxKind, FxNode, FxPlacement},
        track::TrackDevice,
    };
    let fixture = Fixture::new();
    let mut state = snapshot();
    let node = FxNode::new(
        "Hay Filter",
        FxKind::Effect {
            plugin_id: TrackDevice::Hay {
                catalog_id: "hay.fx.filter".into(),
            },
            parameters: std::collections::BTreeMap::from([(0, 1200.0), (1, 0.7)]),
        },
    );
    state
        .master_chain
        .apply(FxEdit::Insert(node, FxPlacement::Inside(None)))
        .unwrap();
    let path = fixture.0.join("master_fx.loro");
    state.document("MasterFX").unwrap().save(&path).unwrap();
    let (loaded, _, _) = Snapshot::load(&path).unwrap();
    assert_eq!(loaded.master_chain.nodes(), state.master_chain.nodes());
}

#[test]
fn track_sends_round_trip_through_loro() {
    use elevate::musical::track::{Track, TrackKind, TrackSend};
    let fixture = Fixture::new();
    let mut state = snapshot();
    let ret = Track::new("Return A", TrackKind::Effect);
    let ret_id = ret.id;
    state.tracks[0].set_send(ret_id, 65);
    state.tracks.push(ret);
    state.levels.push(75);
    state.pans.push(50);

    let path = fixture.0.join("sends_session.loro");
    state.document("Sends").unwrap().save(&path).unwrap();
    let (loaded, _, _) = Snapshot::load(&path).unwrap();
    assert_eq!(
        loaded.tracks[0].sends,
        vec![TrackSend {
            target: ret_id,
            amount: 65,
        }]
    );
    assert!(loaded.tracks.last().unwrap().is_return());
}

#[test]
fn midi_bindings_round_trip_through_loro() {
    use elevate::musical::{
        fx::FxId,
        midi_map::{MidiBindTarget, MidiBinding, MidiSource},
        model::InstrumentId,
    };
    let fixture = Fixture::new();
    let mut state = snapshot();
    let track_id = state.tracks[0].id;
    let target_id = state.tracks[1].id;
    state.midi_bindings = vec![
        MidiBinding {
            source: MidiSource::Cc(21),
            target: MidiBindTarget::TrackVolume(track_id),
            min: 0.0,
            max: 1.0,
        },
        MidiBinding {
            source: MidiSource::Cc(22),
            target: MidiBindTarget::TrackSend {
                track: track_id,
                target: target_id,
            },
            min: 0.1,
            max: 0.9,
        },
        MidiBinding {
            source: MidiSource::Cc(23),
            target: MidiBindTarget::FxParam {
                track: track_id,
                fx: FxId(77),
                param: 3,
            },
            min: 0.0,
            max: 1.0,
        },
        MidiBinding {
            source: MidiSource::Cc(24),
            target: MidiBindTarget::VstInstrumentParam {
                instrument: InstrumentId(5),
                param: 1024,
            },
            min: 0.0,
            max: 1.0,
        },
    ];

    let path = fixture.0.join("midi_bindings_session.loro");
    state.document("MidiLearn").unwrap().save(&path).unwrap();
    let (loaded, _, _) = Snapshot::load(&path).unwrap();
    assert_eq!(loaded.midi_bindings.len(), state.midi_bindings.len());
    for expected in &state.midi_bindings {
        assert!(loaded.midi_bindings.contains(expected));
    }
}

#[test]
fn synth_roundtrips_in_project_doc() {
    let fixture = Fixture::new();
    let mut state = snapshot();
    let synth_id = InstrumentId(4);
    state.tracks[1].instrument = Some(synth_id);
    let params = elevate::devices::synth::vital_factory_presets()[1]
        .2
        .clone(); // Reese Growl (Voice + Matrix)
    state.synths.push(elevate::project::ProjectSynth {
        id: synth_id,
        params: params.clone(),
    });
    let path = fixture.0.join("synth_session.loro");
    state.document("SynthSession").unwrap().save(&path).unwrap();
    let (loaded, _, _) = Snapshot::load(&path).unwrap();
    assert_eq!(loaded.synths.len(), 1);
    assert_eq!(loaded.synths[0].id, synth_id);
    assert_eq!(loaded.synths[0].params, params);
}

#[test]
fn track_colors_and_frozen_tracks_round_trip_through_loro() {
    let fixture = Fixture::new();
    let project_dir = fixture.0.join("song");
    let freezes_dir = project_dir.join("freezes");
    std::fs::create_dir_all(&freezes_dir).unwrap();
    let freeze_wav = freezes_dir.join("notes_freeze.wav");
    wav(&freeze_wav);

    let mut before = snapshot();
    let t0 = before.tracks[0].id;
    let t1 = before.tracks[1].id;
    before.track_colors.insert(t0, 0xff5500);
    before.track_colors.insert(t1, 0x22cc88);
    before
        .frozen_tracks
        .push(elevate::project::ProjectFrozenTrack {
            track_id: t1,
            wav_path: freeze_wav.to_str().unwrap().into(),
            start_beat: 4.5,
        });
    before.relativize_sources(&project_dir).unwrap();
    assert_eq!(before.frozen_tracks[0].wav_path, "freezes/notes_freeze.wav");

    let saved = project_dir.join("session.loro");
    before
        .document("FrozenColor")
        .unwrap()
        .save(&saved)
        .unwrap();

    let (loaded, _, _) = Snapshot::load(&saved).unwrap();
    assert_eq!(loaded.track_colors.get(&t0), Some(&0xff5500));
    assert_eq!(loaded.track_colors.get(&t1), Some(&0x22cc88));
    assert_eq!(loaded.frozen_tracks.len(), 1);
    assert_eq!(loaded.frozen_tracks[0].track_id, t1);
    assert_eq!(loaded.frozen_tracks[0].start_beat, 4.5);

    let prepared = loaded.prepare_frozen();
    assert!(prepared.warnings.is_empty());
    let frozen = prepared.tracks.get(&t1).unwrap();
    assert_eq!(frozen.clip.track, 1);
    assert_eq!(frozen.clip.start_beat, 4.5);

    // Missing freeze WAV warns gracefully without failing project load.
    std::fs::remove_file(&freeze_wav).unwrap();
    let (loaded_missing, _, _) = Snapshot::load(&saved).unwrap();
    let prepared_missing = loaded_missing.prepare_frozen();
    assert!(prepared_missing.tracks.is_empty());
    assert_eq!(prepared_missing.warnings.len(), 1);
}

#[test]
fn coopiano_round_trip_needs_no_external_soundfont() {
    use crate::instruments::piano_params::ParamId;
    let fixture = Fixture::new();
    let mut before = snapshot();
    let id = InstrumentId::fresh();
    let mut model = Piano::new_with_id(id);
    assert!(Piano::new().is_coopiano());
    assert!(model.is_coopiano());
    model.set_virtual_mics([22, 97]);
    model.set_param(ParamId::ReverbSend, 76.);
    model.set_param(ParamId::FilterEnabled, 1.);
    model.set_param(ParamId::Cutoff, 8800.);
    before.tracks[1].instrument = Some(id);
    before.pianos.push(model.project_state());
    before.resolve_piano_sources().unwrap();
    before.relativize_sources(&fixture.0).unwrap();
    let path = fixture.0.join("grand.loro");
    before.document("Coopiano").unwrap().save(&path).unwrap();
    let (after, _, _) = Snapshot::load(&path).unwrap();
    assert_eq!(after.pianos, before.pianos);
    let restored = Piano::restore_project(&after.pianos[0]).unwrap();
    assert!(restored.is_coopiano());
    assert_eq!(after.pianos[0].source, "builtin:coopiano");
    assert_eq!(restored.active_name(), "Choppin");
    assert_eq!(restored.descriptor().name, "Choppin");
    assert_eq!(restored.virtual_mics(), [22, 97]);
    let live = restored.export_snapshot().unwrap();
    assert!(live.midi.ends_with(&[(0xb0, 16, 22), (0xb0, 17, 97)]));
    let mut legacy = after.pianos[0].clone();
    legacy
        .parameters
        .truncate(crate::instruments::piano_params::BASE_PARAMS);
    assert_eq!(
        Piano::restore_project(&legacy).unwrap().virtual_mics(),
        [64; 2]
    );
    model.set_param(ParamId::SoftPedal, 0.57);
    model.set_param(ParamId::Sostenuto, 1.);
    model.set_param(ParamId::Sustain, 0.41);
    let pedals = Piano::restore_project(&model.project_state()).unwrap();
    assert_eq!(pedals.virtual_mics(), [22, 97]);
    for id in [ParamId::SoftPedal, ParamId::Sostenuto, ParamId::Sustain] {
        assert_eq!(pedals.param(id), model.param(id));
    }
    model.apply_project_state(&legacy);
    assert_eq!(model.param(ParamId::SoftPedal), 0.);
    assert_eq!(model.param(ParamId::Sostenuto), 0.);
    assert_eq!(model.virtual_mics(), [64; 2]);
    legacy.parameters.extend([128., 64.]);
    assert!(Piano::restore_project(&legacy).is_err());
    assert_eq!(restored.param(ParamId::ReverbSend), 76.);
    assert_eq!(
        restored.export_snapshot().unwrap().path,
        std::path::Path::new(crate::audio::piano::COOPIANO)
    );
}

#[test]
fn choppin_bank_keeps_original_sessions_and_round_trips_each_voice() {
    use crate::instruments::{piano::ChoppinPreset, piano_params::ParamId};
    let fixture = Fixture::new();
    let mut session = snapshot();
    let mut piano = Piano::new_with_id(InstrumentId::fresh());
    session.tracks[1].instrument = Some(piano.id());
    assert_eq!(
        piano.export_snapshot().unwrap().settings.choppin,
        ChoppinPreset::Grand
    );
    let mut old = piano.project_state();
    old.preset = 0;
    old.parameters
        .truncate(crate::instruments::piano_params::BASE_PARAMS);
    let old = Piano::restore_project(&old).unwrap();
    assert_eq!(
        old.export_snapshot().unwrap().settings.choppin,
        ChoppinPreset::Original
    );
    piano.set_virtual_mics([18, 87]);
    piano.set_param(ParamId::ReverbSend, 23.);
    for preset in ChoppinPreset::ALL {
        piano.set_choppin_preset(preset);
        session.pianos = vec![piano.project_state()];
        session.resolve_piano_sources().unwrap();
        let path = fixture.0.join(format!("{}.loro", preset.name()));
        session.document("Choppin").unwrap().save(&path).unwrap();
        let (loaded, _, _) = Snapshot::load(&path).unwrap();
        let restored = Piano::restore_project(&loaded.pianos[0]).unwrap();
        assert_eq!(restored.export_snapshot().unwrap().settings.choppin, preset);
        assert_eq!(restored.virtual_mics(), [18, 87]);
        assert_eq!(restored.param(ParamId::ReverbSend), 23.);
        assert_eq!(restored.project_state(), loaded.pianos[0]);
    }
    session.pianos[0].preset = 256;
    assert!(session.resolve_piano_sources().is_err());
    assert!(Piano::restore_project(&session.pianos[0]).is_err());
}

#[test]
fn pending_recovery_survives_failed_load_and_unrelated_save_or_close() {
    let fixture = Fixture::new();
    let recovery = fixture.0.join("recovery.loro");
    let mut pending = snapshot();
    pending.audio.push(ProjectAudioClip {
        edit: Default::default(),
        id: ClipId::fresh(),
        track: pending.tracks[0].id,
        source: "offline.wav".into(),
        name: "Take".into(),
        start_beat: 1.,
        trim_start: 0.,
        trim_len: None,
        props: ClipProps::default(),
    });
    pending
        .document("Autosave")
        .unwrap()
        .save(&recovery)
        .unwrap();
    let original = std::fs::read(&recovery).unwrap();
    let mut project = super::ProjectUi {
        recovery_available: Some((recovery.clone(), "pending".into())),
        ..Default::default()
    };
    assert!(Snapshot::load(&recovery).is_err());
    project.set_saved_signature(snapshot().signature());
    project.clear_session_autosave(&recovery);
    assert_eq!(std::fs::read(&recovery).unwrap(), original);
    wav(&fixture.0.join("offline.wav"));
    let (restored, audio, _) = Snapshot::load(&recovery).unwrap();
    assert_eq!(audio.len(), 1);

    // Installing the document computes a baseline, but recovery has no saved destination.
    project.path = Some(recovery.clone());
    project.set_saved_signature(restored.signature());
    project.mark_recovered();
    assert!(project.path.is_none());
    assert!(project.recovery_available.is_none());
    project.check_signature(Ok(restored.signature()));
    assert!(project.dirty);
    project.set_saved_signature(restored.signature());
    project.check_signature(Ok(restored.signature()));
    assert!(!project.dirty);
    project.clear_session_autosave(&recovery);
    assert!(!recovery.exists());
}

#[test]
fn explicit_discard_only_dismisses_recovery_after_removal() {
    let fixture = Fixture::new();
    let recovery = fixture.0.join("recovery.loro");
    std::fs::create_dir(&recovery).unwrap();
    let mut project = super::ProjectUi {
        recovery_available: Some((recovery.clone(), "pending".into())),
        ..Default::default()
    };
    assert!(project.discard_pending_recovery().is_err());
    assert!(project.recovery_available.is_some());
    std::fs::remove_dir(&recovery).unwrap();
    std::fs::write(&recovery, b"recovery").unwrap();
    project.discard_pending_recovery().unwrap();
    assert!(project.recovery_available.is_none());
    assert!(!recovery.exists());
}

#[test]
fn late_autosave_cannot_reappear_after_save_and_undo_can_back_up_the_same_state() {
    let fixture = Fixture::new();
    let recovery = fixture.0.join("recovery.loro");
    let temp = fixture.0.join("recovery.tmp");
    let mut project = super::ProjectUi::default();
    let generation = project.autosave_generation;
    std::fs::write(&temp, b"state A").unwrap();
    project
        .publish_autosave(generation, 123, &temp, &recovery)
        .unwrap();
    assert_eq!(project.autosave_hash, Some(123));

    project.clear_session_autosave(&recovery);
    std::fs::write(&temp, b"stale write").unwrap();
    project
        .publish_autosave(generation, 456, &temp, &recovery)
        .unwrap();
    assert!(!recovery.exists() && !temp.exists());
    assert!(project.autosave_hash.is_none() && project.autosave_label.is_none());

    std::fs::write(&temp, b"state A").unwrap();
    project
        .publish_autosave(project.autosave_generation, 123, &temp, &recovery)
        .unwrap();
    assert_eq!(std::fs::read(&recovery).unwrap(), b"state A");
}

#[cfg(feature = "p2p")]
mod reconnect;
