//! Frozen POP909 V2 minimum model. Each attack has total mass one, including
//! chords. The field reads pitches and ticks only. Original velocities are
//! consulted after prediction to produce independent changes from the source.
use super::{Attack, PPQ, Point};
use std::f64::consts::{LN_2, PI};

// Intercept and unstandardized slopes from Pop-V2/Modelo.csv, V2 rows.
// These are the fitted melody and accompaniment models from the nine training pieces.
const MODEL: [[f64; 7]; 2] = [
    [
        109.53677652127372,
        -4.41407864949928,
        -1.4152773820142213,
        5.4823530235923945,
        -0.259153848374872,
        -3.0558501939991083,
        1.3021022819312693,
    ],
    [
        103.69819651770787,
        -18.076929940956337,
        7.383284287340789,
        -7.665920867308695,
        -11.204206241063217,
        -4.200627439693564,
        0.4675246950774852,
    ],
];

// Integral of 2^(-x²) from zero to u. Positive series for erf avoids
// cancellation. Past six time scales the omitted area is below 2e-12.
fn area(u: f64) -> f64 {
    if u >= 6. {
        return 0.5 * (PI / LN_2).sqrt();
    }
    let x = u * u * LN_2;
    let mut sum = 1.;
    let mut term = 1.;
    for n in 1..100 {
        term *= 2. * x / f64::from(2 * n + 1);
        sum += term;
        if term < sum * f64::EPSILON {
            break;
        }
    }
    u * (-x).exp() * sum
}

fn kernel(x: f64) -> f64 {
    (-x * x).exp2()
}

pub(super) fn changes(notes: &[Point], attacks: &mut [Attack], end: i64, voice: usize) {
    let weights = MODEL[voice];
    let pitch: [f64; 128] = std::array::from_fn(|i| kernel(i as f64 / 6.));
    for a in attacks.iter_mut() {
        a.change = weights[0];
    }
    for (j, tau) in [0.5, 2., 8.].into_iter().enumerate() {
        let ticks = tau * PPQ as f64;
        let radius = (ticks * 6.) as i64;
        let (mut lo, mut hi) = (0, 0);
        for k in 0..attacks.len() {
            let a = &attacks[k];
            while a.tick - attacks[lo].tick > radius {
                lo += 1;
            }
            while hi < attacks.len() && attacks[hi].tick - a.tick <= radius {
                hi += 1;
            }
            let left = a.tick as f64 / ticks;
            let right = (end - a.tick) as f64 / ticks;
            let z = tau * (area(left) + area(right));
            let dz = tau * (kernel(left) - kernel(right));
            let mut value = 0.;
            for &index in &a.indices {
                let p = notes[index].pitch;
                let (mut n, mut slope) = (0., 0.);
                for b in &attacks[lo..hi] {
                    let d = (b.tick - a.tick) as f64 / ticks;
                    let affinity = b
                        .indices
                        .iter()
                        .map(|&i| pitch[p.abs_diff(notes[i].pitch) as usize])
                        .sum::<f64>()
                        / b.indices.len() as f64;
                    let weight = kernel(d) * affinity;
                    n += weight;
                    slope += d * weight;
                }
                let level = (n / z).ln_1p();
                let direction = (2. * LN_2 * slope * z - n * dz) / (z * (z + n));
                value += weights[1 + j] * level + weights[4 + j] * direction;
            }
            attacks[k].change += value / a.indices.len() as f64;
        }
    }
    for a in attacks {
        let original = a
            .indices
            .iter()
            .map(|&i| f64::from(notes[i].velocity))
            .sum::<f64>()
            / a.indices.len() as f64;
        a.change -= original;
    }
}
