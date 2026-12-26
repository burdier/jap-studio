//! Polyphase 47-tap Blackman-windowed half-band at twice the host rate.
//! Odd taps vanish except the 0.5 center tap. Normalize both phases to
//! preserve DC while interpolating and integrate before decimation.
const COEFF: [f64; 12] = [
    3.841264049033805e-19,
    0.0002090215092471434,
    -0.0009916395654791627,
    0.00274361816158117,
    -0.006104487402283376,
    0.01199274168162807,
    -0.02169529227650923,
    0.03716337786599823,
    -0.06198424340793719,
    0.1049321556292261,
    -0.1980340359614349,
    0.6317687837659631,
];
// A write to both halves keeps the 24-tap window contiguous across wraps.
// Only the delayed center sample is needed for the other phase.
#[derive(Clone, Copy, PartialEq)]
struct Phase {
    samples: [f64; 48],
    head: usize,
}
impl Default for Phase {
    fn default() -> Self {
        Self {
            samples: [0.; 48],
            head: 0,
        }
    }
}
impl Phase {
    #[inline]
    fn push(&mut self, x: f64) -> &[f64] {
        self.head = if self.head == 0 { 23 } else { self.head - 1 };
        let i = self.head;
        self.samples[i] = x;
        self.samples[i + 24] = x;
        &self.samples[i..i + 24]
    }
}

// Symmetric products are independent. Keep the reduction in index order
// to preserve every rounding step, including the sign of zero.
#[inline]
fn interpolate(s: &[f64]) -> f64 {
    #[cfg(target_arch = "x86_64")]
    {
        use std::arch::x86_64::*;
        let mut y = -0.0;
        // SAFETY: SSE2 is part of the x86-64 baseline. Set the lanes from
        // checked Rust indices; no alignment or aliasing assumptions.
        unsafe {
            for i in (0..12).step_by(2) {
                let a = _mm_setr_pd(s[i], s[i + 1]);
                let b = _mm_setr_pd(s[23 - i], s[22 - i]);
                let c = _mm_setr_pd(COEFF[i], COEFF[i + 1]);
                let pair = _mm_mul_pd(c, _mm_add_pd(a, b));
                y += _mm_cvtsd_f64(pair);
                y += _mm_cvtsd_f64(_mm_unpackhi_pd(pair, pair));
            }
        }
        y
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        scalar(s)
    }
}

#[cfg(any(test, not(target_arch = "x86_64")))]
fn scalar(s: &[f64]) -> f64 {
    COEFF
        .iter()
        .enumerate()
        .map(|(i, c)| c * (s[i] + s[23 - i]))
        .sum()
}
#[derive(Default, Clone, Copy, PartialEq)]
pub(crate) struct Pair {
    input: Phase,
    even: [f64; 12],
    odd: Phase,
    cursor: usize,
}
impl Pair {
    // Coefficients are constant over a host frame, but the second step
    // consumes the state left by the first one.
    #[inline]
    pub(super) fn process(
        &mut self,
        x: f64,
        doubled: bool,
        mut filter: impl FnMut(f64) -> f64,
    ) -> f64 {
        if !doubled {
            return filter(x);
        }
        let [a, b] = self.up(x);
        self.down(filter(a), filter(b))
    }
    #[inline]
    pub(crate) fn up(&mut self, x: f64) -> [f64; 2] {
        let s = self.input.push(x);
        [interpolate(s), s[11]]
    }
    #[inline]
    pub(crate) fn down(&mut self, even: f64, odd: f64) -> f64 {
        self.even[self.cursor] = even;
        self.cursor = if self.cursor == 11 {
            0
        } else {
            self.cursor + 1
        };
        0.5 * (self.even[self.cursor] + interpolate(self.odd.push(odd)))
    }
}

// Unity through Pair has a group delay of 22.5 host samples. Both
// branches reduce to the same interpolator followed by an 11-sample
// delay. Match it exactly when only one parallel VCF runs at 2×.
#[derive(Clone, Copy, Default)]
pub(super) struct Unity {
    phase: Phase,
    delay: [f64; 11],
    head: usize,
}
impl Unity {
    pub(super) fn tick(&mut self, input: f32) -> f32 {
        let y = interpolate(self.phase.push(input as f64));
        let output = std::mem::replace(&mut self.delay[self.head], y);
        self.head = (self.head + 1) % self.delay.len();
        output as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parallel_compensation_tracks_both_phases_exactly() {
        let mut pair = Pair::default();
        let mut unity = Unity::default();
        for i in 0..4096 {
            let x = if i == 0 {
                1.
            } else if i < 80 {
                0.
            } else {
                (i as f32 * 0.713).sin()
            };
            let expected = pair.process(x as f64, true, |x| x) as f32;
            assert_eq!(unity.tick(x).to_bits(), expected.to_bits(), "sample {i}");
        }
    }
    #[test]
    fn simd_and_circular_delays_match_scalar_shift_registers() {
        let mut pair = Pair::default();
        let mut input = [0.; 24];
        let mut odd = [0.; 24];
        let mut even = [0.; 12];
        let mut seed = 157_u32;
        for i in 0..4096 {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let x = if i < 60 {
                0.
            } else {
                seed as f64 / u32::MAX as f64 - 0.5
            };
            input.rotate_right(1);
            input[0] = x;
            let [a, b] = pair.up(x);
            assert_eq!(a.to_bits(), scalar(&input).to_bits());
            assert_eq!(b.to_bits(), input[11].to_bits());
            even.rotate_right(1);
            odd.rotate_right(1);
            even[0] = a.tanh();
            odd[0] = b.tanh();
            let expected = 0.5 * (even[11] + scalar(&odd));
            assert_eq!(pair.down(even[0], odd[0]).to_bits(), expected.to_bits());
        }
    }

    #[test]
    fn lab440_double_rate_suppresses_folded_third_harmonic() {
        // A saturated 0.21 Fs sine has a 0.63 Fs third harmonic, which
        // aliases to 0.37 Fs at host rate. Ignore FIR startup.
        fn bin(hq: bool, hz: f64) -> f64 {
            let mut h = Pair::default();
            let mut iq = (0., 0.);
            for i in 0..4100 {
                let t = std::f64::consts::TAU * i as f64;
                let x = (t * 0.21).sin() * 2.;
                let y = if hq {
                    let [a, b] = h.up(x);
                    h.down(a.tanh(), b.tanh())
                } else {
                    x.tanh()
                };
                if i >= 100 {
                    iq.0 += y * (t * hz).cos();
                    iq.1 += y * (t * hz).sin();
                }
            }
            iq.0.hypot(iq.1)
        }
        assert!(bin(true, 0.37) < bin(false, 0.37) * 0.02);
        assert!((bin(true, 0.21) / bin(false, 0.21) - 1.).abs() < 0.002);
    }
}
