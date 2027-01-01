use super::{Expression, LabPatch, LabVoice, QuadPlan};
use crate::devices::lab440::{
    self as lab,
    graph::{Input, Node},
};

// Exercise the actual graph evaluator as the reference. Keeping the same four
// voices across blocks catches stale capacitors and delayed parallel returns.
struct Comparison {
    grouped: [LabVoice; 4],
    scalar: [LabVoice; 4],
}

impl Comparison {
    fn new(p: &LabPatch, rate: f32) -> Self {
        let scalar = [29, 33, 58, 75].map(|note| {
            let mut v = LabVoice::default();
            v.strike(note, rate, p, note as u32);
            v
        });
        Self {
            grouped: scalar,
            scalar,
        }
    }

    fn block(&mut self, p: &LabPatch, frames: usize, simd: bool, release: [bool; 4]) {
        let plan = QuadPlan::new(p);
        assert_eq!(plan.is_some(), simd);
        let expr = std::array::from_fn(|i| Expression {
            pressure: i as f32 * 0.23,
            slide: i as f32 * 0.31 - 0.5,
            velocity: (65 + i * 19) as f32 / 127.,
            wheel: 0.21,
        });
        let mut peak = 0_f32;
        for frame in 0..frames {
            let bend = [-0.12, 0.04, 0.23, -2. * frame as f32 / frames as f32];
            let one = |v: &mut LabVoice, i: usize| v.tick_mod(p, bend[i], release[i], expr[i]);
            let got = if let Some(q) = &plan {
                q.tick(self.grouped.each_mut(), p, bend, release, expr)
            } else {
                std::array::from_fn(|i| one(&mut self.grouped[i], i))
            };
            for (i, x) in got.into_iter().enumerate() {
                let reference = one(&mut self.scalar[i], i);
                assert_eq!(
                    x.to_bits(),
                    reference.to_bits(),
                    "lane {i}, frame {frame}, route {:?}, ladder {:?}, 2× {:?}",
                    p.graph.filter_routing(),
                    [p.ladder, p.filter_b.ladder],
                    [p.hq, p.filter_b.hq]
                );
                assert_eq!(self.grouped[i].finished(), self.scalar[i].finished());
                peak = peak.max(x.abs());
            }
            // The renderer regroups as soon as one member finishes.
            if self.scalar.iter().any(LabVoice::finished) {
                break;
            }
        }
        assert!(peak > 0.);
    }
}

#[test]
fn brisa_dual_routes_match_every_classic_ladder_and_oversampling_pair() {
    let stock = LabPatch::from_params(&lab::preset(49));
    for graph in [
        stock.graph.series().unwrap(),
        stock.graph.parallel().unwrap(),
    ] {
        for flags in 0..16 {
            let mut p = stock;
            p.graph = graph;
            p.ladder = flags & 1 != 0;
            p.filter_b.ladder = flags & 2 != 0;
            p.hq = flags & 4 != 0;
            p.filter_b.hq = flags & 8 != 0;
            p.filter_b.sweep = 3.2;
            p.filter_b.ftau = 0.052;
            p.filter_b.track = 0.61;
            p.filter_b.resonance = 0.94;
            let mut c = Comparison::new(&p, 48000.);
            c.block(&p, 321, true, [false; 4]);
        }
    }
}

#[test]
fn held_notes_keep_both_histories_through_signed_cables_repatch_and_release() {
    let mut p = LabPatch::from_params(&lab::preset(lab::MEDIANOCHE));
    let stock = p.graph;
    p.release = 0.01;
    p.graph = p.graph.series().unwrap();
    p.graph.connect(Node::Lfo, Input::Pitch1, -0.23).unwrap();
    p.graph
        .connect(Node::Filter, Input::FilterB, -0.81)
        .unwrap();
    p.graph.connect(Node::FilterB, Input::Vca, 0.76).unwrap();
    p.filter_b.sweep = 1.7;
    let mut c = Comparison::new(&p, 44100.);
    c.block(&p, 513, true, [false; 4]);

    p.graph = stock.parallel().unwrap();
    p.graph.connect(Node::Mix, Input::Filter, 0.83).unwrap();
    p.graph.connect(Node::Mix, Input::FilterB, -0.64).unwrap();
    p.graph.connect(Node::Filter, Input::Vca, -0.35).unwrap();
    p.graph.connect(Node::FilterB, Input::Vca, 0.91).unwrap();
    p.graph
        .connect(Node::FilterEnv, Input::CutoffB, -0.35)
        .unwrap();
    p.filter_b.hq = false;
    c.block(&p, 287, true, [false; 4]);

    // A hand-patched modulation must keep using the graph, then rejoin SIMD
    // without losing either the filter state or the alignment history.
    p.graph.connect(Node::Vco1, Input::Pitch2, 0.18).unwrap();
    c.block(&p, 61, false, [false; 4]);
    p.graph.disconnect(Node::Vco1, Input::Pitch2);
    c.block(&p, 179, true, [false; 4]);
    p.filter_b.ladder = true;
    p.filter_b.hq = true;
    p.hq = false;
    c.block(&p, 251, true, [false; 4]);
    p.filter_b.bandpass = true;
    p.filter_b.ladder = false;
    c.block(&p, 217, false, [false; 4]);
    p.filter_b.bandpass = false;
    p.filter_b.cutoff = 3200.;
    c.block(&p, 8000, true, [false, true, false, false]);
    assert_eq!(
        c.grouped.each_ref().map(LabVoice::finished),
        [false, true, false, false]
    );
}

#[test]
fn classic_two_pole_routes_match_scalar_during_live_repatches() {
    let mut p = LabPatch::from_params(&lab::preset(49));
    p.ladder = false;
    p.bandpass = false;
    p.filter_b.ladder = false;
    p.filter_b.bandpass = false;
    p.graph = p.graph.series().unwrap();
    let mut comparison = Comparison::new(&p, 48_000.);
    for (a, b) in [
        (Input::FilterLP12, Input::FilterBHP12),
        (Input::FilterHP12, Input::FilterBLP12),
        (Input::Filter, Input::FilterB),
    ] {
        p.graph.disconnect(Node::Mix, p.graph.filter_input(false));
        p.graph.disconnect(Node::Filter, p.graph.filter_input(true));
        p.graph.connect(Node::Mix, a, 1.).unwrap();
        p.graph.connect(Node::Filter, b, 1.).unwrap();
        for hq in 0..4 {
            p.hq = hq & 1 != 0;
            p.filter_b.hq = hq & 2 != 0;
            comparison.block(&p, 256, true, [false; 4]);
            p.graph = p.graph.parallel().unwrap();
            comparison.block(&p, 256, true, [false; 4]);
            p.graph = p.graph.series().unwrap();
        }
    }
}
