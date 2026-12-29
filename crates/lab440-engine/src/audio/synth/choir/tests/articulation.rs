use super::{NativeSynthEngine, choir, param, run};

#[test]
fn softer_touch_delays_the_vowel_without_moving_the_sustained_pitch() {
    let attack = |velocity, touch| {
        let mut p = choir::preset(4);
        p.touch = touch;
        p.motion = 0.;
        p.voice.osc_a_detune = 0.;
        let mut e = NativeSynthEngine::new(p, 48000);
        e.note_on(60, velocity, 0.);
        let singer = |e: &NativeSynthEngine| {
            let s = &e.voices.iter().find(|v| v.active).unwrap().choir.people[0];
            s.current
        };
        run(&mut e, 2400);
        let start = singer(&e);
        run(&mut e, 21600);
        let held = singer(&e);
        assert_eq!(held.cents, 0.);
        (start, held)
    };
    let (soft, a) = attack(32, 1.);
    let (firm, b) = attack(120, 1.);
    assert!(soft.air > firm.air && soft.effort < firm.effort);
    assert!((a.air - b.air).abs() < 1e-4);
    assert_eq!(attack(32, 0.).0.air, attack(120, 0.).0.air);
}

#[test]
fn a_long_section_takes_turns_and_never_interrupts_a_single_voice() {
    for (preset, breath) in [(0, 0.4), (0, 0.), (4, 0.4)] {
        let mut p = choir::preset(preset);
        p.voice.noise_level = breath;
        let n = choir::singers(p.voice.osc_a_level);
        let mut e = NativeSynthEngine::new(p, 16000);
        e.note_on(57, 100, 0.);
        let mut rested = [false; choir::MAX_SINGERS];
        for tick in 0..1400 {
            let mut l = [0.; 160];
            e.render(&mut l, &mut [0.; 160]);
            if tick < 100 {
                continue;
            }
            let v = e.voices.iter().find(|v| v.active).unwrap();
            let mut quiet = 0;
            for (i, s) in v.choir.people[..n].iter().enumerate() {
                if s.current.gain < 0.5 {
                    rested[i] = true;
                    quiet += 1;
                }
            }
            assert!(quiet <= 1);
            assert!(l.iter().any(|x| x.abs() > 1e-5));
        }
        assert!(rested[..n].iter().all(|&r| r == (breath > 0. && n > 1)));
    }
}

#[test]
fn wheel_and_changing_section_size_preserve_long_note_timing() {
    let render = |block| {
        let mut p = choir::preset(2);
        p.voice.sub_level = 0.35;
        let mut e = NativeSynthEngine::new(p, 16000);
        e.note_on(54, 94, 0.);
        let mut audio = vec![];
        for (count, wheel, frames) in [
            (1., 0, 88000),
            (0., 110, 400),
            (0.35, 72, 2400),
            (1., 0, 12000),
        ] {
            e.control_param_normalized(param::OSC_A_LEVEL, count);
            e.midi(0xb0, 1, wheel);
            let mut left = vec![0.; frames];
            let mut right = left.clone();
            for (l, r) in left.chunks_mut(block).zip(right.chunks_mut(block)) {
                e.render(l, r);
            }
            audio.extend(left);
            audio.extend(right);
        }
        audio
    };
    assert_eq!(render(71), render(512));
}

#[test]
fn wheel_moves_a_straight_tone_then_returns_to_center() {
    let mut p = choir::preset(4);
    p.motion = 0.;
    p.voice.osc_a_detune = 0.;
    let mut e = NativeSynthEngine::new(p, 48000);
    e.note_on(57, 110, 0.);
    run(&mut e, 24000);
    let cents = |e: &NativeSynthEngine| {
        let v = e.voices.iter().find(|v| v.active).unwrap();
        v.choir.people[0].current.cents
    };
    assert_eq!(cents(&e), 0.);
    e.midi(0xb0, 1, 127);
    let (mut low, mut high) = (0_f32, 0_f32);
    for _ in 0..100 {
        e.render(&mut [0.; 192], &mut [0.; 192]);
        low = low.min(cents(&e));
        high = high.max(cents(&e));
    }
    assert!(low < -12. && high > 12.);
    e.midi(0xb0, 1, 0);
    run(&mut e, 12000);
    assert_eq!(cents(&e), 0.);
}
