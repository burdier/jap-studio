//! Regressions for the third sound revision of Hay's colour and imaging tools.
use elevate::{
    ParameterId, Primitive, ProcessSpec, StereoFrame,
    primitives::{
        erosion::{self, Erosion},
        multiband_filter::{self as mb, MultibandFilter},
        saturator::{self, Saturator},
        shaper::{self, Shaper},
        utility_pro::{self, UtilityPro},
    },
};

fn setup(fx: &mut impl Primitive, params: &[(ParameterId, f32)]) {
    fx.set_v2(true);
    fx.set_v3(true);
    for &(p, v) in params {
        fx.set_parameter(p, v).unwrap();
    }
    fx.reset();
}

fn tone(rate: f64, hz: f64) -> Vec<StereoFrame> {
    (0..(rate * 0.2) as usize)
        .map(|i| {
            let x = (std::f64::consts::TAU * hz * i as f64 / rate).sin() as f32;
            [x * 0.1, 0.]
        })
        .collect()
}

fn power(frames: &[StereoFrame], ch: usize) -> f64 {
    frames[frames.len() / 2..]
        .iter()
        .map(|f| f64::from(f[ch]).powi(2))
        .sum()
}

#[test]
fn bass_mono_keeps_a_panned_source_on_the_correct_side_at_crossover() {
    for rate in [44_100., 48_000., 96_000., 192_000.] {
        let mut fx = UtilityPro::new(ProcessSpec::new(rate).unwrap());
        setup(
            &mut fx,
            &[
                (utility_pro::BASS_MONO, 1.),
                (utility_pro::BASS_FREQ, 120.),
                (utility_pro::DC_FILTER, 0.),
            ],
        );
        let mut frames = tone(rate, 120.);
        let original = power(&frames, 0);
        fx.process(&mut frames);
        // At the crossover, Mid is unity and Side is 1/2 with matching phase.
        assert!((power(&frames, 0) / original - 0.75_f64.powi(2)).abs() < 0.004);
        assert!((power(&frames, 1) / original - 0.25_f64.powi(2)).abs() < 0.004);
    }
}

#[test]
fn erosion_does_not_introduce_a_fixed_comb_near_zero_amount() {
    let mut fx = Erosion::new(ProcessSpec::new(48_000.).unwrap());
    for amount in [0., 1., 5., 10.] {
        for mix in [50., 100.] {
            setup(&mut fx, &[(erosion::AMOUNT, amount), (erosion::MIX, mix)]);
            let input = tone(48_000., 250.);
            let mut frames = input.clone();
            fx.process(&mut frames);
            if amount == 0. {
                assert_eq!(frames, input);
            } else {
                assert!((power(&frames, 0) / power(&input, 0) - 1.).abs() < 0.002);
            }
        }
    }
}

#[test]
fn oversampled_hard_clip_preserves_the_linear_path_and_reports_no_drive() {
    for rate in [44_100., 48_000., 96_000., 192_000.] {
        let mut fx = Saturator::new(ProcessSpec::new(rate).unwrap());
        setup(
            &mut fx,
            &[
                (saturator::MODE, f32::from(saturator::MODE_HARD_CLIP)),
                (saturator::DRIVE, 0.),
                (saturator::MIX, 50.),
                (saturator::OVERSAMPLE, 1.),
            ],
        );
        let mut frames = tone(rate, 12_000.);
        let original = power(&frames, 0);
        fx.process(&mut frames);
        assert!((power(&frames, 0) / original - 1.).abs() < 0.002);
        assert_eq!(fx.gain_reduction_db(), 0.);
    }
}

#[test]
fn multiband_small_mix_preserves_external_parallel_and_unity_sum() {
    let mut fx = MultibandFilter::new(ProcessSpec::new(48_000.).unwrap());
    for hz in [184., 200., 2400., 2600.] {
        let input = tone(48_000., hz);
        setup(&mut fx, &[(mb::LOW_GAIN, 0.5), (mb::MIX, 1.)]);
        let mut frames = input.clone();
        fx.process(&mut frames);
        for (x, y) in input.iter().zip(&frames) {
            assert!((x[0] - y[0]).abs() < 0.0001);
        }
        setup(&mut fx, &[(mb::LOW_GAIN, 0.), (mb::MIX, 75.)]);
        frames.clone_from(&input);
        fx.process(&mut frames);
        assert!(
            input
                .iter()
                .zip(&frames)
                .all(|(x, y)| (x[0] - y[0]).abs() < 1e-8)
        );
    }
}

#[test]
fn shaper_meter_follows_mix_and_the_actual_low_band() {
    let mut fx = Shaper::new(ProcessSpec::new(48_000.).unwrap());
    for (mix, split, expected) in [
        (0., 20., 0.),
        (50., 20., 4.437),
        (100., 20., 13.979),
        (100., 100., 0.),
        (0., 100., 0.),
    ] {
        setup(
            &mut fx,
            &[
                (shaper::SHAPE, f32::from(shaper::SHAPE_DEEP)),
                (shaper::MIX, mix),
                (shaper::DEPTH, 80.),
                (shaper::SPLIT_HZ, split),
            ],
        );
        let mut frames = tone(48_000., 6000.);
        // Within the first 90 ms flat portion of the Deep envelope, after smoothing.
        fx.process(&mut frames[..2400]);
        fx.process(&mut frames[2400..3600]);
        let gr = fx.gain_reduction_db();
        assert!(
            (gr - expected).abs() < 0.03,
            "mix {mix} split {split} GR {gr}"
        );
    }
}

#[test]
fn multiband_curve_matches_processed_impulse_through_both_crossovers() {
    let mut fx = MultibandFilter::new(ProcessSpec::new(48_000.).unwrap());
    setup(
        &mut fx,
        &[
            (mb::LOW_GAIN, 6.),
            (mb::MID_GAIN, -3.),
            (mb::HIGH_GAIN, 4.),
            (mb::MID_MODE, mb::MODE_HP as f32),
            (mb::MID_CUTOFF, 500.),
            (mb::MID_Q, 0.8),
            (mb::MIX, 60.),
        ],
    );
    let curve = MultibandFilter::response_for_sound(
        48_000.,
        200.,
        2400.,
        mb::SOLO_ALL,
        [mb::MODE_THRU, mb::MODE_HP, mb::MODE_THRU],
        [100., 500., 4000.],
        [0.7, 0.8, 0.7],
        [6., -3., 4.],
        60.,
        true,
        true,
    );
    let mut impulse = vec![[0.; 2]; 4096];
    impulse[0][0] = 1.;
    fx.process(&mut impulse);
    for &(x, db) in curve.total.iter().step_by(4) {
        let hz = 20. * 1000_f64.powf(f64::from(x));
        let (mut real, mut imag) = (0., 0.);
        for (i, frame) in impulse.iter().enumerate() {
            let (si, co) = (std::f64::consts::TAU * hz * i as f64 / 48_000.).sin_cos();
            real += co * f64::from(frame[0]);
            imag -= si * f64::from(frame[0]);
        }
        let measured = 20. * real.hypot(imag).log10();
        assert!(
            (measured - f64::from(db)).abs() < 0.01,
            "{hz} Hz: {db} vs {measured}"
        );
    }
}

#[test]
fn oversampled_distortion_does_not_restore_the_unclipped_hf_peak() {
    for mode in [saturator::MODE_HARD_CLIP, saturator::MODE_WAVEFOLD] {
        let mut fx = Saturator::new(ProcessSpec::new(48_000.).unwrap());
        setup(
            &mut fx,
            &[
                (saturator::MODE, f32::from(mode)),
                (saturator::DRIVE, 12.),
                (saturator::OVERSAMPLE, 1.),
            ],
        );
        let mut frames = tone(48_000., 10_000.);
        for frame in &mut frames {
            frame[0] *= 10.;
        }
        fx.process(&mut frames);
        let peak = frames.iter().map(|f| f[0].abs()).fold(0., f32::max);
        assert!(peak < 0.85, "mode {mode}, peak {peak}");
    }
}
