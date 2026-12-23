use super::*;
use crate::devices::lab440 as lab;

#[test]
fn lab440_new_bank_has_distinct_audible_patches_in_register() {
    let mut fingerprints = std::collections::HashSet::new();
    for (i, name) in lab::NAMES.iter().enumerate().skip(11) {
        let params = lab::preset(i);
        assert!(params.lab.iter().all(|x| (0.0..=1.0).contains(x)), "{name}");
        let p = LabPatch::from_params(&params);
        let root = if lab::category(i).contains("Bass") {
            36
        } else {
            60
        };
        for note in [root - 7, root, root + 7] {
            let mut voice = LabVoice::default();
            voice.start(note, 48000., &p);
            let mut peak = 0.0f32;
            let mut shape = Vec::new();
            for j in 0..24000 {
                let y = voice.tick(&p, 0., j >= 19200);
                assert!(y.is_finite() && y.abs() < 0.95, "{name} clipped on {note}");
                peak = peak.max(y.abs());
                if note == root && j % 100 == 0 {
                    shape.push((y * 32767.) as i16);
                }
            }
            assert!(peak > 0.004, "{name} too quiet on {note}: {peak}");
            if note == root {
                assert!(fingerprints.insert(shape), "duplicate audio in {name}");
            }
        }
    }
}

#[test]
fn lab440_layer_automation_and_pitch_drop_settle_on_held_note() {
    let mut p = LabPatch {
        pitch_drop: 12.,
        drop_time: 0.018,
        ..LabPatch::default()
    };
    let mut voice = LabVoice::default();
    voice.start(69, 48000., &p);
    assert!((voice.primary.controls[1] - 5.).abs() < 1e-5);
    for _ in 0..18000 {
        voice.tick(&p, 0., false);
    }
    assert!((voice.primary.controls[1] - 10.).abs() < 1e-4);
    for i in [1, 2] {
        let layer = if i == 1 { &mut p.third } else { &mut p.fourth };
        *layer = lab::Layer {
            interval: -12.,
            level: 0.5,
            ..lab::Layer::OFF
        };
        for _ in 0..4800 {
            voice.tick(&p, 0., false);
        }
        assert!((voice.layers[i].controls[1] - 20.).abs() < 1e-4);
        assert!((voice.levels[i] - 0.5).abs() < 1e-4);
        p.third = lab::Layer::OFF;
        p.fourth = lab::Layer::OFF;
        for _ in 0..4800 {
            voice.tick(&p, 0., false);
        }
        assert_eq!(voice.layers[i].rate, 0.);
    }
}
