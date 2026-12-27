//! Black-box checks against the same descriptors, controls and device used by the rack.
use elevate::{
    ParameterId, ProcessSpec, StereoFrame,
    devices::{Device, audio_component::AudioComponentDevice},
    scripting::audio_components::{SOUND, parse},
};
use std::{fs, sync::Arc};

const RACK: &str = "assets/scripts/components/audio";

fn device(
    name: &str,
    rate: u32,
    new_insert: bool,
    settings: &[(&str, f32)],
) -> AudioComponentDevice {
    let d = Arc::new(parse(&fs::read_to_string(format!("{RACK}/{name}.lua")).unwrap()).unwrap());
    let mut fx =
        AudioComponentDevice::new(d.clone(), ProcessSpec::new(f64::from(rate)).unwrap()).unwrap();
    let version = d.controls.iter().find(|p| p.sound_switch()).unwrap();
    assert_eq!(version.default, 0.);
    assert_eq!(version.insert_value(), (version.choices.len() - 1) as f32);
    if new_insert {
        fx.set_parameter(ParameterId(SOUND), version.insert_value())
            .unwrap();
    }
    for &(key, value) in settings {
        let p = d.controls.iter().find(|p| p.key == key).unwrap();
        fx.set_parameter(ParameterId(p.id), value).unwrap();
    }
    fx.reset();
    fx
}

fn tone(hz: f32, level: f32, n: usize) -> Vec<StereoFrame> {
    let peak = 10f32.powf(level / 20.);
    (0..n)
        .map(|i| {
            let x = (std::f64::consts::TAU * hz as f64 * i as f64 / 48000.).sin() as f32 * peak;
            [x, -x]
        })
        .collect()
}

fn power(x: &[StereoFrame]) -> f64 {
    x.iter().flatten().map(|s| f64::from(*s).powi(2)).sum()
}

#[test]
fn factory_bank_stays_finite_and_preserves_bypass_at_four_rates() {
    let mut count = 0;
    for file in fs::read_dir(RACK).unwrap() {
        let path = file.unwrap().path();
        let name = path.file_stem().unwrap().to_str().unwrap();
        if !path.extension().is_some_and(|s| s == "lua") || name.starts_with("lab") {
            continue;
        }
        count += 1;
        for rate in [44100, 48000, 96000, 192000] {
            let mut fx = device(name, rate, true, &[]);
            let mut start = [[0.; 2]; 513];
            fx.process(&mut start);
            assert_eq!(start, [[0.; 2]; 513], "{name} cold silence");
            let x = tone(660., -6., 8193);
            let mut y = x.clone();
            for block in y.chunks_mut(127) {
                fx.process(block);
            }
            assert!(
                y.iter().flatten().all(|x| x.is_finite()) && power(&y) > 0.,
                "{name} at {rate}"
            );
            fx.set_bypassed(true).unwrap();
            let mut bypass = x.clone();
            fx.process(&mut bypass);
            assert_eq!(x, bypass, "{name} at {rate}");
        }
    }
    assert_eq!(count, 18);
}

#[test]
fn ott_neutral_passes_crossovers_and_legacy_switch_restores_old_projects() {
    for f in [60., 120., 600., 2500., 8000.] {
        let x = tone(f, -18., 24000);
        let settings = [("upward", 0.), ("downward", 0.), ("depth", 50.)];
        let mut fx = device("ott", 48000, true, &settings);
        let mut y = x.clone();
        fx.process(&mut y);
        assert!(x == y, "unexpected dry/wet cancellation at {f} Hz");
        let mut legacy = device("ott", 48000, false, &settings);
        let mut expected = x.clone();
        legacy.process(&mut expected);
        fx.set_parameter(ParameterId(SOUND), 0.).unwrap();
        fx.reset();
        fx.process(&mut y);
        assert!(y == expected);
    }
}

#[test]
fn ott_raises_soft_details_and_contains_loud_hits_without_channel_drift() {
    for (db, sign) in [(-50., 1.), (-6., -1.)] {
        let mut fx = device("ott", 48000, true, &[("depth", 100.)]);
        let x = tone(800., db, 48000);
        let mut y = x.clone();
        for b in y.chunks_mut(191) {
            fx.process(b);
        }
        let gain = 10. * (power(&y[36000..]) / power(&x[36000..])).log10();
        assert!(gain * sign > 3., "{gain} dB");
        assert!(y.iter().all(|[a, b]| a == &-b));
        assert!(fx.band_change_db().unwrap()[1] * sign as f32 > 3.);
        let mut onset = [[0.85, 0.]; 480];
        fx.process(&mut onset);
        assert!(onset.iter().flatten().all(|x| x.abs() < 1.02));
    }
}

#[test]
fn compressor_agrees_with_independent_peak_detector_within_point_one_db() {
    // FFmpeg acompressor. Threshold -18 dB, 4:1, hard knee, 2/50 ms,
    // linked peak, 1 kHz. Last 250 ms RMS of a 1 second tone at 48 kHz.
    for (db, reference) in [(-24., 0.), (-12., -4.005), (-6., -8.505)] {
        let mut fx = device(
            "compressor",
            48000,
            true,
            &[
                ("threshold", -18.),
                ("ratio", 4.),
                ("knee", 0.),
                ("attack", 2.),
                ("release", 50.),
            ],
        );
        let x = tone(1000., db, 48000);
        let mut y = x.clone();
        fx.process(&mut y);
        let gain = 10. * (power(&y[36000..]) / power(&x[36000..])).log10();
        assert!((gain - reference).abs() < 0.1, "{gain} dB at {db}");
    }
}

#[test]
fn neutral_effects_null_and_displayed_gain_applies_once() {
    let x = tone(944., -1., 12000);
    for (name, settings) in [
        ("transient_shaper", &[("clip", 1.), ("mix", 0.)][..]),
        ("erosion", &[("amount", 0.)]),
        ("shaper", &[("depth", 0.), ("split_hz", 900.)]),
        ("multiband_filter", &[]),
        ("ott", &[("depth", 0.)]),
    ] {
        let mut fx = device(name, 48000, true, settings);
        let mut y = x.clone();
        fx.process(&mut y);
        assert!(
            x.iter()
                .flatten()
                .zip(y.iter().flatten())
                .all(|(a, b)| (a - b).abs() < 1e-6),
            "{name}"
        );
    }
    for (v2, expected) in [(false, 0.25), (true, 0.5)] {
        let mut fx = device("double_volume", 48000, v2, &[("gain", 0.5)]);
        let mut a = [[1., -1.]; 128];
        fx.process(&mut a);
        assert!((a[127][0] - expected).abs() < 1e-6);
    }
}

#[test]
fn echo_with_drive_does_not_regenerate_forever() {
    let mut fx = device(
        "echo",
        48000,
        true,
        &[
            ("sync", 0.),
            ("time_l", 10.),
            ("time_r", 10.),
            ("drive", 75.),
            ("feedback", 75.),
            ("mix", 100.),
        ],
    );
    let mut a = vec![[0.; 2]; 96000];
    a[0] = [0.8, -0.8];
    fx.process(&mut a);
    assert!(power(&a[..4800]) > 1e-8);
    assert!(power(&a[72000..]) < 1e-10);
}

#[test]
fn saturated_silence_does_not_pop_and_limiter_holds_its_sample_ceiling() {
    for mode in 0..5 {
        let mut d = device(
            "saturator",
            48000,
            true,
            &[("mode", mode as f32), ("bias", 75.)],
        );
        let mut y = [[0.; 2]; 3072];
        d.process(&mut y);
        assert!(power(&y) < 1e-12, "mode {mode}");
    }
    let mut d = device("limiter", 48000, true, &[("ceiling", -6.)]);
    let mut a = vec![[0.; 2]; 24000];
    for i in (0..22000).step_by(701) {
        a[i] = [2., -1.];
    }
    for chunk in a.chunks_mut(127) {
        d.process(chunk);
    }
    let p = a.iter().flatten().fold(0f32, |p, x| p.max(x.abs()));
    assert!((0.49..=0.50119).contains(&p), "{p}");
}

#[test]
fn lowpass_and_clean_utility_agree_with_ffmpeg() {
    // lowpass=f=1000:width_type=q:width=0.707:p=2 and volume=-6dB
    for (hz, reference) in [(120., -0.001), (1000., -3.012), (6000., -32.031)] {
        let x = tone(hz, -18., 48000);
        for (name, settings, db) in [
            (
                "filter",
                [("cutoff", 1000.), ("resonance", 0.707)],
                reference,
            ),
            ("utility_pro", [("dc_filter", 0.), ("gain", -6.)], -6.),
        ] {
            let mut d = device(name, 48000, true, &settings);
            let mut y = x.clone();
            d.process(&mut y);
            let gain = 10. * (power(&y[36000..]) / power(&x[36000..])).log10();
            assert!((gain - db).abs() < 0.01, "{name}, {hz} Hz, {gain} dB");
        }
    }
}

#[test]
fn freeze_excludes_new_input_without_cutting_the_existing_field() {
    let mut a = device("reverb", 48000, true, &[("mix", 100.)]);
    let mut b = device("reverb", 48000, true, &[("mix", 100.)]);
    let mut x = tone(430., -18., 48000);
    let mut y = x.clone();
    a.process(&mut x);
    b.process(&mut y);
    for d in [&mut a, &mut b] {
        d.set_parameter(ParameterId(0), 1.).unwrap();
    }
    x = tone(2000., -6., 48000);
    y.fill([0.; 2]);
    a.process(&mut x);
    b.process(&mut y);
    assert!(x == y);
    assert!(power(&x[36000..]) > 1e-6);
}

#[test]
fn factory_dynamics_and_delays_preserve_tails_across_sleep_and_wake() {
    for name in [
        "ott",
        "compressor",
        "limiter",
        "echo",
        "reverb",
        "modulation",
        "transient_shaper",
    ] {
        let mut a = device(name, 48000, true, &[]);
        let mut b = device(name, 48000, true, &[]);
        for (db, n) in [(-18., 3000), (f32::NEG_INFINITY, 96000), (-6., 2400)] {
            let mut x = tone(127., db, n);
            let mut y = x.clone();
            for (u, v) in x.chunks_mut(173).zip(y.chunks_mut(173)) {
                a.process_sidechain_with_sleep(u, None, true);
                b.process_sidechain_with_sleep(v, None, false);
            }
            assert!(x == y, "{name} at {db}");
        }
    }
}

#[test]
fn current_room_and_opto_recall_the_prior_sound_after_a_reset() {
    for (name, version, settings) in [
        ("compressor", 3., [("mode", 2.), ("threshold", -24.)]),
        ("reverb", 4., [("mix", 100.), ("decay", 0.8)]),
    ] {
        let mut latest = device(name, 48000, true, &settings);
        let mut older = device(name, 48000, false, &settings);
        older
            .set_parameter(ParameterId(SOUND), version - 1.)
            .unwrap();
        older.reset();
        let mut x = tone(320., -6., 48_000);
        for v in &mut x[600..] {
            *v = [0., 0.];
        }
        let mut expected = x.clone();
        older.process(&mut expected);
        let mut current = x.clone();
        latest.process(&mut current);
        assert!(current != expected, "revision did not reach {name}");
        latest
            .set_parameter(ParameterId(SOUND), version - 1.)
            .unwrap();
        latest.reset();
        latest.process(&mut x);
        assert!(x == expected, "revision left stale state in {name}");
    }
}

#[test]
fn rms_link_keeps_the_image_and_is_independent_of_callback_size() {
    let settings = [("mode", 1.), ("ratio", 4.), ("knee", 0.), ("link", 100.)];
    let mut fixed = device("compressor", 44100, true, &settings);
    let mut split = device("compressor", 44100, true, &settings);
    let mut input = vec![[0.5, 0.125]; 55_661];
    let mut key = vec![[0., 0.]; input.len()];
    key[..230].fill([0.9, 0.]);
    key[20_115..24_021].fill([0., 0.9]);
    let mut other = input.clone();
    fixed.process_sidechain(&mut input, Some(&key));
    for (buf, sc) in other.chunks_mut(79).zip(key.chunks(79)) {
        split.process_sidechain(buf, Some(sc));
    }
    assert!(input == other);
    assert!(input.iter().all(|v| v[0] == v[1] * 4.));
    assert!(input[229][0] < 0.3 && input[23_900][0] < 0.3);
    assert!((input.last().unwrap()[0] - 0.5).abs() < 1e-5);
}

#[test]
fn colored_dynamics_survive_split_blocks_external_key_and_idle_resume() {
    for mode in [2., 3., 4.] {
        let settings = [
            ("mode", mode),
            ("ratio", 5.),
            ("threshold", -27.),
            ("link", 100.),
            ("lookahead", 2.),
            ("auto_makeup", 1.),
            ("auto_release", 1.),
        ];
        let mut reference = device("compressor", 48000, true, &settings);
        let mut live = device("compressor", 48000, true, &settings);
        let mut key = tone(143., -3., 59_711);
        let mut a = vec![[0.33, -0.165]; key.len()];
        key[1800..4600].fill([0., 0.]);
        let mut b = a.clone();
        reference.process_sidechain(&mut a, Some(&key));
        for (x, k) in b.chunks_mut(97).zip(key.chunks(97)) {
            live.process_sidechain_with_sleep(x, Some(k), true);
        }
        assert!(a == b, "block boundary in style {mode}");
        assert!(
            a.iter()
                .all(|frame| frame[0].is_finite() && frame[0] == -2. * frame[1])
        );
        assert!(a[0] == [0.; 2] && a[1100][0] < 0.33);
        for _ in 0..1700 {
            let mut x = [[0.; 2]; 211];
            let mut y = x;
            reference.process(&mut x);
            live.process_sidechain_with_sleep(&mut y, None, true);
            assert!(x == y);
        }
        let mut a = tone(1000., -5., 25_000);
        let mut b = a.clone();
        reference.process(&mut a);
        live.process(&mut b);
        assert!(a == b, "state lost on wake in style {mode}");
    }
}

#[test]
fn fast_makeup_helps_short_hits_without_changing_manual_or_external_key_audio() {
    let settings = [("mode", 1.), ("ratio", 4.), ("knee", 0.)];
    for sr in [44100, 48000, 96000] {
        let mut note = tone(300., -3., sr as usize / 10);
        for (i, frame) in note.iter_mut().enumerate() {
            let x = frame[0] * (-38. * i as f32 / sr as f32).exp();
            *frame = [x, -0.5 * x];
        }
        let output = |version, auto, external: bool, block| {
            let mut fx = device("compressor", sr, true, &settings);
            fx.set_parameter(ParameterId(SOUND), version).unwrap();
            fx.set_parameter(ParameterId(17), auto).unwrap();
            fx.reset();
            let mut y = note.clone();
            for (x, key) in y.chunks_mut(block).zip(note.chunks(block)) {
                fx.process_sidechain(x, external.then_some(key));
            }
            y
        };
        let before = output(3., 1., false, 128);
        let after = output(4., 1., false, 97);
        assert_eq!(after, output(4., 1., false, 512));
        assert_eq!(output(3., 0., false, 128), output(4., 0., false, 128));
        assert_eq!(output(3., 1., true, 97), output(4., 1., true, 97));
        assert!(
            (power(&note) / power(&after)).ln().abs() < (power(&note) / power(&before)).ln().abs()
        );
        assert!(
            after
                .iter()
                .all(|v| v[0].abs() < 0.945 && v[1] == -0.5 * v[0])
        );
    }
}

#[test]
fn repeated_lead_in_does_not_give_a_soft_note_the_previous_hits_boost() {
    let mut fx = device(
        "compressor",
        48000,
        true,
        &[
            ("mode", 1.),
            ("auto_makeup", 1.),
            ("ratio", 4.),
            ("knee", 0.),
        ],
    );
    let mut notes = tone(300., -3., 48000);
    for (i, f) in notes.iter_mut().enumerate() {
        let a = match i {
            0..144 | 24000..24144 => 0.12 * (-38. * (i % 24000) as f32 / 48000.).exp(),
            144..7200 => (-38. * i as f32 / 48000.).exp(),
            24144..28800 => 0.08,
            _ => 0.,
        };
        *f = [f[0] * a, f[1] * a];
    }
    let dry = notes.clone();
    fx.process(&mut notes);
    let residual = 10. * (power(&notes[25200..28800]) / power(&dry[25200..28800])).log10();
    assert!(residual.abs() < 0.1, "soft body changed by {residual} dB");
    fx.reset();
    let mut fresh = dry.clone();
    for x in fresh.chunks_mut(179) {
        fx.process(x);
    }
    assert!(notes == fresh);
}

#[test]
fn matching_repeats_learn_a_late_body_and_preserve_the_first_pass() {
    for rate in [44100, 48000, 96000] {
        let n = rate as usize;
        let hit: Vec<_> = (0..2 * n)
            .map(|i| {
                let t = i as f64 / rate as f64;
                let level = if t < 0.45 {
                    0.045
                } else if t < 0.92 {
                    0.44
                } else {
                    0.
                };
                let x = (level * (std::f64::consts::TAU * 240. * t).sin()) as f32;
                [x, -x * 0.5]
            })
            .collect();
        let render = |revision, block, auto, key: bool| {
            let mut fx = device(
                "compressor",
                rate,
                true,
                &[
                    ("mode", 1.),
                    ("auto_makeup", auto),
                    ("ratio", 4.),
                    ("knee", 0.),
                ],
            );
            fx.set_parameter(ParameterId(SOUND), revision).unwrap();
            fx.reset();
            let dry = hit.repeat(2);
            let mut out = dry.clone();
            for (buf, sc) in out.chunks_mut(block).zip(dry.chunks(block)) {
                fx.process_sidechain(buf, key.then_some(sc));
            }
            out
        };
        let previous = render(4., 512, 1., false);
        let current = render(5., 119, 1., false);
        assert!(previous[..hit.len()] == current[..hit.len()]);
        assert!(current == render(5., 512, 1., false));
        assert!(render(4., 127, 0., false) == render(5., 127, 0., false));
        assert!(render(4., 127, 1., true) == render(5., 127, 1., true));
        let difference =
            |x: &[StereoFrame]| (10. * (power(&x[hit.len()..]) / power(&hit)).log10()).abs();
        assert!(difference(&current) < 0.15);
        assert!(difference(&current) + 1. < difference(&previous));
        assert!(
            current
                .iter()
                .all(|f| f[0].abs() < 0.945 && f[1] == -0.5 * f[0])
        );
    }
}

#[test]
fn a_shared_attack_does_not_lock_a_different_body_to_the_prior_level() {
    let mut dry = tone(240., -4., 48000);
    for (i, f) in dry.iter_mut().enumerate() {
        let sample = if i < 24000 {
            f[0] * (-2.5 * i as f32 / 48000.).exp()
        } else {
            0.
        };
        *f = [sample, -0.5 * sample];
    }
    let mut verse = dry.repeat(2);
    // The next attack is identical for over 80 ms, then the player backs off.
    for f in &mut verse[52000..] {
        f[0] *= 0.04;
        f[1] *= 0.04;
    }
    let render = |revision| {
        let mut fx = device(
            "compressor",
            48000,
            true,
            &[
                ("mode", 1.),
                ("auto_makeup", 1.),
                ("ratio", 4.),
                ("knee", 0.),
            ],
        );
        fx.set_parameter(ParameterId(SOUND), revision).unwrap();
        let mut audio = verse.clone();
        fx.process(&mut audio);
        fx.reset();
        let mut clean = dry.clone();
        fx.process(&mut clean);
        assert!(clean == audio[..48000]);
        audio
    };
    let a = render(4.);
    let b = render(5.);
    assert!(a[..48000] == b[..48000]);
    assert!(a[48000..52000] != b[48000..52000]);
    assert!(a[54000..62000] == b[54000..62000]);
}
