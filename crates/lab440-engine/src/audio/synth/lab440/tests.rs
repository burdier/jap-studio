use super::*;

fn reference() -> LabPatch {
    LabPatch {
        tune: 0.003197115,
        cutoff: 2413.018,
        resonance: 0.,
        sweep: 0.,
        ftau: 0.56187075,
        track: 0.,
        decay: 0.03780894,
        sustain: 0.7866995,
        attack: 0.001,
        release: 0.01,
        shape: 0.01883651,
        mix: 1.,
        drive: 0.,
        resistance: 163791.,
        capacitance: 10.,
        rail: 5.,
        imperfections: 1.,
        filter_connected: true,
        envelope_connected: true,
        output_connected: true,
        ..LabPatch::default()
    }
}

#[test]
fn lab440_switches_smoothly_and_stops_rebuilding_after_a_trim() {
    let mut p = reference();
    let mut voice = LabVoice::default();
    voice.start(45, 48000., &p);
    p.resistance = 160000.;
    for _ in 0..16000 {
        voice.tick(&p, 0., false);
    }
    assert_eq!(voice.primary.controls, voice.primary.target);
    let before = voice.vcf_a.prev_output;
    p.ladder = true;
    voice.tick(&p, 0., false);
    assert!((voice.vcf_a.prev_output - before).abs() < 1e-8);
    for _ in 0..160 {
        voice.tick(&p, 0., false);
    }
    assert_eq!(voice.vcf_a.transition_left, 0.);
}
#[test]
fn lab440_snap_is_a_separate_short_discharge() {
    let mut p = reference();
    p.ladder = true;
    p.cutoff = 200.;
    p.snap = 2.;
    p.snap_tau = 0.01;
    for rate in [44100., 48000., 96000.] {
        let mut v = LabVoice::default();
        v.start(45, rate, &p);
        v.tick(&p, 0., false);
        assert_eq!(v.vcf_a.cutoff, 800.);
        for _ in 0..(rate * 0.1) as usize {
            v.tick(&p, 0., false);
        }
        assert!((v.vcf_a.cutoff - 200.).abs() < 0.03);
        p.envelope_connected = false;
        v.start(45, rate, &p);
        v.tick(&p, 0., false);
        assert_eq!(v.vcf_a.cutoff, 200.);
        p.envelope_connected = true;
    }
}
#[test]
fn se1_02_matches_frozen_js_at_attack_sustain_and_release() {
    // Independent browser rendering, preset 02, MIDI 39, gate 240 ms.
    let p = reference();
    let mut v = LabVoice::default();
    v.start(39, 44100., &p);
    let mut frame = 0;
    for (position, want) in [
        (12, 0.00004300804),
        (23, 0.04512689),
        (84, 0.21118826),
        (327, -0.27586493),
        (909, -0.24760143),
        (1904, 0.18104634),
        (3500, 0.19705091),
        (9032, -0.16395488),
        (11111, -0.06273746),
    ] {
        let mut got = 0.;
        while frame <= position {
            got = v.tick(&p, 0., frame >= 10584);
            frame += 1;
        }
        assert!(
            (got - want).abs() < 0.0002,
            "frame {position}: {got} vs {want}"
        );
    }
    for _ in 0..8000 {
        v.tick(&p, 0., true);
    }
    assert!(v.finished());
    assert_eq!(v.tick(&p, 0., true), 0.);
}

#[test]
fn live_cable_bypass_and_octave_bend_keep_the_voice_running() {
    let mut p = reference();
    p.filter_connected = false;
    let mut v = LabVoice::default();
    v.start(33, 48000., &p);
    for _ in 0..10000 {
        v.tick(&p, 0., false);
    }
    p.output_connected = false;
    for _ in 0..12500 {
        assert_eq!(v.tick(&p, 12., false), 0.);
    }
    p.output_connected = true;
    let mut rises = 0;
    let mut last = 0.;
    for _ in 0..24000 {
        let x = v.tick(&p, 12., false);
        assert!(x.is_finite());
        if last <= 0. && x > 0. {
            rises += 1;
        }
        last = x;
    }
    assert!(
        (54..=56).contains(&rises),
        "expected ~110 Hz with bend, got {} crossings",
        rises
    );
    assert!(!v.finished());
}

#[cfg(test)]
#[test]
fn note_off_prediction_follows_attack_and_final_release_sample() {
    let mut patch = LabPatch {
        attack: 0.002,
        sustain: 0.04,
        decay: 0.012,
        release: 0.01,
        ..LabPatch::default()
    };
    for rate in [8000., 44100., 48000., 96000.] {
        for ladder in [false, true] {
            patch.ladder = ladder;
            for note_age in [0., 0.0001, 0.002, 0.075] {
                let mut voice = LabVoice::default();
                voice.start(60, rate, &patch);
                voice.env_time = note_age;
                let mut done = false;
                for frames in [128, 256, 128, 205, 256].into_iter().cycle().take(96) {
                    let allowed = voice.stable_block(true, &patch, frames);
                    for _ in 0..frames {
                        voice.advance_amp(&patch, voice.env_time, true);
                        voice.env_time += 1. / voice.rate;
                        if voice.env < 1e-5 && voice.level < 1e-5 {
                            done = true;
                            break;
                        }
                    }
                    assert_eq!(allowed, !done, "{rate}, {ladder}, {note_age}");
                    if done {
                        break;
                    }
                }
                assert!(done);
            }
        }
    }
}
