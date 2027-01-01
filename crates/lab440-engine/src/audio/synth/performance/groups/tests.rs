use super::*;
use crate::audio::synth::NativeSynthEngine;
use crate::devices::lab440::{
    self as lab,
    graph::{Graph, Input, Node},
};

fn engine() -> NativeSynthEngine {
    let mut p = lab::preset(0);
    p.set_param(lab::MPE, 1.);
    let mut e = NativeSynthEngine::new(p, 48000);
    for i in 1..=7u8 {
        e.midi(0x90 | i, 29 + 5 * i, 60 + 8 * i);
        e.midi(0xe0 | i, 15 * i, 60 + i);
        e.midi(0xb0 | i, 74, 14 * i);
        e.midi(0xd0 | i, 17 * i, 0);
    }
    e
}

pub(super) fn wired() -> Graph {
    let mut g = Graph::empty();
    for (from, to, amount) in [
        (Node::Lfo, Input::Pitch1, 0.28),
        (Node::Lfo, Input::Pitch2, -0.15),
        (Node::Vco1, Input::Mix, 0.71),
        (Node::Vco2, Input::Mix, -0.83),
        (Node::Vco3, Input::Mix, 0.41),
        (Node::Mix, Input::Filter, 0.83),
        (Node::FilterEnv, Input::Cutoff, -0.45),
        (Node::Filter, Input::Vca, -0.90),
        (Node::Env, Input::Gain, 0.77),
        (Node::Vca, Input::Out, 0.92),
    ] {
        g.connect(from, to, amount).unwrap();
    }
    g
}

fn compare(
    a: &mut NativeSynthEngine,
    b: &mut NativeSynthEngine,
    p: &LabPatch,
    frames: usize,
    expect_group: bool,
) {
    let render = |e: &NativeSynthEngine| {
        Render::new(
            p,
            QuadPlan::for_render(p),
            &e.voices,
            e.members[0],
            -0.22,
            0.3,
            1. / 192.,
            1. / 288.,
            0.67,
        )
    };
    let mut group = render(a);
    let mut scalar = render(b);
    scalar.plan = None;
    if expect_group {
        assert!(group.plan.is_some());
    }
    let mut peak = 0_f32;
    for i in 0..frames {
        let (l, r) = group.sample(&mut a.voices);
        let (x, y) = scalar.sample(&mut b.voices);
        assert_eq!(
            [l.to_bits(), r.to_bits()],
            [x.to_bits(), y.to_bits()],
            "frame {i}"
        );
        assert_eq!(group.active, scalar.active);
        peak = peak.max(l.abs()).max(r.abs());
    }
    if expect_group {
        assert!(peak > 0.);
    }
}

#[test]
fn changing_unison_and_repatching_preserve_member_expression_and_tails() {
    let (mut a, mut b) = (engine(), engine());
    let mut p = LabPatch::from_params(a.params());
    p.graph = wired();
    p.release = 0.01;
    p.second_level = 0.6;
    p.third.level = 0.4;
    p.drive = 0.35;
    p.spread = 0.72;
    p.sweep = 0.66;
    for n in [1, 2, 3, 4, 2, 1] {
        p.unison = n;
        p.hq = n != 3;
        compare(&mut a, &mut b, &p, 540, true);
    }
    p.graph.connect(Node::Vco1, Input::Pitch2, 0.25).unwrap();
    assert!(QuadPlan::new(&p).is_none());
    compare(&mut a, &mut b, &p, 77, false);
    p.graph.disconnect(Node::Vco1, Input::Pitch2);
    for e in [&mut a, &mut b] {
        e.midi(0xb0, 64, 127);
        for i in [1, 3, 6, 7] {
            e.midi(0x80 | i, 29 + 5 * i, 0);
        }
    }
    compare(&mut a, &mut b, &p, 61, true);
    for e in [&mut a, &mut b] {
        e.midi(0xb0, 64, 0);
    }
    p.ladder = true;
    compare(&mut a, &mut b, &p, 8600, true);
    assert_eq!(a.voices.iter().filter(|v| v.active).count(), 3);
    p.bandpass = true;
    p.ladder = false;
    assert!(QuadPlan::new(&p).is_none());
    compare(&mut a, &mut b, &p, 256, false);
}

#[test]
fn ladder_stops_each_lane_independently_during_modulation_and_steals() {
    let (mut a, mut b) = (engine(), engine());
    let mut p = LabPatch::from_params(&lab::preset(49));
    assert!(p.ladder);
    for (n, hz, res, hq) in [
        (1, 41., 0.04, false),
        (2, 14200., 1., true),
        (1, 340., 0.66, true),
    ] {
        p.unison = n;
        p.hq = hq;
        p.cutoff = hz;
        p.resonance = res;
        for e in [&mut a, &mut b] {
            for i in 1..=8 {
                e.midi(0x90 | i, 29 + 5 * i, 94);
            }
        }
        compare(&mut a, &mut b, &p, 1024, true);
    }
}

#[test]
fn dual_returns_match_the_graph_when_the_last_group_breaks_up() {
    let (mut a, mut b) = (engine(), engine());
    let mut p = LabPatch::from_params(&lab::preset(49));
    let base = p.graph;
    p.release = 0.01;
    p.filter_b.hq = !p.hq;
    p.graph = base.parallel().unwrap();
    compare(&mut a, &mut b, &p, 700, true);
    // Leave just one key held. Its two VCFs must advance exactly once
    // when its former neighbors have already reached silence.
    for e in [&mut a, &mut b] {
        for i in 2..=7 {
            e.midi(0x80 | i, 29 + 5 * i, 0);
        }
    }
    compare(&mut a, &mut b, &p, 10000, true);
    assert_eq!(a.voices.iter().filter(|v| v.active).count(), 1);
    p.graph = base.series().unwrap();
    compare(&mut a, &mut b, &p, 511, true);
    p.unison = 2;
    compare(&mut a, &mut b, &p, 511, true);
    p.graph = base.parallel().unwrap();
    for e in [&mut a, &mut b] {
        e.midi(0x92, 55, 99);
    }
    compare(&mut a, &mut b, &p, 512, true);
}

#[test]
fn modulated_oscillator_pairs_match_scalar_through_fades_and_chord_changes() {
    let (mut a, mut b) = (engine(), engine());
    let mut p = LabPatch::from_params(&lab::preset(0));
    p.graph = wired();
    p.graph.disconnect(Node::Vco3, Input::Mix);
    p.unison = 2;
    p.hq = true;
    p.pitch_drop = 0.;
    p.fm_depth = 1.;
    p.second_level = 0.2;
    p.release = 0.02;
    p.drive = 0.034;
    compare(&mut a, &mut b, &p, 1600, true);
    for e in [&mut a, &mut b] {
        for i in 1..=6 {
            e.midi(0x80 | i, 29 + 5 * i, 0);
            e.midi(0x90 | i, 43 + 5 * i, 104);
        }
    }
    compare(&mut a, &mut b, &p, 12000, true);
    for level in [0., 0.5, -0.1] {
        p.second_level = level;
        compare(&mut a, &mut b, &p, 3400, true);
    }
}

#[test]
fn custom_graph_matches_per_note_render_at_every_unison_width() {
    let (mut a, mut b) = (engine(), engine());
    let mut p = LabPatch::from_params(a.params());
    p.graph = wired();
    p.graph.connect(Node::Lfo, Input::Resonance, 0.18).unwrap();
    p.second_level = 0.4;
    p.ladder = true;
    p.release = 0.02;
    for n in [1, 2, 3, 4, 3, 1] {
        p.unison = n;
        compare(&mut a, &mut b, &p, 625, true);
    }
    for e in [&mut a, &mut b] {
        for i in 1..=7u8 {
            e.midi(0x80 | i, 29 + 5 * i, 0);
        }
    }
    compare(&mut a, &mut b, &p, 12000, true);
}

#[test]
fn four_copy_unison_has_a_centered_pitch_on_each_side() {
    for width in [0., 0.5, 1.] {
        let mut p = LabPatch::default();
        p.unison = 4;
        p.spread = width;
        let mut e = NativeSynthEngine::new(lab::preset(0), 48000);
        let stack = &mut e.voices[0].circuit;
        stack.start(69, 48000., &p, 1);
        for side in [-1., 1.] {
            let weights = stack.pan.map(|x| 1. + side * x);
            let cents: f32 = weights
                .iter()
                .enumerate()
                .map(|(i, w)| w * position(i, 4) * p.detune)
                .sum();
            assert!(cents.abs() < 1e-4);
            assert!((weights.iter().sum::<f32>() - 4.).abs() < 1e-5);
        }
    }
}
