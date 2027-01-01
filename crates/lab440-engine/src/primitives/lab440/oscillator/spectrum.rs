//! Coherent tones separate aliased energy from the intended RC harmonics.
use super::{LabPatch, Oscillator, TAU};

fn residual_db(rate: f64, bin: usize, shape: f32, saw: f32) -> (f64, f64) {
    const N: usize = 4096;
    let patch = LabPatch {
        shape,
        saw,
        ..LabPatch::default()
    };
    let mut osc = Oscillator::default();
    let hz = rate * bin as f64 / N as f64;
    osc.start(
        69. + 12. * (hz / 440.).log2(),
        rate,
        &patch,
        0.,
        [shape, 1.],
        0.163,
    );
    // Compensate the physical oscillator's tuning offset with its clock.
    // A whole number of periods fits the window even with unequal strokes.
    let pitch = hz * osc.period;
    for _ in 0..rate as usize / 2 {
        osc.oscillator(0., saw, pitch);
    }
    let samples: [f64; N] = std::array::from_fn(|_| osc.oscillator(0., saw, pitch));
    let power = samples.iter().map(|x| x * x).sum::<f64>() / N as f64;
    let mut residual = power;
    let mut fundamental = 0.;
    for k in (bin..N / 2).step_by(bin) {
        let mut re = 0.;
        let mut im = 0.;
        for (i, x) in samples.iter().enumerate() {
            let (sin, cos) = (TAU * (i * k) as f64 / N as f64).sin_cos();
            re += x * cos;
            im += x * sin;
        }
        let energy = 2. * (re * re + im * im) / (N * N) as f64;
        residual -= energy;
        if k == bin {
            fundamental = energy;
        }
    }
    (
        10. * (residual.max(1e-18) / fundamental).log10(),
        fundamental,
    )
}

#[test]
fn pulse_and_saw_reject_foldback_at_high_pitches() {
    for rate in [44_100., 48_000., 96_000.] {
        for bin in [375, 743] {
            for (shape, saw) in [(-0.47, 0.), (0.32, 1.)] {
                let (residual, fundamental) = residual_db(rate, bin, shape, saw);
                assert!((0.025..0.045).contains(&fundamental));
                assert!(
                    residual < -80.,
                    "{rate} Hz, bin {bin}, saw {saw}: {residual} dBc"
                );
            }
        }
    }
}
