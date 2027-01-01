//! Exercise the complete output path, including envelopes and stereo returns.
use lab440_engine::{
    audio::synth::NativeSynthEngine,
    devices::{
        lab440::{
            self as lab,
            graph::{Graph, Input, Node},
        },
        synth::{SynthParams, param},
    },
};

fn level(p: SynthParams, notes: &[u8], velocity: u8) -> (f32, f32) {
    let mut engine = NativeSynthEngine::new(p, 48_000);
    for &note in notes {
        engine.midi(0x90, note, velocity);
    }
    let mut peak = 0.0f32;
    let mut energy = 0.;
    for _ in 0..100 {
        let mut left = [0.; 480];
        let mut right = left;
        engine.render(&mut left, &mut right);
        for x in left.into_iter().chain(right) {
            peak = peak.max(x.abs());
            energy += x * x;
        }
    }
    (peak, (energy / 96_000.).sqrt())
}

#[test]
fn factory_levels_keep_transients_audible_and_leave_chord_headroom() {
    for (index, name) in lab::NAMES.iter().enumerate() {
        let root = if index < 13 || lab::category(index).contains("Bass") || name.contains("808") {
            36
        } else {
            60
        };
        let p = lab::preset(index);
        let (peak, rms) = level(p.clone(), &[root], 100);
        assert!(
            peak > 0.055 && rms.is_finite(),
            "{name}: {peak} peak, {rms} RMS"
        );
        if index == lab::MEDIANOCHE {
            assert!((0.05..0.075).contains(&rms), "{name}: {rms} RMS");
        }
        let (peak, _) = level(p, &[root, root + 4, root + 7], 127);
        assert!(peak < 0.79, "{name}: {peak} chord peak");
    }
}

fn converted(velocity_wire: bool) -> SynthParams {
    let mut p = lab::preset(0);
    p.touch = 0.;
    p.gain = 0.76;
    let mut patch = lab::LabPatch::from_params(&p);
    patch.graph = Graph::legacy(true, true, true);
    patch.graph.connect(Node::Vco1, Input::Mix, 0.85).unwrap();
    if velocity_wire {
        patch
            .graph
            .connect(Node::Velocity, Input::Cutoff, 0.25)
            .unwrap();
    }
    patch.sustain = 0.;
    p.lab = patch.normalized();
    p.set_param(lab::RESISTANCE, 0.684818);
    p
}

#[test]
fn adapted_bank_adds_touch_without_changing_the_envelope_or_existing_assignments() {
    let mut p = converted(false);
    let before = p.lab;
    lab::voice_adapted_preset(&mut p);
    assert!(p.touch > 0. && p.get_param(lab::STRIKE) > 0.);
    let mut expected = before;
    expected[lab::offset(lab::STRIKE)] = p.get_param(lab::STRIKE);
    assert_eq!(p.lab, expected);
    assert!(level(p.clone(), &[60], 127).0 > 1.2 * level(p, &[60], 40).0);

    for (id, value) in [
        (param::GAIN, 0.5),
        (param::TOUCH, 0.3),
        (lab::PUSH, 0.1),
        (lab::RESISTANCE, 0.1),
    ] {
        let mut p = converted(false);
        p.set_param(id, value);
        let old = (p.touch, p.gain, p.lab);
        lab::voice_adapted_preset(&mut p);
        assert_eq!((p.touch, p.gain, p.lab), old);
    }
    let mut p = converted(true);
    lab::voice_adapted_preset(&mut p);
    assert_eq!((p.touch, p.gain), (0., 0.76));
}
