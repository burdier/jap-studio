//! Regressions through Jap's actual descriptor, parameter adapter and rack runtime.
use elevate::{
    ParameterId, Primitive, ProcessSpec,
    devices::{Device, audio_component::AudioComponentDevice},
    primitives::lab_drive::LabDrive,
    scripting::audio_components::parse,
};
use std::{f32::consts::TAU, sync::Arc};

fn drive(sr: f64, params: &[(u32, f32)]) -> AudioComponentDevice {
    let descriptor = parse(include_str!(
        "../assets/scripts/components/audio/lab_drive.lua"
    ))
    .unwrap();
    assert_eq!(descriptor.controls.len(), LabDrive::INFO.parameters.len());
    for (c, p) in descriptor.controls.iter().zip(LabDrive::INFO.parameters) {
        assert_eq!(
            (c.id, c.key.as_str(), c.min, c.max, c.default),
            (p.id.0, p.key, p.min, p.max, p.default)
        );
    }
    let mut d =
        AudioComponentDevice::new(Arc::new(descriptor), ProcessSpec::new(sr).unwrap()).unwrap();
    for &(id, v) in params {
        d.set_parameter(ParameterId(id), v).unwrap();
    }
    d
}
fn probe(n: usize) -> Vec<[f32; 2]> {
    (0..n)
        .map(|i| {
            let t = i as f32 * TAU / 48000.;
            [
                0.45 * (91. * t).sin() + 0.27 * (837. * t).cos() + 0.2 * (8175. * t).sin(),
                0.,
            ]
        })
        .collect()
}

#[test]
fn lab_drive_reconstructs_and_preserves_the_dry_bus() {
    let original = probe(6011);
    for param in [
        vec![(2, 0.), (23, 16.)],
        vec![(8, 4.), (13, 4.), (18, 4.)],
        vec![(9, 0.), (14, 0.), (19, 0.)],
    ] {
        let mut d = drive(48000., &param);
        let mut signal = original.clone();
        d.process(&mut signal);
        assert_eq!(signal, original);
    }
    let mut d = drive(48000., &[]);
    let mut signal = original.clone();
    d.set_bypassed(true).unwrap();
    d.process(&mut signal);
    assert_eq!(signal, original);
    d.set_bypassed(false).unwrap();
    d.process(&mut signal);
    assert_ne!(signal, original);
    assert!(signal.iter().all(|x| x[1] == 0. && x[0].is_finite()));
    d.reset();
    let mut reset = original.clone();
    d.process(&mut reset);
    assert_eq!(signal, reset);
}
#[test]
fn lab_drive_split_solos_isolate_and_sum_even_at_partial_mix() {
    let original = probe(24181);
    let mut sum = vec![0.; original.len()];
    for i in 1..=3 {
        let mut d = drive(
            48000.,
            &[(5, i as f32), (8, 4.), (13, 4.), (18, 4.), (2, 35.)],
        );
        let mut band = original.clone();
        d.process(&mut band);
        for (s, f) in sum.iter_mut().zip(&band) {
            *s += f[0];
        }
        let amp = |hz: f32| {
            let (x, y) = band[181..]
                .iter()
                .enumerate()
                .fold((0., 0.), |(a, b), (n, f)| {
                    let t = TAU * hz * n as f32 / 48000.;
                    (a + t.sin() * f[0], b + t.cos() * f[0])
                });
            (x * x + y * y).sqrt()
        };
        let bins = [amp(91.), amp(837.), amp(8175.)];
        assert!(bins.iter().all(|&v| v <= bins[i - 1]), "{bins:?}");
    }
    assert!(
        original
            .iter()
            .zip(sum)
            .all(|(f, s)| (s - f[0]).abs() < 2e-7)
    );
}
#[test]
fn lab_drive_render_is_independent_of_buffers_during_repatch_and_cv() {
    let render = |block: usize, cv: f32| {
        let mut d = drive(48000., &[(4, 56.), (12, 60.), (22, -31.)]);
        let mut audio = probe(9721);
        let key = vec![[cv; 2]; block];
        for (i, part) in audio.chunks_mut(881).enumerate() {
            d.set_parameter(ParameterId(7), (i % 6) as f32).unwrap();
            d.set_parameter(ParameterId(6), (i % 3) as f32).unwrap();
            d.set_parameter(ParameterId(0), 70. + i as f32 * 28.)
                .unwrap();
            d.set_parameter(ParameterId(13), (i % 5) as f32).unwrap();
            for chunk in part.chunks_mut(block) {
                d.process_sidechain(chunk, Some(&key[..chunk.len()]));
            }
        }
        audio
    };
    assert_eq!(render(37, 0.8), render(917, 0.8));
    assert_ne!(render(128, 0.8), render(128, 0.));
}
#[test]
fn lab_drive_drive_models_and_patch_orders_are_audibly_distinct() {
    let render = |model, order, mode| {
        let mut x = probe(4800);
        drive(
            48000.,
            &[(8, model), (9, 82.), (7, order), (6, mode), (2, 100.)],
        )
        .process(&mut x);
        x
    };
    let different = |a: Vec<[f32; 2]>, b: Vec<[f32; 2]>| {
        a.iter()
            .zip(b)
            .map(|(s, t)| (s[0] - t[0]).abs())
            .sum::<f32>()
            / a.len() as f32
            > 0.001
    };
    for m in 0..4 {
        for other in m + 1..5 {
            assert!(different(
                render(m as f32, 0., 0.),
                render(other as f32, 0., 0.)
            ));
        }
    }
    for mode in [0., 1.] {
        assert!(different(render(1., 0., mode), render(1., 5., mode)));
    }
    assert!(different(render(0., 0., 2.), render(0., 0., 1.)));
}
#[test]
fn lab_drive_return_is_stable_and_releases_to_silence() {
    for sr in [8000., 44100., 48000., 96000.] {
        for circuit in 0..4 {
            let mut d = drive(
                sr,
                &[
                    (4, 70.),
                    (6, 1.),
                    (8, circuit as f32),
                    (9, 100.),
                    (10, 100.),
                    (14, 100.),
                    (15, -80.),
                    (19, 100.),
                    (23, 18.),
                ],
            );
            let mut burst = probe(2000);
            d.process(&mut burst);
            let mut tail = vec![[0.; 2]; sr as usize * 2];
            d.process(&mut tail);
            assert!(
                burst
                    .iter()
                    .chain(&tail)
                    .flatten()
                    .all(|x| x.is_finite() && x.abs() < 3.)
            );
            let peak = tail[tail.len() - 1000..]
                .iter()
                .flatten()
                .map(|x| x.abs())
                .fold(0., f32::max);
            assert!(peak < 1e-6, "sr {sr}, circuit {circuit}, tail {peak}");
        }
    }
}
#[test]
fn lab_drive_rejects_wrong_values_and_recovers_from_nonfinite_input() {
    let mut d = LabDrive::new(ProcessSpec::new(44100.).unwrap());
    for (id, v) in [(7, 6.), (8, 2.5), (4, 71.), (24, 0.), (19, f32::NAN)] {
        assert!(d.set_parameter(ParameterId(id), v).is_err());
    }
    let mut x = probe(1200);
    x[3] = [f32::INFINITY, f32::NAN];
    d.process(&mut x);
    assert!(x.iter().flatten().all(|x| x.is_finite()));
}
