use super::*;
use elevate::primitives::lab_drive::LATENCY;
use std::f64::consts::TAU as TURN;

fn render(kind: f32, level: f32, warm: bool, f: impl Fn(f64) -> f64) -> Vec<[f32; 2]> {
    let mut d = drive(
        48_000.,
        &[
            (2, 100.),
            (6, 1.),
            (8, kind),
            (13, kind),
            (18, kind),
            (9, level),
            (14, level),
            (19, level),
            (15, 0.),
            (24, 1.),
            (29, if warm { 1. } else { 0. }),
            (30, 68.),
        ],
    );
    let mut x: Vec<_> = (0..48_000)
        .map(|i| [f(i as f64 * TURN / 48_000.) as f32, 0.])
        .collect();
    d.process(&mut x);
    x
}
fn magnitude(x: &[[f32; 2]], hz: f64) -> f64 {
    let (c, s) = x[24_000..]
        .iter()
        .enumerate()
        .fold((0., 0.), |(c, s), (i, y)| {
            let (sin, cos) = (TURN * hz * i as f64 / 48000.).sin_cos();
            (c + f64::from(y[0]) * cos, s + f64::from(y[0]) * sin)
        });
    c.hypot(s) / 12_000.
}

#[test]
fn warm_separates_bass_from_treble_at_matched_harmonic_distortion() {
    // Calibrate each three-cell chain to ~5% THD with a 1 kHz tone.
    // Reuse those drive settings for a separate 80 Hz + 3 kHz probe.
    for (kind, (classic, warm)) in [(30.6, 36.9), (34., 46.6), (21.3, 23.2), (46.9, 60.7)]
        .into_iter()
        .enumerate()
    {
        let measure = |voicing, depth| {
            let calibration = render(kind as f32, depth, voicing, |t| 0.25 * (1000. * t).sin());
            let thd = (2..=23)
                .map(|n| magnitude(&calibration, 1000. * n as f64).powi(2))
                .sum::<f64>()
                .sqrt()
                / magnitude(&calibration, 1000.);
            assert!((0.047..0.053).contains(&thd), "model {kind}, THD {thd}");
            let two = render(kind as f32, depth, voicing, |t| {
                0.5 * (80. * t).sin() + 0.125 * (3000. * t).sin()
            });
            let side = (-4..=4)
                .filter(|&n| n != 0)
                .map(|n| magnitude(&two, 3000. + n as f64 * 80.).powi(2))
                .sum::<f64>()
                .sqrt();
            let carrier = magnitude(&two, 3000.);
            assert!(carrier > 0.045, "treble lost for {kind}");
            side / carrier
        };
        let before = measure(false, classic);
        let after = measure(true, warm);
        assert!(after < before * 0.20, "model {kind}: {before} to {after}");
    }
}

#[test]
fn warm_does_not_pull_quiet_tails_up_by_tens_of_decibels() {
    for kind in 0..4 {
        let y = render(kind as f32, 75., true, |t| 0.0001 * (1000. * t).sin());
        assert!((0.00008..0.00016).contains(&magnitude(&y, 1000.)));
    }
}

#[test]
fn switching_color_under_load_preserves_alignment_and_has_no_block_seams() {
    let mut x = probe(23927);
    for (i, y) in x.iter_mut().enumerate() {
        y[1] = (i as f32 * 0.03).cos() * 0.22;
    }
    for hq in [0., 1.] {
        let play = |block: usize, mix: f32| {
            let mut v = x.clone();
            let mut fx = drive(48000., &[(2, mix), (24, hq), (4, 67.), (28, 20.)]);
            for (n, section) in v.chunks_mut(1303).enumerate() {
                fx.set_parameter(ParameterId(29), (n % 2) as f32).unwrap();
                fx.set_parameter(ParameterId(30), ((n * 37) % 101) as f32)
                    .unwrap();
                for part in section.chunks_mut(block) {
                    fx.process(part);
                }
            }
            v
        };
        let a = play(31, 100.);
        let b = play(1024, 100.);
        assert!(a == b && a != x);
        let offset = if hq > 0. { LATENCY } else { 0 };
        let clean = play(17, 0.);
        assert!(clean[..offset].iter().all(|v| *v == [0.; 2]));
        assert!(clean[offset..] == x[..x.len() - offset]);
    }
}

#[test]
fn warm_recovers_from_overload_and_sleeps_with_high_feedback() {
    for rate in [8000., 44100., 96000.] {
        let mut fx = LabDrive::new(ProcessSpec::new(rate).unwrap());
        for (id, v) in [
            (24, 1.),
            (29, 1.),
            (30, 100.),
            (6, 1.),
            (4, 70.),
            (9, 100.),
            (14, 100.),
            (19, 100.),
            (10, -100.),
            (15, 100.),
            (20, 85.),
            (23, 18.),
        ] {
            fx.set_parameter(ParameterId(id), v).unwrap();
        }
        let mut impact = vec![[12., 0.]; 1000];
        fx.process(&mut impact);
        assert!(impact.iter().all(|v| v[0].is_finite() && v[1] == 0.));
        let mut tail = vec![[0.; 2]; rate as usize * 4];
        fx.process(&mut tail);
        assert!(tail[..200].iter().any(|v| v[0] != 0.));
        assert!(tail[tail.len() - 500..].iter().all(|v| *v == [0.; 2]));
        assert!(fx.process_silence(256));
    }
}
