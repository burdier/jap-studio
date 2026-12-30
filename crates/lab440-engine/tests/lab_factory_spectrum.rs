//! Check timbre independently of the output knob. Compare a 40 ms Hann
//! window at the strike with one that starts after the initial filter sweep.
use lab440_engine::{audio::synth::NativeSynthEngine, devices::lab440 as lab};
use std::f64::consts::TAU;

const N: usize = 1920;

fn relative_band(program: usize, note: u8, start_ms: usize, low: usize, high: usize) -> f64 {
    let mut synth = NativeSynthEngine::new(lab::preset(program), 48_000);
    synth.midi(0x90, note, 100);
    let mut frame = [[0.; N]; 2];
    for i in 0..start_ms + 40 {
        let mut left = [0.; 48];
        let mut right = left;
        synth.render(&mut left, &mut right);
        if i >= start_ms {
            let start = (i - start_ms) * 48;
            for (out, samples) in frame.iter_mut().zip([left, right]) {
                out[start..start + 48].copy_from_slice(&samples);
            }
        }
    }
    let mut total = 0.;
    let mut band = 0.;
    for channel in frame {
        let samples: [f64; N] = std::array::from_fn(|i| {
            let hann = 0.5 - 0.5 * (TAU * i as f64 / (N - 1) as f64).cos();
            f64::from(channel[i]) * hann
        });
        total += samples.iter().map(|x| x * x).sum::<f64>();
        // 25 Hz bins. Goertzel evaluates only the requested band.
        for k in low / 25..high / 25 {
            let c = 2. * (TAU * k as f64 / N as f64).cos();
            let (mut a, mut b) = (0., 0.);
            for &x in &samples {
                (a, b) = (x + c * a - b, a);
            }
            band += a * a + b * b - c * a * b;
        }
    }
    10. * (2. * band / (N as f64 * total)).log10()
}

#[test]
fn bass_attacks_translate_to_small_speakers_while_subs_stay_round() {
    for program in [31, 32, 36, 38, 39, 41, 42, 47, 49] {
        let body = relative_band(program, 36, 10, 500, 2000);
        assert!(
            (-28.0..-10.0).contains(&body),
            "{} {body} dB",
            lab::NAMES[program]
        );
    }
    for program in [33, 37] {
        let body = relative_band(program, 36, 300, 500, 2000);
        assert!(body < -55., "{} {body} dB", lab::NAMES[program]);
    }
}

#[test]
fn factory_keys_plucks_and_leads_keep_their_upper_partials() {
    for program in [15, 16, 43, 48] {
        let body = relative_band(program, 60, 300, 500, 2000);
        assert!(body > -9., "{} {body} dB", lab::NAMES[program]);
    }
    for program in [27, 28, 30, 44] {
        let strike = relative_band(program, 60, 10, 3000, 6000);
        assert!(
            (-23.0..-10.0).contains(&strike),
            "{} {strike} dB",
            lab::NAMES[program]
        );
    }
    for program in [21, 22, 24, 45] {
        let sustained = relative_band(program, 60, 300, 3000, 6000);
        assert!(sustained > -31., "{} {sustained} dB", lab::NAMES[program]);
    }
}
