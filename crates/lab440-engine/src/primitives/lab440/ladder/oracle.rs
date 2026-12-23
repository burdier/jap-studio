//! Differential test against the independent four-voice Newton solver.
//! Compare every capacitor, since a hidden state error can surface much later.
use super::{Bias, Ladder, quad};

#[test]
fn scalar_ladder_matches_quad_through_bias_steps_and_saturation() {
    super::prepare_ladder();
    let mut seed = 0x3b5d_8a47_u32;
    let mut noise = || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        f64::from(seed) / f64::from(u32::MAX)
    };
    for rate in [8000., 44100., 48000., 96000., 192000.] {
        let mut scalar = [Ladder::default(); 4];
        let mut reference = scalar;
        for frame in 0..4096 {
            // Quad voices share a physical temperature, but each has its own
            // cutoff, resonance, drive, capacitor and convergence history.
            let temp = match frame % 127 {
                0 => -40.,
                1 => 125.,
                2..=63 => 25.,
                _ => 5. + 50. * noise(),
            };
            let bias = [
                Bias::new(233., 0.14, rate, 0.68, 10., temp),
                Bias::new(0.45 * rate, 1., rate, 1., 0.1, temp),
                Bias::new(
                    20000. * noise(),
                    noise(),
                    rate,
                    noise(),
                    5. + 10. * noise(),
                    temp,
                ),
                Bias::new(
                    if frame % 2 == 0 { 0. } else { 20. },
                    0.,
                    rate,
                    0.,
                    1000.,
                    temp,
                ),
            ];
            let mut input = [
                [
                    0.23 * (std::f64::consts::TAU * 55. * frame as f64 / rate).sin(),
                    if frame % 2 == 0 { 4. } else { -4. },
                    8. * noise() - 4.,
                    [0., -0., 1e-280, -1e-8, 1e-8, 0.23, 0.][frame % 7],
                ],
                [0.; 4],
            ];
            if frame >= 3584 {
                input[0] = [0.; 4];
            }
            let dry = input[0];
            quad::run(reference.each_mut(), &mut input, bias, false);
            for lane in 0..4 {
                let output = scalar[lane].process(dry[lane], bias[lane]);
                assert!(output.is_finite());
                let state = |v: &Ladder, y: f64| {
                    (
                        y.to_bits(),
                        v.voltage.map(f64::to_bits),
                        v.history.map(f64::to_bits),
                    )
                };
                assert_eq!(
                    state(&scalar[lane], output),
                    state(&reference[lane], input[0][lane]),
                    "rate {rate}, frame {frame}, lane {lane}"
                );
            }
        }
    }
}
