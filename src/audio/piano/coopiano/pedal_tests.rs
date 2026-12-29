use super::{
    Coopiano,
    tests::{capture, energy},
};

#[test]
fn half_pedal_and_late_catch_keep_part_of_the_ringing_string() {
    let mut piano = Coopiano::new(48000, 8).unwrap();
    piano.midi(0xb0, 91, 0);
    let mut tail = |depth, catch| {
        piano.reset();
        piano.midi(0x90, 60, 100);
        capture(&mut piano, 4800);
        piano.midi(0xb0, 64, depth);
        piano.midi(0x80, 60, 64);
        capture(&mut piano, 1800);
        if catch {
            piano.midi(0xb0, 64, 127);
        }
        let sound = capture(&mut piano, 14400);
        energy(&sound[7200..])
    };
    let dry = tail(0, false);
    let full = tail(127, false);
    for partial in [tail(58, false), tail(0, true)] {
        assert!(
            partial > dry * 1.25 && full > partial * 1.25,
            "{dry} {partial} {full}"
        );
    }
}

#[test]
fn lifting_a_live_pedal_resumes_the_recorded_depth_until_the_loop_boundary() {
    let mut piano = Coopiano::new(48000, 8).unwrap();
    let mut play = |layered| {
        piano.reset();
        piano.midi(0x9b, 60, 92);
        capture(&mut piano, 3000);
        if layered {
            piano.live_pedal(64, 127);
            piano.automated_pedal(11, 64, 42);
        } else {
            piano.midi(0xbb, 64, 127);
        }
        piano.midi(0x8b, 60, 0);
        let mut audio = capture(&mut piano, 3200);
        if layered {
            piano.automated_pedal(11, 64, 58);
            piano.live_pedal(64, 0);
        } else {
            piano.midi(0xbb, 64, 58);
        }
        audio.extend(capture(&mut piano, 4000));
        if layered {
            piano.automated_pedal(11, 67, 127);
            piano.release_clip_pedals();
        } else {
            piano.midi(0xbb, 64, 0);
        }
        piano.midi(0x9b, 67, 90);
        audio.extend(capture(&mut piano, 6000));
        audio
    };
    assert!(play(true) == play(false));
}

#[test]
fn a_recorded_reset_allows_the_same_pedal_depth_to_be_played_again() {
    let mut piano = Coopiano::new(48000, 8).unwrap();
    let mut play = |reset, reapply| {
        piano.reset();
        piano.automated_pedal(3, 67, 113);
        if reset {
            piano.midi(0xb3, 121, 0);
        }
        if reapply {
            piano.automated_pedal(3, 67, 113);
        }
        piano.midi(0x93, 60, 90);
        capture(&mut piano, 4000)
    };
    let shifted = play(false, false);
    assert!(shifted != play(true, false));
    assert!(shifted == play(true, true));
}

#[test]
fn sostenuto_holds_only_keys_already_pressed_and_hands_them_to_the_damper() {
    let mut piano = Coopiano::new(48000, 8).unwrap();
    // The middle pedal should sound exactly like keeping one finger down
    // while the rest of the chord releases, including another MIDI channel.
    let mut play = |pedal| {
        piano.reset();
        piano.midi(0x92, 48, 90);
        piano.midi(0x91, 64, 90);
        capture(&mut piano, 4096);
        if pedal {
            piano.midi(0xb2, 66, 64);
        }
        piano.midi(0x92, 67, 92);
        capture(&mut piano, 2048);
        if pedal {
            piano.midi(0xb2, 66, 127);
            piano.midi(0x92, 48, 0);
            piano.midi(0xb2, 123, 0);
        } else {
            piano.midi(0x82, 67, 64);
        }
        piano.midi(0x81, 64, 64);
        let mut audio = capture(&mut piano, 12000);
        piano.midi(0xb2, 64, 58);
        if pedal {
            piano.midi(0xb2, 66, 63);
        } else {
            piano.midi(0x82, 48, 64);
        }
        audio.extend(capture(&mut piano, 12000));
        audio
    };
    let fingers = play(false);
    assert!(energy(&fingers) > 0.);
    assert_eq!(play(true), fingers);
}

#[test]
fn lifting_sostenuto_respects_a_restrike_and_reset_preserves_held_keys() {
    let mut piano = Coopiano::new(48000, 8).unwrap();
    let mut play = |capture_key| {
        piano.reset();
        piano.midi(0x90, 60, 70);
        capture(&mut piano, 3000);
        if capture_key {
            piano.midi(0xb0, 66, 127);
            piano.midi(0x80, 60, 0);
        }
        piano.midi(0x90, 60, 95);
        if capture_key {
            piano.midi(0xb0, 66, 0);
            piano.midi(0xb0, 66, 127);
            piano.midi(0xb0, 11, 0);
            piano.midi(0xb0, 10, 127);
            piano.midi(0xb0, 67, 127);
            piano.midi(0xb0, 121, 0);
        }
        let mut audio = capture(&mut piano, 10000);
        piano.midi(0x80, 60, 0);
        piano.midi(0x90, 64, 90);
        audio.extend(capture(&mut piano, 10000));
        audio
    };
    assert_eq!(play(true), play(false));
}

#[test]
fn una_corda_softens_new_attacks_and_panic_clears_all_pedals() {
    let mut piano = Coopiano::new(48000, 8).unwrap();
    let mut strike = |depth| {
        piano.reset();
        piano.midi(0xb0, 67, depth);
        piano.midi(0x90, 60, 90);
        capture(&mut piano, 7200)
    };
    let open = strike(0);
    let half = strike(64);
    let shifted = strike(127);
    assert!(energy(&open) > energy(&half) && energy(&half) > energy(&shifted));

    piano.midi(0xb0, 64, 127);
    piano.midi(0xb0, 66, 127);
    piano.midi(0xb0, 120, 0);
    assert_eq!(energy(&capture(&mut piano, 400)), 0.);
    piano.midi(0x90, 60, 90);
    piano.midi(0xb0, 67, 127);
    assert_eq!(capture(&mut piano, 7200), open);
    piano.midi(0x80, 60, 0);
    let released = capture(&mut piano, 32000);
    assert!(energy(&released[24800..]) < energy(&open) * 0.05);
}
