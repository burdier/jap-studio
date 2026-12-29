//! Real integration of rendering, C codecs, and independent decoding (headless, no CPAL).
use super::*;
use crate::audio::{
    AudioClip, AudioFile, HiloBranchInput, MidiTrackInput,
    piano::{PianoSettings, PianoSnapshot, VoiceSource},
};
use elevate::{
    export::ExportOptions,
    musical::{
        clip::{ClipProps, MidiClip},
        model::{InstrumentId, Pattern},
        time::{PPQ, Tick},
        track::{HiloMode, Track, TrackKind},
    },
};
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering},
};

struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        static ID: AtomicU64 = AtomicU64::new(0);
        let root = if std::path::Path::new("/tmp/opencode").is_dir() {
            PathBuf::from("/tmp/opencode")
        } else {
            std::env::temp_dir()
        };
        let path = root.join(format!(
            "hay-export-test-{}-{}",
            std::process::id(),
            ID.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
    fn options(&self, command: &str) -> ExportOptions {
        let mut options = ExportOptions::parse(command).unwrap();
        options.directory = self.0.clone();
        options
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn clip(frames: Vec<[f32; 2]>, rate: u32) -> AudioClip {
    AudioClip {
        processing: Default::default(),
        id: elevate::musical::clip::ClipId::fresh(),
        name: "Source".into(),
        file: Arc::new(AudioFile {
            name: "Source".into(),
            source_path: None,
            sample_rate: rate,
            frames,
            peaks: Vec::new(),
            max_peak: 1.0,
        }),
        source_path_override: None,
        track: 0,
        start_beat: 0.0,
        props: ClipProps::default(),
        trim_start: 0.0,
        trim_len: None,
    }
}
fn snapshot(audio: Vec<AudioClip>) -> Snapshot {
    let tracks = ["One", "Two"]
        .map(|name| (Track::new(name, TrackKind::Audio).id, name.to_string()))
        .to_vec();
    let inputs = tracks
        .iter()
        .enumerate()
        .map(|(index, (id, _))| TrackInput {
            id: *id,
            parent: None,
            is_return: false,
            sends: Vec::new(),
            source_audible: true,
            audible: true,
            gain: 1.,
            pan: 0.,
            fx_gain: 1.,
            rack: None,
            midi: None,
            automation: Default::default(),
            clips: audio
                .iter()
                .filter(|c| c.track == index && !c.props.muted)
                .cloned()
                .collect(),
        })
        .collect();
    Snapshot {
        inputs,
        tracks,
        drums: None,
        utility: UtilityState::default(),
        master_fx_gain: 1.0,
        master_rack: None,
        bpm: 120.,
        meter: Default::default(),
    }
}
fn run(snapshot: Snapshot, options: ExportOptions) -> Report {
    job::run(
        snapshot,
        options,
        &AtomicBool::new(false),
        &AtomicU32::new(0),
    )
    .unwrap()
}
fn render(snapshot: &Snapshot, command: &str) -> Vec<[f32; 2]> {
    let temp = Temp::new();
    let mut options = temp.options(command);
    options.bits = elevate::export::BitDepth::Float32;
    let paths = run(snapshot.clone(), options).paths;
    AudioFile::decode(&paths[0]).unwrap().frames.clone()
}

#[test]
fn silent_stem_is_reported_even_when_the_mix_is_audible() {
    let mut quiet = clip(vec![[0., 0.]; 4800], 48000);
    quiet.track = 1;
    let mix = snapshot(vec![clip(vec![[0.2, 0.1]; 4800], 48000), quiet]);
    for normalize in [None, Some(-14.)] {
        let temp = Temp::new();
        let mut options = temp.options("export -n Check.wav -individuals -bits 32f");
        options.normalize_lufs = normalize;
        let report = run(mix.clone(), options);
        assert_eq!(report.silent_outputs.len(), 1);
        assert!(report.silent_outputs[0].ends_with("-02-Two"));
        assert!(report.paths.iter().all(|p| p.exists()));
    }
}

#[test]
fn overlap_trim_gain_pan_and_utility_match_stems_and_master() {
    let temp = Temp::new();
    let make = || {
        let mut data = vec![[0.9, 0.9]; 960];
        data.extend(vec![[0.4, 0.2]; 3840]);
        let mut a = clip(data, 48000);
        a.trim_start = 0.02;
        a.trim_len = Some(0.04);
        a.start_beat = 0.04;
        let mut b = a.clone();
        b.track = 1;
        a.props.gain_db = 20.0 * 0.5_f32.log10();
        let mut muted = a.clone();
        muted.props.muted = true;
        let mut snap = snapshot(vec![a, b, muted]);
        snap.inputs[0].gain = 0.5;
        snap.inputs[0].pan = -1.0;
        snap.inputs[1].gain = 0.25;
        snap.inputs[1].pan = 1.0;
        snap.utility = UtilityState {
            inserted: true,
            gain: 2.0,
            bypassed: false,
        };
        snap
    };
    let master = run(make(), temp.options("export -n Master.wav -bits 32f"));
    let master = AudioFile::decode(&master.paths[0]).unwrap();
    assert_eq!(master.frames.len(), 2880);
    assert!(master.frames[..960].iter().all(|f| *f == [0.0; 2]));
    assert!((master.frames[1000][0] - 0.2).abs() < 1e-5);
    assert!((master.frames[1000][1] - 0.1).abs() < 1e-5);
    let stems = run(
        make(),
        temp.options("export -n Stems.wav -individuals -bits 32f"),
    );
    assert_eq!(stems.paths.len(), 2);
    let a = AudioFile::decode(&stems.paths[0]).unwrap();
    let b = AudioFile::decode(&stems.paths[1]).unwrap();
    assert_eq!(a.frames.len(), b.frames.len());
    for (master, (a, b)) in master.frames.iter().zip(a.frames.iter().zip(&b.frames)) {
        for channel in 0..2 {
            assert!((master[channel] - (a[channel] + b[channel]) * 2.0).abs() < 1e-5);
        }
    }
    let cropped = render(&make(), "export -start 0.06 -length 0.02");
    assert_eq!(cropped.len(), 480);
    assert_eq!(cropped, master.frames[1440..1920]);
    let mut muted_track = make();
    muted_track.inputs[0].gain = 0.0;
    assert!(render(&muted_track, "export").iter().all(|f| f[0] == 0.0));
    let tail = render(&make(), "export -start 0.06 -length 0.02 -tail 0.02");
    assert_eq!(tail.len(), 1440);
    assert_eq!(&tail[..480], &cropped);
    assert!(
        tail[480..].iter().all(|f| *f == [0.0; 2]),
        "tail must not include additional Arrangement audio"
    );
}

#[test]
fn real_codecs_round_trip_mono_resampled_audio_with_exact_pcm_duration() {
    let temp = Temp::new();
    let data: Vec<_> = (0..4410)
        .map(|i| {
            let s = (i as f32 * std::f32::consts::TAU * 1000.0 / 44100.0).sin() * 0.5;
            [s, s]
        })
        .collect();
    let report = run(
        snapshot(vec![clip(data, 44100)]),
        temp.options("export -n Test.[wav,flac,mp3,aiff] -sr 48000 -bits 24 -mono -tail 0.01"),
    );
    assert_eq!(report.paths.len(), 4);
    assert_eq!(report.overs, 0);
    for path in &report.paths {
        if path.extension().unwrap() == "aiff" {
            let bytes = fs::read(path).unwrap();
            assert_eq!(&bytes[..4], b"FORM");
            assert!(bytes.windows(4).any(|x| x == b"AIFF"));
            continue;
        }
        let decoded = AudioFile::decode(path).unwrap();
        assert_eq!(decoded.sample_rate, 48000);
        if path.extension().unwrap() != "mp3" {
            assert_eq!(decoded.frames.len(), 5280);
            assert!(decoded.frames[4800..].iter().all(|f| *f == [0.0; 2]));
            let error: f32 = decoded.frames[200..4500]
                .iter()
                .enumerate()
                .map(|(i, f)| {
                    let expected =
                        (((i + 200) as f32) * std::f32::consts::TAU * 1000.0 / 48000.0).sin() * 0.5;
                    (f[0] - expected).abs()
                })
                .sum::<f32>()
                / 4300.0;
            assert!(error < 0.001, "resampling/latency {error}");
        }
        assert!(decoded.frames.iter().any(|f| f[0].abs() > 0.2));
        assert!(decoded.frames.iter().all(|f| f[0] == f[1]));
    }
    let bytes = fs::read(&report.paths[0]).unwrap();
    assert_eq!(u16::from_le_bytes([bytes[22], bytes[23]]), 1); // WAV fmt channels
    assert!(
        !fs::read_dir(&temp.0).unwrap().any(|e| e
            .unwrap()
            .path()
            .extension()
            .is_some_and(|x| x == "part"))
    );
}

#[test]
fn pcm_depths_preserve_float_headroom_and_vbr_mp3_decodes() {
    let temp = Temp::new();
    for bits in ["16", "24", "32", "32f"] {
        let report = run(
            snapshot(vec![clip(vec![[1.25, -1.25]; 1024], 48000)]),
            temp.options(&format!("export -n Depth{bits}.wav -bits {bits}")),
        );
        assert_eq!(report.overs, 2048);
        let decoded = AudioFile::decode(&report.paths[0]).unwrap();
        let expected = if bits == "32f" { 1.25 } else { 1.0 };
        assert!((decoded.frames[500][0] - expected).abs() < 0.0001);
        assert!((decoded.frames[500][1] + expected).abs() < 0.0001);
    }
    let data: Vec<_> = (0..4800)
        .map(|i| {
            let s = (i as f32 * 0.1).sin() * 0.25;
            [s, -s]
        })
        .collect();
    let report = run(
        snapshot(vec![clip(data, 48000)]),
        temp.options("export -n Variable.mp3 -vbr 2"),
    );
    assert!(
        AudioFile::decode(&report.paths[0])
            .unwrap()
            .frames
            .iter()
            .any(|f| f[0].abs() > 0.1)
    );
}

#[test]
fn collisions_cancellation_and_codec_errors_leave_no_partial_exports() {
    let temp = Temp::new();
    let make = || snapshot(vec![clip(vec![[0.1; 2]; 1000], 48000)]);
    fs::write(temp.0.join("Keep.flac"), b"user data").unwrap();
    let result = job::run(
        make(),
        temp.options("export -n Keep.[wav,flac]"),
        &AtomicBool::new(false),
        &AtomicU32::new(0),
    );
    assert!(result.is_err());
    assert_eq!(fs::read(temp.0.join("Keep.flac")).unwrap(), b"user data");
    assert_eq!(fs::read_dir(&temp.0).unwrap().count(), 1);
    let result = job::run(
        make(),
        temp.options("export -n Cancel.wav"),
        &AtomicBool::new(true),
        &AtomicU32::new(0),
    );
    assert!(result.unwrap_err().contains("cancelled"));
    assert_eq!(fs::read_dir(&temp.0).unwrap().count(), 1);
    assert!(native::Library::open(c"libhay_does_not_exist.so").is_err());
}

#[test]
fn midi_offline_uses_soundfont_settings_and_preserves_pre_roll_for_cropped_exports() {
    let mut pattern = Pattern::new(Tick(960)).unwrap();
    pattern
        .add_note(InstrumentId(1), Tick(0), Tick(480), 60, 110)
        .unwrap();
    let mut snap = snapshot(Vec::new());
    let instrument = InstrumentId(1);
    let mut track = Track::new("Piano", TrackKind::Synth);
    track.id = snap.inputs[0].id;
    track.instrument = Some(instrument);
    snap.inputs[0].midi = Some(MidiTrackInput {
        index: 0,
        track,
        instrument,
        clips: vec![MidiClip::new("Piano", 0, 0.25, pattern)],
        hilo: None,
        source: VoiceSource::Piano(PianoSnapshot {
            path: PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("assets/soundfonts/UprightPianoKW-20220221.sf2"),
            settings: PianoSettings {
                maximum_polyphony: 64,
                reverb_and_chorus: false,
                ..PianoSettings::default()
            },
            midi: vec![(0xB0, 7, 100), (0xC0, 0, 0)],
            master_volume: 0.7,
            filter: Default::default(),
        }),
    });
    let all = render(&snap, "export -tail 0.1");
    assert!(all[..6000].iter().all(|f| *f == [0.0; 2]));
    assert!(all[6000..].iter().flatten().any(|x| x.abs() > 0.001));
    let crop = render(&snap, "export -start 0.5 -length 0.5");
    assert_eq!(crop.len(), 12000);
    for (a, b) in crop
        .iter()
        .flatten()
        .zip(all[12000..24000].iter().flatten())
    {
        assert!((a - b).abs() < 1e-5);
    }
    let VoiceSource::Piano(piano) = &mut snap.inputs[0].midi.as_mut().unwrap().source else {
        unreachable!()
    };
    piano.filter = elevate::devices::filter::FilterSettings {
        enabled: true,
        cutoff: 40.,
        ..Default::default()
    };
    let filtered = render(&snap, "export -tail 0.1");
    let energy = |frames: &[[f32; 2]]| frames.iter().flatten().map(|x| x * x).sum::<f32>();
    assert!(
        energy(&filtered) < energy(&all) * 0.1,
        "snapshot filter must process the exported SoundFont"
    );
    let VoiceSource::Piano(piano) = &mut snap.inputs[0].midi.as_mut().unwrap().source else {
        unreachable!()
    };
    piano.master_volume = 0.0;
    let silent = render(&snap, "export");
    let peak = silent
        .iter()
        .flatten()
        .fold(0.0_f32, |peak, x| peak.max(x.abs()));
    assert!(peak < 1e-7, "zero master: peak {peak}");
}

#[test]
fn hilo_export_routes_two_pianos_to_master_and_branch_stems() {
    let temp = Temp::new();
    let make = || {
        let mut group = Track::new("Thread", TrackKind::Group);
        group.hilo = Some(HiloMode::RoundRobin);
        let instruments = [InstrumentId(71), InstrumentId(72)];
        let branches: Vec<_> = instruments
            .iter()
            .map(|&instrument| {
                let mut track = Track::new("Piano", TrackKind::Synth);
                track.parent = Some(group.id);
                track.instrument = Some(instrument);
                track
            })
            .collect();
        let mut pattern = Pattern::new(Tick(PPQ * 4)).unwrap();
        for index in 0..4 {
            pattern
                .add_note(
                    instruments[0],
                    Tick(index * PPQ),
                    Tick(PPQ / 2),
                    60 + index as u8,
                    100,
                )
                .unwrap();
        }
        let piano = PianoSnapshot {
            path: PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("assets/soundfonts/UprightPianoKW-20220221.sf2"),
            settings: PianoSettings {
                maximum_polyphony: 64,
                reverb_and_chorus: false,
                ..PianoSettings::default()
            },
            midi: vec![(0xB0, 7, 100), (0xC0, 0, 0)],
            master_volume: 0.7,
            filter: Default::default(),
        };
        let mut snap = snapshot(Vec::new());
        snap.tracks = vec![
            (group.id, "Thread".into()),
            (branches[0].id, "A".into()),
            (branches[1].id, "B".into()),
        ];
        let clip = MidiClip::new("Notes", 0, 0.0, pattern);
        snap.inputs = branches
            .into_iter()
            .enumerate()
            .map(|(branch_index, track)| TrackInput {
                id: track.id,
                parent: None,
                is_return: false,
                sends: Vec::new(),
                source_audible: true,
                audible: true,
                clips: vec![],
                gain: 1.,
                fx_gain: 1.,
                pan: 0.,
                rack: None,
                automation: Default::default(),
                midi: Some(MidiTrackInput {
                    index: branch_index + 1,
                    instrument: instruments[branch_index],
                    track,
                    clips: vec![],
                    source: VoiceSource::Piano(PianoSnapshot {
                        master_volume: if branch_index == 0 { 0.7 } else { 0.3 },
                        ..piano.clone()
                    }),
                    hilo: Some(HiloBranchInput {
                        clips: vec![clip.clone()],
                        group_index: 0,
                        branch_index,
                        instruments: instruments.to_vec(),
                        mode: HiloMode::RoundRobin,
                        weave: None,
                    }),
                }),
            })
            .collect();
        snap
    };
    let master = run(make(), temp.options("export -n HiloMaster.wav -bits 32f"));
    let master = AudioFile::decode(&master.paths[0]).unwrap();
    let mut routed = make();
    let target = routed.tracks[0].0;
    routed.tracks.push((
        Track::new("Sequence", TrackKind::Synth).id,
        "Sequence".into(),
    ));
    for input in &mut routed.inputs {
        let clip = &mut input.midi.as_mut().unwrap().hilo.as_mut().unwrap().clips[0];
        clip.track = 3;
        clip.hilo_target = Some(target);
    }
    let routed = run(routed, temp.options("export -n HiloEnviado.wav -bits 32f"));
    let routed = AudioFile::decode(&routed.paths[0]).unwrap();
    assert_eq!(routed.frames, master.frames);
    let stems = run(
        make(),
        temp.options("export -n HiloStems.wav -individuals -bits 32f"),
    );
    assert_eq!(stems.paths.len(), 2);
    let a = AudioFile::decode(&stems.paths[0]).unwrap();
    let b = AudioFile::decode(&stems.paths[1]).unwrap();
    assert_eq!(master.frames.len(), a.frames.len());
    assert_eq!(a.frames.len(), b.frames.len());
    assert!(a.frames[..6_000].iter().flatten().any(|x| x.abs() > 0.001));
    assert!(b.frames[..6_000].iter().all(|frame| *frame == [0.0; 2]));
    assert!(
        b.frames[24_000..30_000]
            .iter()
            .flatten()
            .any(|x| x.abs() > 0.001)
    );
    let only = run(
        make(),
        temp.options("export -n Solo.wav -tracks 2 -bits 32f"),
    );
    let only = AudioFile::decode(&only.paths[0]).unwrap();
    assert_eq!(only.frames, a.frames);
    for (master, (a, b)) in master.frames.iter().zip(a.frames.iter().zip(&b.frames)) {
        for channel in 0..2 {
            assert!((master[channel] - a[channel] - b[channel]).abs() < 2e-5);
        }
    }
}

#[test]
fn master_fx_processes_master_mix_and_respects_master_fx_flag() {
    let temp = Temp::new();
    let mut snap = snapshot(vec![clip(vec![[0.4, -0.4]; 2400], 48_000)]);
    snap.master_rack = Some(crate::audio::effects::Rack::new(
        crate::audio::effects::Plan::Gain(0.5),
        48_000,
    ));
    let with_fx = run(
        snap.clone(),
        temp.options("export -n MasterFxOn.wav -bits 32f -master-fx on"),
    );
    let with_fx = AudioFile::decode(&with_fx.paths[0]).unwrap();
    assert!((with_fx.frames[1000][0] - 0.2).abs() < 1e-4);

    let without_fx = run(
        snap,
        temp.options("export -n MasterFxOff.wav -bits 32f -master-fx off"),
    );
    let without_fx = AudioFile::decode(&without_fx.paths[0]).unwrap();
    assert!((without_fx.frames[1000][0] - 0.4).abs() < 1e-4);
}

#[test]
fn lufs_normalization_and_true_peak_limiter_preserve_duration_and_hit_targets() {
    let temp = Temp::new();
    let sr = 48_000u32;
    let total_frames = sr as usize; // exact 1.0 s
    let make_sine = |amp: f32| -> Snapshot {
        let frames: Vec<[f32; 2]> = (0..total_frames)
            .map(|i| {
                let s = (i as f32 * std::f32::consts::TAU * 1000.0 / sr as f32).sin() * amp;
                [s, s]
            })
            .collect();
        snapshot(vec![clip(frames, sr)])
    };

    // 1. Two-pass LUFS normalization from quiet signal (~-26 LUFS) to -14 LUFS
    let norm = run(
        make_sine(0.08),
        temp.options("export -n Norm.wav -bits 32f -lufs -14"),
    );
    let norm_audio = AudioFile::decode(&norm.paths[0]).unwrap();
    assert_eq!(
        norm_audio.frames.len(),
        total_frames,
        "two-pass normalization must preserve exact duration"
    );
    let lufs = norm.loudness.integrated_lufs.expect("measured LUFS");
    assert!(
        (lufs - (-14.0)).abs() < 0.25,
        "expected ~-14.0 LUFS, measured {lufs:.2}"
    );
    assert!(
        norm.loudness.applied_gain_db > 5.0,
        "should have applied positive gain, got {:.2} dB",
        norm.loudness.applied_gain_db
    );

    // 2. Single-pass True Peak limiter on hot signal (amp = 1.6 -> > +4 dBTP)
    let lim = run(
        make_sine(1.6),
        temp.options("export -n Lim.wav -bits 32f -tp -1"),
    );
    let lim_audio = AudioFile::decode(&lim.paths[0]).unwrap();
    assert_eq!(
        lim_audio.frames.len(),
        total_frames,
        "lookahead limiter must compensate its latency without losing frames"
    );
    assert_eq!(lim.overs, 0, "True Peak limiter must prevent overs >0 dBFS");
    let tp = lim.loudness.true_peak_dbtp.expect("measured True Peak");
    assert!(
        tp <= -0.95,
        "True Peak must stay under the -1.0 dBTP ceiling, measured {tp:.2} dBTP"
    );
    assert!(
        lim.loudness.max_gain_reduction_db > 3.0,
        "should have recorded real gain reduction, got {:.2} dB",
        lim.loudness.max_gain_reduction_db
    );

    // 3. Combined: LUFS normalization + True Peak ceiling (-9 LUFS / -1 dBTP)
    let combo = run(
        make_sine(0.1),
        temp.options("export -n Combo.wav -bits 32f -lufs -9 -tp -1"),
    );
    let combo_audio = AudioFile::decode(&combo.paths[0]).unwrap();
    assert_eq!(combo_audio.frames.len(), total_frames);
    assert_eq!(combo.overs, 0);
    let combo_tp = combo.loudness.true_peak_dbtp.expect("measured True Peak");
    assert!(
        combo_tp <= -0.95,
        "combined True Peak must remain <= -1 dBTP, measured {combo_tp:.2}"
    );
}

#[test]
fn coopiano_export_preserves_attack_position_stereo_and_repeatability() {
    let mut snap = snapshot(Vec::new());
    let instrument = InstrumentId(73);
    let mut track = Track::new("Grand", TrackKind::Synth);
    track.id = snap.inputs[0].id;
    track.instrument = Some(instrument);
    let mut pattern = Pattern::new(Tick(1920)).unwrap();
    for key in [48, 55, 64, 71] {
        pattern
            .add_note(instrument, Tick(0), Tick(960), key, 92)
            .unwrap();
    }
    let mut piano = crate::instruments::Piano::new_with_id(instrument);
    piano.set_coopiano(true);
    snap.inputs[0].midi = Some(MidiTrackInput {
        index: 0,
        track,
        instrument,
        clips: vec![MidiClip::new("Grand", 0, 0.25, pattern)],
        hilo: None,
        source: VoiceSource::Piano(piano.export_snapshot().unwrap()),
    });
    let wav = render(&snap, "export -tail 0.2");
    assert!(wav[..6000].iter().flatten().all(|x| *x == 0.));
    assert!(wav[6000..].iter().any(|[l, r]| (l - r).abs() > 1e-4));
    assert!(wav.iter().flatten().all(|x| x.is_finite() && x.abs() < 1.));
    assert_eq!(wav, render(&snap, "export -tail 0.2"));
}

#[test]
fn lab_drive_studio_prints_aligned_track_and_master_without_truncation() {
    use crate::audio::effects::{ComponentEffect, Plan, Rack};
    use elevate::musical::fx::FxId;
    let rack = || {
        let desc = elevate::scripting::audio_components::parse(include_str!(
            "../../../assets/scripts/components/audio/lab_drive.lua"
        ))
        .unwrap();
        let fx = ComponentEffect::prepare(Arc::new(desc), 48000).unwrap();
        assert_eq!(fx.latency_samples(), 0);
        fx.set(24, 1.).unwrap();
        fx.set(2, 0.).unwrap();
        let rack = Rack::new(Plan::Component(FxId(814), fx, None), 48000);
        assert_eq!(
            rack.latency_samples(),
            elevate::primitives::lab_drive::LATENCY as u64
        );
        rack
    };
    let make = || {
        let mut data = vec![[0.; 2]; 4800];
        for i in [0, 6, 254, 1372, 2399, 4799] {
            data[i] = [0.4, -0.125];
        }
        snapshot(vec![clip(data, 48000)])
    };
    for cmd in [
        "export -sr 48000",
        "export -sr 48000 -start 0.01 -length 0.09",
    ] {
        let reference = render(&make(), cmd);
        for (track, master) in [(true, false), (false, true), (true, true)] {
            let mut s = make();
            if track {
                s.inputs[0].rack = Some(rack());
            }
            if master {
                s.master_rack = Some(rack());
            }
            let y = render(&s, cmd);
            assert_eq!(y.len(), reference.len(), "track {track}, master {master}");
            assert!(
                y.iter().zip(&reference).all(|(a, b)| a == b),
                "track {track}, master {master} {cmd}"
            );
        }
    }

    // The child is tapped before the group insert. The parent and master
    // each add another 47 samples, which the child stem must not inherit.
    let grouped = |enabled: bool| {
        let mut s = make();
        let child = Stem::Track(s.inputs[0].id);
        let parent = Stem::Track(s.inputs[1].id);
        s.inputs[0].parent = Some(s.inputs[1].id);
        if enabled {
            s.inputs[0].rack = Some(rack());
            s.inputs[1].rack = Some(rack());
            s.master_rack = Some(rack());
        }
        let mut taps = StemBuffers::from([(child, [[0.; 2]; 256]), (parent, [[0.; 2]; 256])]);
        let mut printed = Vec::new();
        render::render(
            s,
            &ExportOptions::parse("export -sr 48000 -master").unwrap(),
            &mut taps,
            &AtomicBool::new(false),
            |block, stems, range, _| {
                printed.extend(range.map(|i| [block[i], stems[&child][i], stems[&parent][i]]));
                Ok(())
            },
        )
        .unwrap();
        printed
    };
    let reference = grouped(false);
    assert!(reference[4799].iter().all(|v| v[0] > 0.));
    assert!(
        grouped(true) == reference,
        "misaligned group, child or master"
    );
}

#[test]
fn export_batch_rejects_duplicates_empty_files_and_dangling_targets() {
    let tmp = Temp::new();
    let target = tmp.0.join("master.wav");
    let mut batch = files::Batch::new();
    drop(batch.create(&target).unwrap());
    assert!(batch.create(&target).is_err());
    assert!(batch.commit().is_err());
    assert!(!target.exists());
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(tmp.0.join("missing"), &target).unwrap();
        assert!(files::Batch::new().create(&target).is_err());
        assert!(target.is_symlink());
    }
    let name = files::track_name(&"楽器 /".repeat(1000));
    assert!(name.len() <= 100 && !name.contains('/'));
}
#[cfg(unix)]
#[test]
fn export_batch_keeps_replacement_and_rolls_back_its_own_output() {
    use std::io::Write;
    let tmp = Temp::new();
    let a = tmp.0.join("a.wav");
    let b = tmp.0.join("b.wav");
    let mut batch = files::Batch::new();
    for name in [&a, &b] {
        batch.create(name).unwrap().write_all(b"signal").unwrap();
    }
    fs::write(&b, b"unrelated").unwrap();
    assert!(batch.commit().is_err());
    assert!(!a.exists());
    assert_eq!(fs::read(&b).unwrap(), b"unrelated");
    let mut batch = files::Batch::new();
    let _keep_open = batch.create(&a).unwrap();
    let part = fs::read_dir(&tmp.0)
        .unwrap()
        .flatten()
        .find(|f| f.path().extension().is_some_and(|x| x == "part"))
        .unwrap()
        .path();
    fs::remove_file(&part).unwrap();
    fs::write(&part, b"someone else's file").unwrap();
    assert!(batch.commit().is_err());
    assert_eq!(fs::read(part).unwrap(), b"someone else's file");
}

#[test]
fn extreme_float_file_is_refused_before_it_reaches_a_track() {
    use std::io::Write;
    let tmp = Temp::new();
    let path = tmp.0.join("bad-float.wav");
    let mut wav = fs::File::create_new(&path).unwrap();
    wav.write_all(b"RIFF").unwrap();
    wav.write_all(&44u32.to_le_bytes()).unwrap();
    wav.write_all(b"WAVEfmt ").unwrap();
    wav.write_all(&16u32.to_le_bytes()).unwrap();
    wav.write_all(&3u16.to_le_bytes()).unwrap();
    wav.write_all(&2u16.to_le_bytes()).unwrap();
    wav.write_all(&48000u32.to_le_bytes()).unwrap();
    wav.write_all(&384000u32.to_le_bytes()).unwrap();
    wav.write_all(&8u16.to_le_bytes()).unwrap();
    wav.write_all(&32u16.to_le_bytes()).unwrap();
    wav.write_all(b"data").unwrap();
    wav.write_all(&8u32.to_le_bytes()).unwrap();
    wav.write_all(&0.5f32.to_le_bytes()).unwrap();
    wav.write_all(&(-1e18f32).to_le_bytes()).unwrap();
    drop(wav);
    assert!(matches!(AudioFile::decode(&path),Err(e) if e.contains("Extreme level")));
}
