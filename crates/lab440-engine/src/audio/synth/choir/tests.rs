use super::super::NativeSynthEngine;
use crate::devices::synth::{SynthEngineKind, choir, param};

fn held(index: usize, sr: u32, block: usize) -> Vec<f32> {
    let mut engine = NativeSynthEngine::new(choir::preset(index), sr);
    let mut l = vec![0.; sr as usize / 2];
    let mut r = l.clone();
    engine.midi(0x90, 57, 106);
    for (left, right) in l.chunks_mut(block).zip(r.chunks_mut(block)) {
        engine.render(left, right);
    }
    assert!(l.iter().chain(&r).all(|x| x.is_finite() && x.abs() <= 1.));
    assert!(l.iter().map(|x| x * x).sum::<f32>() / l.len() as f32 > 1e-6);
    l
}

#[test]
fn sustained_vowels_keep_their_timing_across_callback_sizes() {
    for i in 0..choir::NAMES.len() {
        let sr = [44100, 48000, 96000, 32000, 48000][i];
        assert_eq!(held(i, sr, 73), held(i, sr, 512));
    }
}

#[test]
fn pedal_motion_and_emergency_stop_with_a_full_choir() {
    let mut engine = NativeSynthEngine::new(choir::preset(1), 48000);
    let (mut l, mut r) = ([0.; 256], [0.; 256]);
    engine.midi(0xb0, 64, 127);
    for note in 48..60 {
        engine.note_on(note, 120, 0.);
    }
    for i in 0..70 {
        engine.control_param_normalized(param::SHAPE, (i % 2) as f32);
        engine.control_param_normalized(param::TONE, (i % 3) as f32 * 0.5);
        engine.control_param_normalized(param::OSC_A_LEVEL, (i % 4) as f32 / 3.);
        engine.render(&mut l, &mut r);
        assert!(l.iter().chain(&r).all(|x| x.is_finite() && x.abs() <= 1.));
    }
    for note in 48..60 {
        engine.note_off(note);
    }
    engine.midi(0xb0, 102, 0);
    assert_eq!(engine.params().engine, SynthEngineKind::Choir);
    assert_eq!(engine.active_voices(), 12);
    engine.midi(0xb0, 64, 0);
    for _ in 0..520 {
        engine.render(&mut l, &mut r);
    }
    assert_eq!(engine.active_voices(), 0);
    engine.panic();
    engine.render(&mut l, &mut r);
    assert!(l.iter().chain(&r).all(|x| x.abs() < 1e-6));
}

#[test]
fn live_vowel_change_is_audible_on_the_same_held_note() {
    let mut a = NativeSynthEngine::new(choir::preset(0), 48000);
    let mut b = NativeSynthEngine::new(choir::preset(0), 48000);
    let (mut left, mut right, mut other) = ([0.; 1024], [0.; 1024], [0.; 1024]);
    for e in [&mut a, &mut b] {
        e.note_on(57, 100, 0.);
        for _ in 0..10 {
            e.render(&mut left, &mut right);
        }
    }
    let (_, x, y, _) = choir::VOWELS[0];
    b.control_param(param::SHAPE, x);
    b.control_param(param::TONE, y);
    for _ in 0..4 {
        a.render(&mut left, &mut right);
        b.render(&mut other, &mut right);
    }
    assert!(
        left.iter()
            .zip(other)
            .map(|(a, b)| (a - b).abs())
            .sum::<f32>()
            > 0.5
    );
}

use super::super::{EnvStage, NoteAction, midi_to_hz};

fn run(engine: &mut NativeSynthEngine, frames: usize) -> Vec<f32> {
    let mut left = vec![0.; frames];
    let mut right = left.clone();
    engine.render(&mut left, &mut right);
    assert!(
        left.iter()
            .chain(&right)
            .all(|x| x.is_finite() && x.abs() <= 1.)
    );
    left
}

#[test]
fn short_rests_keep_the_vocal_tract_long_rests_and_repeats_reattack() {
    for (gap, link, next, joined) in [
        (0, 0.84, 64, true),
        (4320, 0.84, 64, true),
        (7800, 0.84, 64, false),
        (1800, 0., 64, false),
        (1600, 0.84, 60, false),
        (0, 0.84, 72, false),
    ] {
        let mut p = choir::preset(2);
        p.glide = link;
        let mut e = NativeSynthEngine::new(p, 48000);
        e.note_on(60, 104, 0.);
        run(&mut e, 12000);
        e.note_off(60);
        run(&mut e, gap);
        let prior = e.voices.iter().find(|v| v.active).unwrap().choir.people[0].phase;
        e.note_on(next, 77, 0.);
        let v = e
            .voices
            .iter()
            .find(|v| v.active && v.note == next && v.stage != EnvStage::StealFade)
            .unwrap();
        assert_eq!(v.choir.elapsed > 0, joined);
        if joined {
            assert_eq!(v.choir.people[0].phase, prior);
            assert!(v.env > 0.65);
            assert_eq!(v.freq, midi_to_hz(60));
            run(&mut e, 4800);
            let v = e.voices.iter().find(|v| v.active).unwrap();
            assert!((v.freq - midi_to_hz(next)).abs() < 0.01);
            assert!((v.velocity - 77. / 127.).abs() < 0.001);
        }
    }
}

fn on() -> NoteAction {
    NoteAction::On {
        velocity: 100,
        pan: 0,
        slide: 64,
        pressure: 0,
        cents: None,
    }
}

#[test]
fn solo_preserves_a_phrase_and_ignores_old_key_releases() {
    let mut e = NativeSynthEngine::new(choir::preset(4), 48000);
    let id = |i| (Some(5), i);
    e.scheduled_mpe(id(1), 60, on());
    run(&mut e, 11000);
    e.scheduled_mpe(id(2), 65, on());
    run(&mut e, 4200);
    e.scheduled_mpe(id(3), 60, on());
    e.scheduled_mpe(id(1), 60, NoteAction::Off);
    e.scheduled_mpe(id(2), 65, NoteAction::Off);
    run(&mut e, 4200);
    assert_eq!(e.active_voices(), 1);
    let v = e.voices.iter().find(|v| v.active).unwrap();
    assert_eq!(v.note_id, Some(id(3)));
    assert!(v.env > 0.98 && v.stage == EnvStage::Sustain);
    e.scheduled_mpe(id(3), 60, NoteAction::Off);
    run(&mut e, 60000);
    assert_eq!(e.active_voices(), 0);
}

#[test]
fn held_chord_pedal_and_independent_channels_do_not_steal_one_another() {
    let mut e = NativeSynthEngine::new(choir::preset(2), 48000);
    for n in [60, 64, 67] {
        e.midi(0x90, n, 105);
    }
    e.midi(0x91, 60, 105);
    run(&mut e, 8000);
    assert_eq!(e.active_voices(), 4);
    e.midi(0xb0, 64, 127);
    e.midi(0x80, 60, 0);
    e.midi(0x90, 62, 100);
    e.midi(0xb0, 64, 0);
    run(&mut e, 48000);
    assert_eq!(e.active_voices(), 4);
    assert!(
        e.voices
            .iter()
            .any(|v| v.active && v.note == 60 && v.channel == 1)
    );
    assert!(
        !e.voices
            .iter()
            .any(|v| v.active && v.note == 60 && v.channel == 0)
    );
    e.midi(0xb0, 120, 0);
    assert!(run(&mut e, 2048).iter().all(|x| x.abs() < 1e-6));
}

#[test]
fn nasal_path_changes_the_spectrum_without_changing_pitch_or_randomness() {
    let mut p = choir::preset(4);
    p.voice.osc_b_level = 0.;
    let mut a = NativeSynthEngine::new(p.clone(), 44100);
    p.voice.osc_b_level = 1.;
    let mut b = NativeSynthEngine::new(p, 44100);
    for e in [&mut a, &mut b] {
        e.note_on(57, 103, 0.);
    }
    let dry = run(&mut a, 22050);
    let nasal = run(&mut b, 22050);
    assert_eq!(
        a.voices[0].choir.people[0].phase,
        b.voices[0].choir.people[0].phase
    );
    let diff: f32 = dry.iter().zip(&nasal).map(|(x, y)| (x - y) * (x - y)).sum();
    assert!(diff > 0.001 * dry.iter().map(|x| x * x).sum::<f32>());
}

#[test]
fn held_vowel_gestures_keep_evolving_independently_after_the_attack() {
    let mut a = super::gesture::Gesture::new(17, 0.);
    let mut b = super::gesture::Gesture::new(83, 0.);
    let mut low = [f32::INFINITY; 5];
    let mut high = [f32::NEG_INFINITY; 5];
    for tick in 0..750 {
        let x = a.update(0.004, 1., 0., 0.38, 0., 0.);
        let y = b.update(0.004, 1., 0., 0.38, 0., 0.);
        if tick < 150 {
            continue;
        }
        // A fixed offset between two otherwise identical gestures would
        // leave these differences constant throughout a sustained vowel.
        let delta = [
            x.front - y.front,
            x.open - y.open,
            x.effort - y.effort,
            x.air - y.air,
            x.vibrato - y.vibrato,
        ];
        for (i, value) in delta.into_iter().enumerate() {
            assert!(value.is_finite());
            low[i] = low[i].min(value);
            high[i] = high[i].max(value);
        }
    }
    for (i, gesture) in ["front", "open", "effort", "air", "vibrato"]
        .iter()
        .enumerate()
    {
        assert!(high[i] - low[i] > 1e-4, "locked {gesture} on a held vowel");
    }
}

#[test]
fn singers_take_individual_paths_to_the_same_pitch_in_legato() {
    let mut p = choir::preset(2);
    p.time = 0.8;
    p.motion = 0.;
    p.voice.osc_a_detune = 0.;
    let n = choir::singers(p.voice.osc_a_level);
    let mut e = NativeSynthEngine::new(p, 48000);
    e.note_on(60, 100, 0.);
    run(&mut e, 14400); // All staggered entries have reached sustain.

    // A 1 ms window contains less than one glottal cycle at these pitches.
    // Measure each singer's actual frequency, independent of starting phase.
    let phases = |engine: &NativeSynthEngine| {
        let v = engine.voices.iter().find(|v| v.active).unwrap();
        v.choir.people.each_ref().map(|s| s.phase)
    };
    for (from, to) in [(60, 67), (67, 62)] {
        e.note_off(from);
        e.note_on(to, 100, 0.);
        assert_eq!(e.active_voices(), 1);
        let mut widest = 0_f32;
        for ms in 0..200 {
            let before = phases(&e);
            e.render(&mut [0.; 48], &mut [0.; 48]);
            let after = phases(&e);
            let mut low = f32::INFINITY;
            let mut high = 0_f32;
            for i in 0..n {
                let hz = (after[i] - before[i]).rem_euclid(1.) * 1000.;
                low = low.min(hz);
                high = high.max(hz);
                if ms >= 170 {
                    assert!(
                        (hz - midi_to_hz(to)).abs() < 1.,
                        "singer {i} stuck at {hz} Hz"
                    );
                }
            }
            widest = widest.max(high - low);
        }
        assert!(widest > 1., "all singers made the same glide");
    }
}

#[test]
fn propagation_changes_the_vowel_and_bypasses_without_a_residual_tail() {
    let patch = choir::preset(2);
    assert_eq!(patch.get_param(choir::PROPAGATION), 0.);
    let mut dry = NativeSynthEngine::new(patch.clone(), 48000);
    let mut wet = NativeSynthEngine::new(patch, 48000);
    for e in [&mut dry, &mut wet] {
        e.note_on(57, 100, 0.);
    }
    assert_eq!(run(&mut wet, 12000), run(&mut dry, 12000));
    wet.control_param_normalized(choir::PROPAGATION, 0.65);
    let a = run(&mut dry, 12000);
    let b = run(&mut wet, 12000);
    assert!(a.iter().zip(b).map(|(x, y)| (x - y).abs()).sum::<f32>() > 1.);
    wet.control_param_normalized(choir::PROPAGATION, 0.);
    run(&mut wet, 10000);
    run(&mut dry, 10000);
    // The downstream room retains its own tail. Compare before the room.
    fn next(engine: &mut NativeSynthEngine) -> [f32; 2] {
        let src = engine.wt.choir.as_deref().unwrap();
        let voice = engine.voices.iter_mut().find(|v| v.active).unwrap();
        voice.choir_frame(&engine.params, 48000., 1., 0., src)
    }
    for _ in 0..512 {
        assert_eq!(next(&mut wet), next(&mut dry));
    }
}

#[test]
fn tube_is_block_independent_with_automated_area_and_length() {
    for sr in [8000, 44100, 48000, 96000, 192000] {
        let mut p = choir::preset(4);
        p.voice.sub_level = 1.;
        let mut a = NativeSynthEngine::new(p.clone(), sr);
        let mut b = NativeSynthEngine::new(p, sr);
        for e in [&mut a, &mut b] {
            e.note_on(50, 105, 0.);
        }
        for (i, (_, x, y, _)) in choir::VOWELS.into_iter().enumerate() {
            for e in [&mut a, &mut b] {
                e.control_param(param::SHAPE, x);
                e.control_param(param::TONE, y);
                e.control_param(choir::NASAL, (i % 2) as f32);
                e.control_param(param::FILTER_RES, (i % 2) as f32);
            }
            let whole = run(&mut a, 2048);
            let parts = (0..16).flat_map(|_| run(&mut b, 128)).collect::<Vec<_>>();
            assert_eq!(whole, parts);
            assert!(whole.iter().any(|x| x.abs() > 0.00001));
        }
    }
}

#[test]
fn damped_guides_lose_energy_and_the_velum_changes_the_response() {
    use super::{
        Singer,
        waveguide::{Guide, profile},
    };
    let singer = Singer::new(458, 0, 48000.);
    let mut responses = Vec::new();
    for nasal in [0., 1.] {
        let mut guide = Guide::default();
        guide.tune(profile(0.49, 0.88), nasal, 48000., 1., &singer);
        let y: Vec<_> = (0..6000)
            .map(|i| guide.process(f32::from(i == 0), 0.004))
            .collect();
        assert!(y.iter().all(|x| x.is_finite() && x.abs() < 1.));
        assert!(y[4800..].iter().all(|x| x.abs() < 1e-7));
        guide.suspend();
        guide.tune(profile(0.49, 0.88), nasal, 48000., 1., &singer);
        assert_eq!(guide.process(0., 0.004), 0.);
        responses.push(y);
    }
    assert!(
        responses[0]
            .iter()
            .zip(&responses[1])
            .map(|(a, b)| (a - b).abs())
            .sum::<f32>()
            > 0.1
    );
}

#[test]
fn pitch_settles_after_entry_and_only_the_released_singers_relax() {
    let mut clean = super::gesture::Gesture::new(17, 0.);
    let mut sung = super::gesture::Gesture::new(17, 0.);
    for tick in 0..150 {
        let held = clean.update(0.004, 1., 0., 1., 0., 0.);
        let voice = sung.update(0.004, 1., 0., 1., 1., 0.);
        assert_eq!(held.cents, 0.);
        if tick == 0 {
            assert!(voice.cents.abs() > 0.1);
        }
        if tick > 50 {
            assert_eq!(voice.cents, held.cents);
        }
    }
    let held = clean.update(0.004, 1., 0., 1., 0., 0.);
    let tail = sung.update(0.004, 1., 0., 1., 1., 0.18);
    assert!(tail.air > held.air && tail.open < held.open);
    assert!(tail.effort < held.effort && tail.gain < held.gain);
    assert!(tail.vibrato < 0.5 * held.vibrato);
}

#[test]
fn pedal_and_link_window_postpone_the_end_of_the_vowel() {
    let mut p = choir::preset(0);
    p.glide = 1.;
    let vibrato = |e: &NativeSynthEngine| {
        let v = e.voices.iter().find(|v| v.active).unwrap();
        v.choir.people[0].current.vibrato
    };
    for pedal in [false, true] {
        let mut e = NativeSynthEngine::new(p.clone(), 48000);
        e.note_on(57, 110, 0.);
        run(&mut e, 24000);
        let voice = e.voices.iter().find(|v| v.active).unwrap();
        assert_eq!(voice.choir.people[0].current.cents, 0.);
        if pedal {
            e.midi(0xb0, 64, 127);
        }
        e.note_off(57);
        run(&mut e, if pedal { 12000 } else { 7200 });
        assert!(vibrato(&e) > 0.8);
        // Releasing a deferred note bypasses the link window.
        if pedal {
            e.midi(0xb0, 64, 0);
        }
        run(&mut e, 9600);
        assert!(vibrato(&e) < 0.4);
    }
}
