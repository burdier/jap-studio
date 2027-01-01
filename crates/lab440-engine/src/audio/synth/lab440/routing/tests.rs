use super::*;
use crate::devices::lab440 as lab;

fn start(p: &LabPatch) -> LabVoice {
    let mut v = LabVoice::default();
    v.start(48, 48000., p);
    v
}
#[test]
fn paired_vcos_match_serial_execution_and_respect_pitch_cables() {
    let mut p = LabPatch::from_params(&lab::preset(lab::MEDIANOCHE));
    let mut g = Graph::empty();
    for node in [Node::Vco1, Node::Vco2] {
        g.connect(node, Input::Mix, 0.6).unwrap();
    }
    g.connect(Node::Lfo, Input::Pitch1, 0.2).unwrap();
    g.connect(Node::Lfo, Input::Pitch2, -0.3).unwrap();
    g.connect(Node::Mix, Input::Out, 1.).unwrap();
    p.graph = g;
    let mut a = start(&p);
    assert!(a.routing.paired_vcos);
    let mut b = a;
    b.routing.paired_vcos = false;
    for i in 0..16000 {
        if i == 1000 {
            p.second_level = 0.;
        }
        if i == 8000 {
            p.second_level = -0.3;
        }
        if i == 12000 {
            p.graph.connect(Node::Vco1, Input::Pitch2, 0.35).unwrap();
        }
        let bend = (i as f32 * 0.001).sin();
        let x = a.tick(&p, bend, false);
        let y = b.tick(&p, bend, false);
        assert_eq!(x.to_bits(), y.to_bits(), "frame {i}");
    }
    assert!(!a.routing.paired_vcos);
}

#[test]
fn lab440_first_patch_edit_with_the_same_wires_keeps_playing() {
    let mut p = LabPatch::from_params(&lab::preset(3));
    let mut voice = start(&p);
    for _ in 0..4000 {
        voice.tick(&p, 0., false);
    }
    let signature = p.graph.signature();
    p.graph.connect(Node::Vca, Input::Out, 1.).unwrap();
    assert!(!p.graph.is_legacy());
    assert_eq!(p.graph.signature(), signature);
    let peak = (0..2048)
        .map(|_| voice.tick(&p, 0., false).abs())
        .fold(0., f32::max);
    assert!(peak > 0.01);
}

#[test]
fn lab440_performance_colors_change_real_notes_and_release() {
    // Measure a full circuit on a bass and a lead. Leave the main voice
    // undetuned here so width alone cannot pass the color test.
    const SR: usize = 24000;
    const GATE: usize = SR / 3;
    for (program, note) in [(40, 36), (22, 65)] {
        let base = lab::preset(program);
        let original = LabPatch::from_params(&base);
        let mut dry = LabVoice::default();
        dry.start(note, SR as f32, &original);
        let expression = |i: usize| Expression {
            pressure: (i as f32 / GATE as f32).min(0.7),
            slide: 0.24,
            velocity: 0.83,
            wheel: 0.2,
        };
        let reference = (0..GATE)
            .map(|i| dry.tick_mod(&original, 0., false, expression(i)))
            .collect::<Vec<_>>();
        let energy = reference.iter().map(|x| x * x).sum::<f32>();
        assert!(energy > 0.01);
        for color in &lab::matrix::COLORS {
            let mut params = base.clone();
            params.lab = color.apply(&base, 1.).unwrap();
            let patch = LabPatch::from_params(&params);
            let mut voice = LabVoice::default();
            voice.start(note, SR as f32, &patch);
            let mut sum = 0.;
            let mut diff = 0.;
            for (i, &x) in reference.iter().enumerate() {
                let y = voice.tick_mod(&patch, 0., false, expression(i));
                assert!(
                    y.is_finite() && y.abs() <= 0.95,
                    "{} on {}",
                    color.name,
                    program
                );
                sum += y * y;
                diff += (x - y) * (x - y);
            }
            assert!(
                sum > 0.01 && diff > energy * 1e-5,
                "{} on {}, rms change {}",
                color.name,
                program,
                (diff / energy).sqrt()
            );
            for _ in 0..2 * SR {
                let y = voice.tick_mod(&patch, 0., true, expression(GATE));
                assert!(y.is_finite() && y.abs() <= 0.95);
                if voice.finished() {
                    break;
                }
            }
            assert!(
                voice.finished(),
                "{} on {} stuck at note-off",
                color.name,
                program
            );
        }
    }
}

#[test]
fn lab440_adding_an_unused_cable_preserves_the_original_sound() {
    for index in 0..lab::NAMES.len() {
        let p = LabPatch::from_params(&lab::preset(index));
        let mut custom = p;
        custom
            .graph
            .connect(Node::Lfo, Input::DriveCv, 0.3)
            .unwrap();
        let mut a = start(&p);
        let mut b = start(&custom);
        for i in 0..6500 {
            let x = a.tick(&p, 0., i > 5300);
            let y = b.tick(&custom, 0., i > 5300);
            assert!(
                (x - y).abs() < 0.000005,
                "preset {index} frame {i} {x} vs {y}"
            );
        }
    }
}

#[test]
fn lab440_direct_out_bypasses_filter_and_silences_incomplete_routes() {
    let mut p = LabPatch {
        graph: Graph::empty(),
        cutoff: 30.,
        release: 0.01,
        ..LabPatch::default()
    };
    p.graph.connect(Node::Vco1, Input::Out, 1.).unwrap();
    let mut v = start(&p);
    let peak = (0..2048)
        .map(|_| v.tick(&p, 0., false).abs())
        .fold(0., f32::max);
    assert!(peak > 0.1);
    assert_eq!(v.vcf_a.cutoff, 0.);
    p.graph.disconnect(Node::Vco1, Input::Out);
    assert_eq!(v.tick(&p, 0., false), 0.);
    p.graph.connect(Node::Vca, Input::Out, 1.).unwrap();
    assert_eq!(v.tick(&p, 0., false), 0.);
    p.graph.connect(Node::Vco1, Input::Vca, 1.).unwrap();
    let recovered = (0..2048)
        .map(|_| v.tick(&p, 0., false).abs())
        .fold(0., f32::max);
    assert!(recovered > 0.1);
    for _ in 0..6000 {
        v.tick(&p, 0., true);
    }
    assert!(v.finished());
}

#[test]
fn lab440_patch_order_and_strong_audio_fm_are_audible() {
    let mut p = LabPatch {
        graph: Graph::empty(),
        fm_depth: 18.,
        second_level: 0.86,
        second_interval: 7.,
        ..LabPatch::default()
    };
    // Connect backwards. VCO 2 must be computed before VCO 1 despite its ID.
    p.graph.connect(Node::Vco1, Input::Out, 1.).unwrap();
    let clean = p;
    p.graph.connect(Node::Vco2, Input::Pitch1, 1.).unwrap();
    let mut a = start(&clean);
    let mut b = start(&p);
    let mut err = 0.;
    for _ in 0..4800 {
        err += (a.tick(&clean, 0., false) - b.tick(&p, 0., false)).abs();
    }
    assert!(err / 4800. > 0.025);
    assert_eq!(a.layers[0].rate, 0.);
    assert_eq!(b.layers[0].rate, 48000.);
}

#[test]
fn lab440_no_gain_input_opens_vca_but_zero_pressure_cable_closes_it() {
    let mut p = LabPatch {
        graph: Graph::empty(),
        pressure_depth: 0.,
        release: 0.015,
        ..LabPatch::default()
    };
    p.graph.connect(Node::Vco1, Input::Vca, 1.).unwrap();
    p.graph.connect(Node::Vca, Input::Out, 1.).unwrap();
    p.graph.connect(Node::Pressure, Input::Gain, 1.).unwrap();
    let mut v = start(&p);
    for _ in 0..1000 {
        assert_eq!(v.tick(&p, 0., false), 0.);
    }
    let touch = Expression {
        pressure: 0.9,
        ..Expression::default()
    };
    let peak = (0..4096)
        .map(|_| v.tick_mod(&p, 0., false, touch).abs())
        .fold(0., f32::max);
    assert!(peak > 0.1);
    for _ in 0..12000 {
        v.tick_mod(&p, 0., true, touch);
    }
    assert!(v.finished());
}

#[test]
fn lab440_patch_noise_ring_drive_and_cv_at_audio_rate() {
    let mut p = LabPatch {
        graph: Graph::empty(),
        lfo_rate: 8.,
        mod_release: 0.01,
        release: 0.01,
        noise_level: 0.7,
        ..LabPatch::default()
    };
    for (from, to, amount) in [
        (Node::Noise, Input::RingA, 1.),
        (Node::Vco1, Input::RingB, 1.),
        (Node::Ring, Input::Drive, 1.),
        (Node::Lfo, Input::DriveCv, 0.35),
        (Node::Wheel, Input::Rate, 0.55),
        (Node::Drive, Input::Filter, 1.),
        (Node::Slide, Input::Cutoff, -0.5),
        (Node::Velocity, Input::Resonance, 0.5),
        (Node::Filter, Input::Vca, 1.),
        (Node::ModEnv, Input::Gain, 1.),
        (Node::Vca, Input::Out, 1.),
    ] {
        p.graph.connect(from, to, amount).unwrap();
    }
    let mut v = start(&p);
    let mut energy = 0.;
    for i in 0..18000 {
        let e = Expression {
            pressure: 0.4,
            slide: 0.2,
            velocity: 0.9,
            wheel: 0.7,
        };
        let x = v.tick_mod(&p, 0., i > 9600, e);
        assert!(x.is_finite() && x.abs() < 0.95);
        energy += x * x;
    }
    assert!(energy > 0.5);
    assert!(v.finished());
}

#[test]
fn brisa_series_feeds_the_second_circuit_from_the_first() {
    let mut p = LabPatch::from_params(&lab::preset(49));
    p.graph = p.graph.series().unwrap();
    p.strike = 0.;
    let mut v = start(&p);
    let mut expected = super::super::filter::Vcf::new(48., 48000., &p, true);
    let mut delta = 0.;
    for i in 0..6000 {
        let t = v.env_time;
        let y = v.tick(&p, 0., false);
        assert!(y.is_finite());
        let a = bounded(v.vcf_a.prev_output as f32);
        let b = expected.vcf(&p, f64::from(a), t, v.color.filter, 0., 0.);
        assert_eq!(v.vcf_b.prev_output.to_bits(), b.to_bits(), "sample {i}");
        delta += (f64::from(a) - b).abs();
    }
    assert!(delta > 1.);
}

#[test]
fn brisa_parallel_branches_are_independent_and_sum_at_the_vca() {
    let mut p = LabPatch::from_params(&lab::preset(49));
    p.graph = p.graph.parallel().unwrap();
    assert!(p.filter_b.hq && p.hq);
    let mut left = p;
    left.graph.disconnect(Node::FilterB, Input::Vca);
    let mut right = p;
    right.graph.disconnect(Node::Filter, Input::Vca);
    let (mut mix, mut a, mut b) = (start(&p), start(&left), start(&right));
    let mut peak = 0f32;
    for i in 0..5500 {
        if i == 1000 {
            p.filter_b.cutoff = 1500.;
            right.filter_b = p.filter_b;
        }
        if i == 2000 {
            p.resonance = 0.93;
            left.resonance = p.resonance;
        }
        let actual = mix.tick(&p, 0., false);
        let sum = a.tick(&left, 0., false) + b.tick(&right, 0., false);
        assert_eq!(
            mix.vcf_a.prev_output.to_bits(),
            a.vcf_a.prev_output.to_bits()
        );
        assert_eq!(
            mix.vcf_b.prev_output.to_bits(),
            b.vcf_b.prev_output.to_bits()
        );
        assert!((actual - sum).abs() < 1e-6, "sample {i}: {actual} vs {sum}");
        peak = peak.max(actual.abs());
    }
    assert!(peak > 0.01);
}

#[test]
fn live_filter_rewiring_drops_stale_state_and_respects_silence() {
    let mut p = LabPatch::from_params(&lab::preset(49));
    let mut v = start(&p);
    for i in 0..6000 {
        match i {
            500 => p.graph = p.graph.series().unwrap(),
            1300 => {
                p.filter_b.hq = false;
                p.graph = p.graph.parallel().unwrap();
            }
            2600 => {
                p.filter_b.bandpass = true;
                p.filter_b.temperature = 42.;
            }
            4000 => p.graph = p.graph.single().unwrap(),
            4700 => p.graph = Graph::empty(),
            _ => {}
        }
        let y = v.tick(&p, 0., false);
        assert!(y.is_finite());
        if i == 3999 {
            assert!(v.vcf_b.cutoff > 0.);
        }
        if i >= 4000 {
            assert_eq!(v.vcf_b.cutoff, 0.);
        }
        if i >= 4700 {
            assert_eq!(y, 0.);
        }
    }
}

#[test]
fn modular_unison_matches_four_independent_circuits_through_repatch_and_release() {
    let mut p = LabPatch::from_params(&lab::preset(lab::MEDIANOCHE));
    p.graph = Graph::empty();
    for (node, input, amount) in [
        (Node::Vco1, Input::Filter, 1.),
        (Node::Vco2, Input::FilterB, 1.),
        (Node::Filter, Input::Mix, 0.7),
        (Node::FilterB, Input::Mix, 0.4),
        (Node::Lfo, Input::Resonance, 0.165),
        (Node::Lfo, Input::ResonanceB, -0.25),
        (Node::Velocity, Input::CutoffB, 0.2),
        (Node::Mix, Input::Drive, 1.),
        (Node::Mix, Input::Vca, 0.525),
        (Node::Drive, Input::Vca, 0.475),
        (Node::Env, Input::Gain, 1.),
        (Node::Vca, Input::Out, 1.),
    ] {
        p.graph.connect(node, input, amount).unwrap();
    }
    p.second_level = 0.09;
    p.sine_blend = 0.99;
    p.ladder = true;
    p.bandpass = false;
    p.filter_b.ladder = false;
    p.filter_b.bandpass = false;
    p.release = 0.01;
    let mut units = std::array::from_fn(|i| {
        let mut v = LabVoice::default();
        v.strike(60, 48000., &p, i as u32 + 123);
        v
    });
    let mut scalar = units;
    let pitch = [-0.21, -0.07, 0.07, 0.21];
    let mut peak = 0f32;
    for frame in 0..12000 {
        match frame {
            1000 => p.second_level = 0.,
            1800 => p.second_level = -0.24,
            2500 => p.filter_b.hq = !p.filter_b.hq,
            3000 => p.hq = !p.hq,
            3600 => p.graph.connect(Node::Vco1, Input::Pitch2, 0.33).unwrap(),
            4500 => p.filter_b.bandpass = true,
            _ => {}
        }
        let expr = Expression {
            wheel: 0.16,
            slide: -0.1,
            pressure: 0.22,
            velocity: 0.74,
        };
        let released = frame >= 5000;
        let y = LabVoice::tick_stack(&mut units.each_mut(), &p, pitch, [released; 4], [expr; 4]);
        for i in 0..4 {
            let reference = scalar[i].tick_mod(&p, pitch[i], released, expr);
            assert_eq!(
                y[i].to_bits(),
                reference.to_bits(),
                "frame {frame}, copy {i}"
            );
            assert_eq!(units[i].finished(), scalar[i].finished());
            peak = peak.max(reference.abs());
        }
        if units.iter().any(LabVoice::finished) {
            break;
        }
    }
    assert!(peak > 0.001);
}

#[test]
fn parallel_vcfs_recombine_before_the_mixer_without_a_comb_notch() {
    let mut p = LabPatch {
        graph: Graph::empty(),
        sine_blend: 1.,
        cutoff: 12000.,
        ..LabPatch::default()
    };
    p.filter_b.cutoff = p.cutoff;
    p.filter_b.resonance = p.resonance;
    p.filter_b.drive = p.drive;
    for (from, to, gain) in [
        (Node::Vco1, Input::Filter, 0.5),
        (Node::Vco1, Input::FilterB, 0.5),
        (Node::Filter, Input::Mix, 1.),
        (Node::FilterB, Input::Mix, 1.),
        (Node::Mix, Input::Vca, 1.),
        (Node::Env, Input::Gain, 1.),
        (Node::Vca, Input::Out, 1.),
    ] {
        p.graph.connect(from, to, gain).unwrap();
    }
    // At 48 kHz the 22.5-sample oversampling delay puts the two branches
    // almost exactly out of phase near C6. Compare with both at 1x.
    let render = |p: &LabPatch| {
        let mut v = LabVoice::default();
        v.start(84, 48000., p);
        (0..4800).map(|_| v.tick(p, 0., false)).collect::<Vec<_>>()
    };
    let energy = |y: &[f32]| y[960..].iter().map(|x| x * x).sum::<f32>();
    p.filter_b.hq = false;
    let dry = energy(&render(&p));
    assert!(dry > 1.);
    for (a, b) in [(true, false), (false, true)] {
        p.hq = a;
        p.filter_b.hq = b;
        let mixed = render(&p);
        assert!((0.95..1.05).contains(&(energy(&mixed) / dry)));

        // Returning the same pair at two jacks must use one alignment clock.
        let mut split = p;
        split.graph.connect(Node::Mix, Input::Vca, 0.5).unwrap();
        split.graph.connect(Node::Filter, Input::Vca, 0.5).unwrap();
        split.graph.connect(Node::FilterB, Input::Vca, 0.5).unwrap();
        for (x, y) in mixed.into_iter().zip(render(&split)) {
            assert!((x - y).abs() < 1e-6);
        }
    }
}

#[test]
fn pulse_is_unipolar_and_only_a_new_note_samples_the_new_duration() {
    let mut p = LabPatch {
        mod_attack: 0.010,
        ..LabPatch::default()
    };
    p.graph.connect(Node::Pulse, Input::Pitch1, 0.25).unwrap();
    let sample = |v: &mut LabVoice, p: &LabPatch, t| {
        let mut values = [0.; Node::ALL.len()];
        v.route_node(
            p,
            Node::Pulse,
            &mut values,
            Signal {
                bend: 0.,
                e: Expression::default(),
                cutoff: 1.,
                t,
            },
        );
        values[Node::Pulse as usize]
    };
    let mut v = start(&p);
    assert_eq!(sample(&mut v, &p, 0.), 1.);
    assert_eq!(sample(&mut v, &p, 0.008), 1.);
    assert!((sample(&mut v, &p, 0.00925) - 0.5).abs() < 1e-5);
    assert_eq!(sample(&mut v, &p, 0.010), 0.);
    p.mod_attack = 0.04;
    assert_eq!(sample(&mut v, &p, 0.015), 0.);
    v.start(48, 48000., &p);
    assert_eq!(sample(&mut v, &p, 0.015), 1.);
    v.tick(&p, 0., true);
    assert_eq!(sample(&mut v, &p, 0.016), 0.);
}

#[test]
fn pulse_gates_once_per_voice_independent_of_rate_and_render_blocks() {
    use crate::audio::synth::NativeSynthEngine;
    let mut p = LabPatch {
        graph: Graph::empty(),
        mod_attack: 0.024,
        ..LabPatch::default()
    };
    p.graph.connect(Node::Vco1, Input::Vca, 1.).unwrap();
    p.graph.connect(Node::Pulse, Input::Gain, 1.).unwrap();
    p.graph.connect(Node::Vca, Input::Out, 1.).unwrap();
    let mut params = lab::preset(0);
    params.lab = p.normalized();
    for rate in [44100, 48000, 96000] {
        let render = |frames| {
            let mut engine = NativeSynthEngine::new(params.clone(), rate);
            engine.midi(0x90, 60, 100);
            let mut y = vec![0.; rate as usize / 10];
            for block in y.chunks_mut(frames) {
                engine.render(block, &mut [0.; 256][..block.len()]);
            }
            y
        };
        let y = render(256);
        assert_eq!(y, render(37));
        let ms = |n| rate as usize * n / 1000;
        assert!(y[ms(20)..ms(22)].iter().any(|x| x.abs() > 0.01));
        assert!(y[ms(25)..].iter().all(|&x| x == 0.));
    }
}

#[test]
fn signed_audio_sends_share_the_vca_envelope_in_grouped_and_scalar_rendering() {
    let mut p = LabPatch::from_params(&lab::preset(lab::MEDIANOCHE));
    p.graph = Graph::empty();
    p.graph.connect(Node::Vco1, Input::Body, 0.33).unwrap();
    p.graph.connect(Node::Vco1, Input::Presence, -0.08).unwrap();
    p.graph.connect(Node::Vco1, Input::BodyLow, -0.08).unwrap();
    p.graph
        .connect(Node::Vco1, Input::PresenceLow, 0.13)
        .unwrap();
    p.graph.connect(Node::Env, Input::Gain, 0.67).unwrap();
    p.graph.connect(Node::Vca, Input::Out, 1.).unwrap();
    assert!(p.graph.audible());
    assert!(!p.graph.allows(Node::Env, Input::Body));
    assert!(!p.graph.allows(Node::Vca, Input::Presence));
    let mut params = lab::preset(0);
    params.lab = p.normalized();
    assert_eq!(LabPatch::from_params(&params).graph, p.graph);
    let mut units = [36, 48, 56, 75].map(|note| {
        let mut v = LabVoice::default();
        v.start(note, 48000., &p);
        v
    });
    let mut reference = units;
    let mut peak = 0_f32;
    for frame in 0..2400 {
        if frame == 800 {
            p.graph.disconnect(Node::Vco1, Input::Body);
        }
        if frame == 1600 {
            p.graph.connect(Node::Vco1, Input::Vca, 0.58).unwrap();
        }
        let plan = super::super::QuadPlan::for_render(&p).unwrap();
        let expr = [Expression::default(); 4];
        let out = plan.tick(units.each_mut(), &p, [0.; 4], [false; 4], expr);
        for i in 0..4 {
            let expected = reference[i].tick_mod(&p, 0., false, expr[i]);
            assert_eq!(out[i].to_bits(), expected.to_bits());
            if frame < 800 {
                peak = peak.max(out[i].abs());
            }
        }
    }
    assert!(peak > 0.01);
}
