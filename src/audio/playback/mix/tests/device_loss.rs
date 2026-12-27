//! Opt-in integration test. Run only against a private PipeWire server with
//! a null sink named jap_test_sink. The harness restarts it on the two markers.
use super::*;
use crate::audio::device::AudioConfig;
use std::time::{Duration, Instant};

#[test]
#[ignore = "needs an isolated PipeWire server with controlled disconnects"]
fn recover_shared_output_after_server_restart() {
    let mode = std::env::var("JAP_TEST_PRIVATE_PIPEWIRE").unwrap();
    let audio = AudioConfig {
        output: Some("pipewire:jap_test_sink".into()),
        sample_rate: Some(48_000),
        ..Default::default()
    };
    let id = InstrumentId(41);
    let mut piano = Track::new("Live recovery", elevate::musical::track::TrackKind::Synth);
    piano.instrument = Some(id);
    let key_track = piano.id;
    let mut instrument = track(key_track.0, vec![]);
    instrument.midi = Some(MidiTrackInput {
        index: 1,
        track: piano,
        instrument: id,
        clips: vec![],
        source: VoiceSource::Piano(crate::audio::piano::PianoSnapshot {
            path: std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("assets/soundfonts/UprightPianoKW-20220221.sf2"),
            settings: Default::default(),
            midi: vec![],
            master_volume: 0.7,
            filter: Default::default(),
        }),
        hilo: None,
    });
    let capture = (mode == "record").then(|| {
        let mut input = audio.clone();
        input.input = audio.output.clone();
        let path = std::path::PathBuf::from(std::env::var_os("PIPEWIRE_RUNTIME_DIR").unwrap())
            .join(format!("test-take-{}.wav", std::process::id()));
        crate::audio::recorder::AudioRecorder::start(&input, path, true, true).unwrap()
    });
    let mut player = PreparedPlayback::load(
        vec![
            track(900, vec![clip([0.125, -0.125], 0., 48_000 * 12)]),
            instrument,
        ],
        None,
        120.,
        Meter::default(),
        audio,
        vec![],
        &PlaybackCache::default(),
    )
    .unwrap()
    .start(
        2.,
        120.,
        Meter::default(),
        UtilitySlot::default(),
        1.,
        None,
        Some((1., 18.)),
        Arc::new(MetronomeControl::default()),
        0,
        |_| {},
    )
    .unwrap();
    let start = Instant::now();
    let mut ready = false;
    let mut lost = None;
    let mut paused_at = 0.;
    loop {
        assert!(
            start.elapsed() < Duration::from_secs(22),
            "timeout at beat {}",
            player.beat()
        );
        let now = Instant::now();
        let result = player.poll_output(mode != "record");
        if let Err(err) = result {
            eprintln!(
                "terminal {err}, beat {:.5} in {:?}",
                player.beat(),
                start.elapsed()
            );
            assert!(ready);
            if let Some(recorder) = capture {
                let take = recorder.finish().unwrap();
                let wav = AudioFile::decode(&take.path).unwrap();
                assert_eq!(wav.frames.len() as u64, take.frames);
                assert!(wav.frames.len() > 1024);
                assert!(wav.frames.iter().any(|v| v[0] > 0.05 && v[1] < -0.05));
                eprintln!("JAP_TEST_TAKE {} frames decoded", take.frames);
                std::fs::remove_file(take.path).unwrap();
            }
            assert!(match mode.as_str() {
                "record" => !player.reconnecting(),
                "timeout" => lost.is_some() && player.failed(),
                _ => false,
            });
            return;
        }
        if !ready && player.beat() >= 2.5 && player.track_peak(TrackId(900)) > 0.1 {
            ready = true;
            eprintln!("JAP_TEST_DISCONNECT {:.5}", player.beat());
        }
        if player.reconnecting() {
            if lost.is_none() {
                paused_at = player.beat();
                lost = Some(now);
                player.set_gain(TrackId(900), 0.5);
                // A long burst during the gap must leave room for a key release.
                for _ in 0..600 {
                    assert!(player.send_live_midi(
                        id,
                        MidiMessage::NoteOn {
                            note: 72,
                            velocity: 110
                        }
                    ));
                }
                assert!(player.send_live_midi(id, MidiMessage::NoteOff { note: 61 }));
                eprintln!("JAP_TEST_PAUSED {paused_at:.5}");
            }
            if mode == "cancel" && now.duration_since(lost.unwrap()) > Duration::from_millis(125) {
                let state = player.state.clone();
                drop(player);
                let at = state.position.load(Ordering::Acquire);
                std::thread::sleep(Duration::from_millis(1200));
                assert_eq!(state.position.load(Ordering::Acquire), at);
                return;
            }
        } else if let Some(when) = lost {
            let beat = player.beat();
            assert_eq!(mode, "recover");
            assert!(
                beat > paused_at && beat - paused_at < 0.5,
                "jumped {paused_at} → {beat}"
            );
            eprintln!(
                "JAP_TEST_RESUMED {beat:.5} after {:?}",
                now.duration_since(when)
            );
            std::thread::sleep(Duration::from_millis(200));
            assert!(player.beat() > beat);
            assert!((player.track_peak(TrackId(900)) - 0.0625).abs() < 0.001);
            assert!(
                player.track_meter(key_track).hold < 1e-6,
                "stale note burst"
            );
            assert!(player.send_live_midi(
                id,
                MidiMessage::NoteOn {
                    note: 72,
                    velocity: 110
                }
            ));
            std::thread::sleep(Duration::from_millis(120));
            assert!(
                player.track_meter(key_track).hold > 0.001,
                "live keyboard did not resume"
            );
            assert!(player.send_live_midi(id, MidiMessage::NoteOff { note: 72 }));
            assert!(player.device_xruns() < 100);
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}
