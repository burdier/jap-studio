use super::*;
use std::f32::consts::TAU;

fn add_hit(audio: &mut [StereoFrame], rate: u32, hz: f32, amp: f32) {
    for (i, frame) in audio.iter_mut().take(rate as usize / 32).enumerate() {
        let t = i as f32 / rate as f32;
        let x = amp * (TAU * hz * t).cos() * (-120. * t).exp();
        *frame = [x, 0.75 * x];
    }
}

#[test]
fn stem_preserves_leading_rest_off_grid_accent_and_last_partial_beat() {
    for rate in [44_100, 48_000] {
        let mut pcm = vec![[0.; 2]; rate as usize * 7 / 8];
        let frames = |t: f64| (f64::from(rate) * t).round() as usize;
        add_hit(&mut pcm[frames(0.125)..], rate, 83., 0.8);
        add_hit(&mut pcm[frames(0.362)..], rate, 5600., 0.2);
        add_hit(&mut pcm[frames(0.730)..], rate, 119., 0.6);
        let id = InstrumentId(3);
        let bank = build(&pcm, rate, 120., id).unwrap();
        assert_eq!(bank.pattern.length(), Tick(7 * PPQ / 4));
        let notes = bank.pattern.notes();
        assert_eq!(notes.len(), 3);
        assert_eq!(bank.params.active_cuts().count(), 2);
        for (i, (note, seconds)) in notes.iter().zip([0.125, 0.362, 0.730]).enumerate() {
            let target = (seconds * 2. * PPQ as f64).round() as i64;
            assert!((note.start.0 - target).abs() <= 3);
            assert_eq!((note.instrument, note.pitch), (id, FIRST_KEY + i as u8));
            assert!(note.duration.0 > 0);
            assert!(note.start.0 + note.duration.0 <= bank.pattern.length().0);
        }
        assert!(notes[0].velocity > notes[2].velocity && notes[2].velocity > notes[1].velocity);
        assert!(
            bank.frames
                .iter()
                .flatten()
                .all(|v| v.is_finite() && v.abs() <= 1.)
        );
    }
}

#[test]
fn more_hits_than_the_limit_share_pads_without_losing_the_last_bar() {
    let rate = 16_000;
    let hits = LIMIT + 16;
    let mut pcm = vec![[0.; 2]; hits * 2000];
    for i in 0..hits {
        let hz = if i % 2 == 0 { 75. } else { 6200. };
        add_hit(&mut pcm[i * 2000..], rate, hz, 0.7);
    }
    let bank = build(&pcm, rate, 96., InstrumentId(7)).unwrap();
    let notes = bank.pattern.notes();
    assert_eq!(notes.len(), hits);
    assert_eq!(notes[hits - 1].start, Tick((hits as i64 - 1) * PPQ / 5));
    let count = bank.params.active_cuts().count() + 1;
    assert!((2..=LIMIT).contains(&count));
    assert!(
        notes
            .iter()
            .all(|n| (FIRST_KEY..FIRST_KEY + count as u8).contains(&n.pitch))
    );
    assert_ne!(notes[0].pitch, notes[1].pitch);
    assert_eq!(notes[1].pitch, notes[hits - 1].pitch);
}

#[test]
fn silence_and_invalid_input_do_not_produce_an_instrument() {
    let id = InstrumentId(2);
    assert!(build(&[[0.; 2]; 8_000], 8_000, 120., id).is_err());
    assert!(build(&[[0.5; 2]; 80], 0, 120., id).is_err());
    assert!(build(&[[f32::NAN; 2]; 80], 8_000, 120., id).is_err());
    assert!(build(&[[0.5; 2]; 80], 8_000, f64::NAN, id).is_err());
}

#[test]
fn generated_bank_reloads_plays_the_mapped_keys_and_never_overwrites_assets() {
    use super::super::{prepare, write_new_wav_f32};
    use crate::{
        audio::AudioFile,
        instruments::sampler::{SampleAsset, Sampler},
    };
    use elevate::{
        musical::{
            clip::MidiClip,
            track::{Track, TrackKind},
        },
        project::{ProjectDoc, ProjectSampler},
    };
    let dir = std::env::temp_dir().join(format!("jap-drum-bank-{:016x}", fastrand::u64(..)));
    std::fs::create_dir(&dir).unwrap();
    let source = dir.join("drums.wav");
    let mut pcm = vec![[0.; 2]; 24_000];
    add_hit(&mut pcm, 48_000, 94., 0.8);
    add_hit(&mut pcm[12_000..], 48_000, 6200., 0.18);
    write_new_wav_f32(&source, 48_000, &pcm).unwrap();
    let file = AudioFile::decode(&source).unwrap();
    let map = prepare(&file, 120.).unwrap();
    let path = dir.join("drm-pads.wav");
    let bytes = std::fs::read(&path).unwrap();
    assert_eq!(map.asset.source, path);
    assert!(prepare(&file, 120.).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), bytes);
    assert_eq!(AudioFile::decode(&source).unwrap().frames, pcm);
    let mut track = Track::new("Hay Chop", TrackKind::Synth);
    track.instrument = Some(map.id);
    track.muted = true;
    let doc = ProjectDoc::from_tracks("Drums", &[track]).unwrap();
    let sampler = ProjectSampler {
        id: map.id,
        source: path.to_str().unwrap().to_owned(),
        params: map.params.clone(),
    };
    doc.set_samplers(std::slice::from_ref(&sampler)).unwrap();
    doc.reconcile_midi_clips(&[MidiClip::new("Pads", 0, 4., map.pattern.clone())])
        .unwrap();
    let reopened = ProjectDoc::import(&doc.snapshot().unwrap()).unwrap();
    let (tracks, clips) = reopened.materialize_midi_session().unwrap();
    let state = reopened.samplers().unwrap().remove(0);
    assert_eq!(state, sampler);
    assert_eq!(tracks[0].instrument, Some(state.id));
    assert!(tracks[0].muted);
    assert_eq!(clips[0].start_beat, 4.);
    assert_eq!(clips[0].pattern, map.pattern);
    let asset = SampleAsset::load(std::path::Path::new(&state.source)).unwrap();
    let mut engine = Sampler::prepare(asset, state.params).unwrap();
    assert_eq!(clips[0].pattern.notes().len(), 2);
    let mut peaks = Vec::new();
    for note in clips[0].pattern.notes() {
        engine.note_on(note.pitch, note.velocity);
        let mut l = [0.; 8192];
        let mut r = [0.; 8192];
        engine.render(&mut l, &mut r);
        engine.note_off(note.pitch);
        peaks.push(l.iter().chain(&r).fold(0f32, |p, x| p.max(x.abs())));
    }
    assert!(
        peaks[0] > peaks[1] && peaks[1] > 1e-4,
        "rendered peaks: {peaks:?}"
    );
    drop(engine);
    drop(map);
    std::fs::remove_file(source).unwrap();
    std::fs::remove_file(path).unwrap();
    std::fs::remove_dir(dir).unwrap();
}
