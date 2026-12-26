use super::*;

fn processor(mode: f32) -> Granular {
    let mut g = Granular::new(ProcessSpec::new(48000.).unwrap());
    g.set_parameter(ParameterId(10), mode).unwrap();
    g.set_parameter(ParameterId(5), 100.).unwrap();
    g
}
fn input() -> Vec<StereoFrame> {
    (0..96000)
        .map(|i| {
            let x = (i as f32 * 0.037).sin() * 0.7;
            [x, -0.4 * x]
        })
        .collect()
}
#[test]
fn modes_are_distinct_bounded_and_block_invariant() {
    let source = input();
    let mut outputs = vec![];
    for mode in 0..3 {
        let mut g = processor(mode as f32);
        let mut whole = source.clone();
        g.process(&mut whole);
        assert!(whole.iter().flatten().all(|x| x.abs() <= 0.701));
        assert!(
            whole
                .iter()
                .skip(48000)
                .any(|x| x[0].abs() > 0.1 && x[1].abs() > 0.03)
        );
        g.reset();
        let mut split = source.clone();
        for b in split.chunks_mut(127) {
            g.process(b)
        }
        assert_eq!(whole, split);
        assert!(!outputs.contains(&whole));
        outputs.push(whole);
        g.reset();
        let mut silent = vec![[0.; 2]; 96000];
        g.process(&mut silent);
        assert!(silent.iter().flatten().all(|&x| x == 0.));
    }
}
#[test]
fn restore_freeze_waits_for_sound_then_releases() {
    let mut g = processor(0.);
    g.set_parameter(ParameterId(6), 1.).unwrap();
    g.process(&mut vec![[0.; 2]; 96000]);
    assert!(!g.held);
    g.process(&mut input());
    assert!(g.held);
    let mut tail = vec![[0.; 2]; 96000];
    g.process(&mut tail);
    assert!(tail[48000..].iter().any(|f| f[0].abs() > 0.1));
    g.set_parameter(ParameterId(6), 0.).unwrap();
    tail.fill([0.; 2]);
    g.process(&mut tail);
    assert!(tail[48000..].iter().all(|f| *f == [0.; 2]));
}
#[test]
fn pitch_reverse_and_clock_control_grain_motion() {
    let mut g = processor(2.);
    g.set_parameter(ParameterId(2), 12.).unwrap();
    g.set_parameter(ParameterId(8), 2.).unwrap();
    g.set_tempo_bpm(90.);
    g.process(&mut [[0.; 2]; 1]);
    assert_eq!(g.grains[0].speed, -2.);
    assert_eq!(g.until_next, 15999.);
    let mut h = processor(1.);
    h.process(&mut [[0.; 2]; 1]);
    assert_eq!(h.active, 2);
    assert!((h.grains[1].speed - 1.498307).abs() < 0.00001);
}
#[test]
fn bypass_and_dry_are_transparent_and_invalid_controls_rejected() {
    let mut g = processor(0.);
    for (id, v) in [(0, 0.), (1, f32::NAN), (6, 0.5), (10, 3.), (99, 1.)] {
        assert!(g.set_parameter(ParameterId(id), v).is_err());
    }
    g.set_parameter(ParameterId(5), 0.).unwrap();
    let mut frames = input();
    g.process(&mut frames);
    assert_eq!(frames, input());
    g.set_parameter(ParameterId(5), 100.).unwrap();
    g.set_bypassed(true);
    g.process(&mut frames);
    assert_eq!(frames, input());
}

#[test]
fn upper_octave_is_band_limited_without_dulling_the_passband() {
    for mode in [0., 1., 2.] {
        let rms = |freq: f64| {
            let mut g = processor(mode);
            g.set_v2(true);
            g.set_v3(true);
            for (key, val) in [(0, 120.), (1, 24.), (2, 12.), (3, 0.), (4, 0.), (7, 0.)] {
                g.set_parameter(ParameterId(key), val).unwrap();
            }
            let mut s: Vec<_> = (0..96000)
                .map(|i| [(std::f64::consts::TAU * freq * i as f64 / 48000.).sin() as f32; 2])
                .collect();
            g.process(&mut s);
            (s[48000..].iter().map(|v| v[0] * v[0]).sum::<f32>() / 48000.).sqrt()
        };
        assert!(rms(2000.) > 0.2, "missing passband on {mode}");
        assert!(rms(15000.) < 0.001, "folded 18 kHz on {mode}");
    }
}

#[test]
fn frozen_four_times_voice_has_no_holes_and_keeps_stereo() {
    let mut g = processor(1.);
    g.set_v2(true);
    g.set_v3(true);
    for (id, value) in [
        (0, 120.),
        (1, 24.),
        (2, 12.),
        (7, 12.),
        (4, 100.),
        (6, 1.),
        (3, 0.),
        (9, 0.),
    ] {
        g.set_parameter(ParameterId(id), value).unwrap();
    }
    let mut sound = vec![[0.3, -0.3]; 96000];
    for block in sound.chunks_mut(131) {
        g.process(block);
    }
    assert!(g.held);
    assert!(sound[48000..].iter().all(|x| x[0] > 0.1 && x[1] < -0.1));
}

#[test]
fn synced_grains_follow_song_position_on_seek_and_at_block_boundaries() {
    let mut g = processor(2.);
    g.set_v2(true);
    g.set_v3(true);
    g.set_parameter(ParameterId(8), 1.).unwrap();
    g.set_transport_beat(Some(3.125));
    g.process(&mut [[0.; 2]; 3000]);
    assert_eq!(g.active, 0);
    g.set_transport_beat(Some(3.25));
    g.process(&mut [[0.; 2]; 1]);
    assert_eq!(g.active, 1);
    g.set_transport_beat(Some(3.25 + 1. / 24000.));
    g.process(&mut [[0.; 2]; 1]);
    assert_eq!(g.active, 1);
    g.set_transport_beat(Some(0.));
    g.process(&mut [[0.; 2]; 1]);
    assert_eq!(g.active, 2);
}
