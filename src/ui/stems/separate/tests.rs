use super::*;

#[test]
fn stereo_stft_preserves_first_last_and_independent_channels() {
    let mut fft = Spectrum::new();
    for length in [13_405, SEGMENT / 2 + 1, SEGMENT] {
        let mut x = vec![[0.; 2]; length];
        for (i, v) in x.iter_mut().enumerate() {
            *v = [(i as f32 * 0.037).sin(), (i as f32 * 0.021).cos()];
        }
        x[0] = [-0.8, 0.96];
        x[length - 1] = [0.76, -0.42];
        let spectrum = fft.analyze(&x, 0., 1.).unwrap();
        let view = spectrum.try_as_plain_ram().unwrap();
        let actual = fft.synthesize(view.as_slice().unwrap(), length).unwrap();
        assert_eq!(actual.len(), length);
        let delta = actual
            .iter()
            .flatten()
            .zip(x.iter().flatten())
            .map(|(a, b)| (a - b).abs())
            .fold(0., f32::max);
        assert!(delta < 2e-6, "peak error at length {length}: {delta}");
    }
}

#[test]
fn longer_than_a_window_has_no_gap_or_gain_jump_at_the_join() {
    let x = vec![[0.25, -0.11]; SEGMENT + STEP + 1];
    let mut y = vec![[0.; 2]; x.len()];
    for i in 0..chunk_count(x.len()) {
        let start = i * STEP;
        let end = (start + SEGMENT).min(x.len());
        blend(&mut y[start..end], &x[start..end], 0.5, i != 0);
    }
    assert!(y.iter().all(|s| *s == [0.125, -0.055]));
}

#[test]
fn phase_inverted_stereo_is_not_mistaken_for_silence() {
    let (mean, gain) = level(&[[0.6, -0.6], [-0.6, 0.6]]);
    assert_eq!(mean, 0.);
    assert!(gain > 0.5 && gain < 1.);
}

#[test]
fn invalid_inputs_and_cancellation_do_not_need_a_model() {
    assert_eq!(
        separate(&[[0.1; 2]; 3], RATE, |_| false).unwrap_err(),
        CANCELLED
    );
    for (x, rate) in [
        ([[0.; 2]; 2], RATE),
        ([[f32::NAN; 2]; 2], RATE),
        ([[0.3; 2]; 2], 0),
    ] {
        let e = separate(&x, rate, |_| true).unwrap_err();
        assert!(!e.contains("Install SCNet"));
    }
}

#[test]
fn rejects_truncated_weights_before_loading_the_graph() {
    let result = checked_model(std::path::Path::new(file!()));
    assert!(result.unwrap_err().contains("verification failed"));
}

#[test]
#[ignore = "requires the verified SCNet INT8 weights"]
fn scnet_recovers_a_clean_bass_tone_and_can_cancel_inside_inference() {
    check_model().unwrap();
    let data: Vec<_> = (0..RATE * 3)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            let bass = 0.12 * (std::f32::consts::TAU * 55. * t).sin() * (-3. * (t % 0.5)).exp();
            [bass; 2]
        })
        .collect();
    let mut last = -1.;
    let stems = separate(&data, RATE, |progress| {
        assert!((last..=1.).contains(&progress));
        last = progress;
        true
    })
    .unwrap();
    assert_eq!(last, 1.);
    assert!(stems.iter().all(|s| s.len() == data.len()));
    let power = |x: &[Stereo]| x.iter().flatten().map(|v| v * v).sum::<f32>();
    assert!(power(&stems[1]) > power(&data) * 0.5);
    assert_eq!(separate(&data, RATE, |p| p < 0.10).unwrap_err(), CANCELLED);
}
