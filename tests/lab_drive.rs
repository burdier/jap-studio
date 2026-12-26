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
    for (id, v) in [
        (7, 6.),
        (8, 2.5),
        (4, 71.),
        (LabDrive::INFO.parameters.len() as u32, 0.),
        (29, 0.5),
        (30, 101.),
        (24, 0.5),
        (26, 2.),
        (19, f32::NAN),
    ] {
        assert!(d.set_parameter(ParameterId(id), v).is_err());
    }
    let mut x = probe(1200);
    x[3] = [f32::INFINITY, f32::NAN];
    d.process(&mut x);
    assert!(x.iter().flatten().all(|x| x.is_finite()));
}

#[test]
fn studio_delays_the_dry_bus_exactly_and_parallel_plugs_leave_it_alone() {
    use elevate::primitives::lab_drive::LATENCY;
    let original = probe(8303);
    for mode in 0..3 {
        for cfg in [
            vec![(2, 0.), (23, 10.)],
            vec![(25, 1.), (26, 1.), (27, 1.), (11, 10.), (4, 65.)],
        ] {
            let mut fx = drive(48000., &cfg);
            fx.set_parameter(ParameterId(24), 1.).unwrap();
            fx.set_parameter(ParameterId(6), mode as f32).unwrap();
            let mut x = original.clone();
            x.extend([[0.; 2]; LATENCY]);
            for part in x.chunks_mut(31) {
                fx.process(part);
            }
            assert_eq!(&x[..LATENCY], &[[0.; 2]; LATENCY]);
            assert_eq!(&x[LATENCY..], original.as_slice());
        }
    }
    for quality in [0., 1.] {
        let cfg = [
            (24, quality),
            (6, 2.),
            (4, 45.),
            (10, 40.),
            (15, -50.),
            (20, 80.),
        ];
        let mut a = drive(48000., &cfg);
        let mut b = drive(48000., &cfg);
        let mut straight = original.clone();
        let mut swapped = original.clone();
        a.process(&mut straight);
        for (i, part) in swapped.chunks_mut(773).enumerate() {
            b.set_parameter(ParameterId(7), (i % 6) as f32).unwrap();
            b.process(part);
        }
        assert_eq!(straight, swapped);
    }
}

#[test]
fn studio_reduces_foldback_and_keeps_the_top_octave_in_series() {
    // Coherent 250 ms window after startup. For the unbiased pair at
    // 8332 Hz the third harmonic is above Nyquist, so measure its image.
    fn measure(hq: f32, hz: f64, amp: f64, mode: f32, depth: f32, at: f64) -> f64 {
        let mut fx = drive(
            48000.,
            &[
                (24, hq),
                (2, 100.),
                (6, mode),
                (8, 1.),
                (13, 1.),
                (18, 1.),
                (9, depth),
                (14, depth),
                (19, depth),
                (15, 0.),
            ],
        );
        let omega = std::f64::consts::TAU / 48000.;
        let mut data: Vec<_> = (0..36000)
            .map(|n| [(amp * (n as f64 * omega * hz).sin()) as f32, 0.])
            .collect();
        fx.process(&mut data);
        let (a, b) = data[24000..]
            .iter()
            .enumerate()
            .fold((0., 0.), |(a, b), (n, v)| {
                let (s, c) = (n as f64 * omega * at).sin_cos();
                (a + s * v[0] as f64, b + c * v[0] as f64)
            });
        20. * (a.hypot(b) / 6000. / amp).log10()
    }
    let image = |hq| {
        measure(hq, 8332., 0.8, 2., 90., 48000. - 3. * 8332.)
            - measure(hq, 8332., 0.8, 2., 90., 8332.)
    };
    assert!(image(1.) < image(0.) - 20.);
    let pass = |h| measure(1., h, 0.0001, 1., 75., h);
    assert!((pass(1000.) - pass(16000.)).abs() < 0.15);
}

#[test]
fn studio_protects_a_hit_without_raising_the_sustain_or_forgetting_tails() {
    use elevate::primitives::lab_drive::LATENCY;
    let mut x = vec![[0.; 2]; 24000];
    for (n, f) in x.iter_mut().enumerate() {
        f[0] = 0.8 * (n as f32 * TAU * 800. / 48000.).sin();
    }
    let render = |punch| {
        let mut v = x.clone();
        let mut fx = drive(
            48000.,
            &[
                (24, 1.),
                (2, 100.),
                (28, punch),
                (6, 1.),
                (9, 90.),
                (14, 90.),
                (19, 90.),
            ],
        );
        for f in v.chunks_mut(251) {
            fx.process(f);
        }
        v
    };
    let hard = render(0.);
    let kept = render(100.);
    let err = |v: &[[f32; 2]]| {
        (0..96)
            .map(|i| (v[i + LATENCY][0] - x[i][0]).abs())
            .sum::<f32>()
    };
    assert!(err(&kept) < err(&hard) * 0.3);
    assert!(
        kept[18000..]
            .iter()
            .zip(&hard[18000..])
            .all(|(a, b)| (a[0] - b[0]).abs() < 0.0001 && a[1] == 0.)
    );
    let mut fx = LabDrive::new(ProcessSpec::new(48000.).unwrap());
    fx.set_parameter(ParameterId(24), 1.).unwrap();
    fx.process(&mut [[0.6, 0.]]);
    assert!(!fx.process_silence(256));
    let mut tail = vec![[0.; 2]; 48000 * 4];
    fx.process(&mut tail);
    assert!(tail[LATENCY - 1][0].abs() > 0.1);
    assert!(fx.process_silence(256));
}

#[test]
fn studio_band_solos_reassemble_even_at_nyquist() {
    let mut input = probe(3900);
    for (i, x) in input.iter_mut().enumerate() {
        x[1] = if i % 2 == 0 { 0.25 } else { -0.25 };
    }
    let render = |solo| {
        let mut d = drive(48000., &[(24, 1.), (5, solo), (28, 75.), (2, 53.)]);
        let mut y = input.clone();
        d.process(&mut y);
        y
    };
    let [full, low, mid, high] = [0., 1., 2., 3.].map(render);
    for i in 0..input.len() {
        for ch in 0..2 {
            let sum = low[i][ch] + mid[i][ch] + high[i][ch];
            assert!((sum - full[i][ch]).abs() < 2e-7, "sample {i} channel {ch}");
        }
    }
}

#[path = "lab_drive/warm.rs"]
mod warm;
