//! 8× oscillator decimation. Only pair independent oscillators. Each
//! accumulator keeps its original tap order and single-precision rounding.
use super::OS;
const MID: usize = 96;
const TAPS: usize = 2 * MID + 1;
const HISTORY: usize = TAPS.next_multiple_of(OS);

// First half (center included) of the normalized, symmetric decimator.
// sinc with cutoff 0.38 × output rate and a 193-point Blackman window.
#[rustfmt::skip]
const FIR: [f32; MID + 1] = [
    1.693997e-20, -2.534874e-08, 2.852419e-07, 1.476188e-06, 3.913629e-06,
    7.642117e-06, 1.228876e-05, 1.703686e-05, 2.068275e-05, 2.177813e-05,
    1.884789e-05, 1.066079e-05, -3.480901e-06, -2.347420e-05, -4.821548e-05,
    -7.551044e-05, -1.021280e-04, -1.240181e-04, -1.366952e-04, -1.357646e-04,
    -1.175496e-04, -7.975290e-05, -2.207184e-05, 5.332191e-05, 1.415254e-04,
    2.349445e-04, 3.236808e-04, 3.962794e-04, 4.408097e-04, 4.462064e-04,
    4.037528e-04, 3.085508e-04, 1.608016e-04, -3.328817e-05, -2.611440e-04,
    -5.041355e-04, -7.386357e-04, -9.378256e-04, -1.074152e-03, -1.122264e-03,
    -1.062160e-03, -8.822386e-04, -5.818775e-04, -1.732038e-04, 3.182707e-04,
    8.543736e-04, 1.386470e-03, 1.859099e-03, 2.214854e-03, 2.400145e-03,
    2.371350e-03, 2.100747e-03, 1.581573e-03, 8.315576e-04, -1.056145e-04,
    -1.161348e-03, -2.245868e-03, -3.254595e-03, -4.076821e-03, -4.606082e-03,
    -4.751369e-03, -4.448158e-03, -3.668117e-03, -2.426391e-03, -7.854630e-04,
    1.145164e-03, 3.213892e-03, 5.236586e-03, 7.010343e-03, 8.330611e-03,
    9.010397e-03, 8.899998e-03, 7.905477e-03, 6.004113e-03, 3.255117e-03,
    -1.957415e-04, -4.118556e-03, -8.209134e-03, -1.210603e-02, -1.541391e-02,
    -1.773163e-02, -1.868326e-02, -1.794933e-02, -1.529610e-02, -1.060011e-02,
    -3.865852e-03, 4.765221e-03, 1.501554e-02, 2.648244e-02, 3.865902e-02,
    5.096350e-02, 6.277515e-02, 7.347426e-02, 8.248315e-02, 8.930522e-02,
    9.355891e-02, 9.500411e-02,
];

#[derive(Clone, Copy)]
pub(super) struct Decimator {
    samples: [f32; HISTORY * 2],
    index: usize,
}
impl Default for Decimator {
    fn default() -> Self {
        Self {
            samples: [0.; HISTORY * 2],
            index: 0,
        }
    }
}
impl Decimator {
    // Integrating a step over one tick linearly interpolates its edge time.
    // Replace just that jump with cubic Lagrange interpolation on -2..=1.
    // Integrating the four weights gives three zero-sum corrections, all at
    // or before the current tick. No lookahead or extra filter delay.
    #[inline]
    pub(super) fn correct_edge(
        &mut self,
        frame: &mut [f32; OS],
        i: usize,
        u: f64,
        jump: f64,
    ) -> f64 {
        let scale = jump * u * (1. - u) / 6.;
        for (lag, gain) in [(2, 1. + u), (1, -5. - 2. * u)] {
            let correction = (scale * gain) as f32;
            if i >= lag {
                frame[i - lag] += correction;
            } else {
                // The previous frame's last two values are still in the
                // delay line. Keep both copies of the mirrored ring in sync.
                let j = (self.index + HISTORY + i - lag) % HISTORY;
                self.samples[j] += correction;
                self.samples[j + HISTORY] = self.samples[j];
            }
        }
        scale * (4. + u)
    }

    // Store an entire oversampled frame at once. The mirrored ring is a
    // multiple of the block size so writes never straddle the wrap point.
    pub(super) fn push(&mut self, frame: [f32; OS]) {
        let i = self.index;
        self.samples[i..i + OS].copy_from_slice(&frame);
        self.samples[i + HISTORY..i + HISTORY + OS].copy_from_slice(&frame);
        self.index = (i + OS) % HISTORY;
    }
    #[inline(always)]
    fn window(&self) -> &[f32] {
        let end = self.index + HISTORY;
        &self.samples[end - TAPS..end]
    }
    #[inline(always)]
    pub(super) fn decimate(&self) -> f64 {
        let s = self.window();
        let mut y = s[MID] * FIR[MID];
        // Batch the symmetric products but retain serial accumulation and its rounding.
        for j in (0..MID).step_by(8) {
            let terms: [f32; 8] =
                std::array::from_fn(|k| FIR[j + k] * (s[j + k] + s[TAPS - 1 - j - k]));
            for term in terms {
                y += term;
            }
        }
        y as f64
    }

    // Four consecutive products fit a 128-bit register. Interleave
    // independent reductions to hide the latency of each ordered sum.
    #[inline(always)]
    pub(super) fn pair(&self, other: &Self) -> [f64; 2] {
        let x = self.window();
        let y = other.window();
        let mut a = x[MID] * FIR[MID];
        let mut b = y[MID] * FIR[MID];
        for j in (0..MID).step_by(4) {
            let left = products(x, j);
            let right = products(y, j);
            for i in 0..4 {
                a += left[i];
                b += right[i];
            }
        }
        [a as f64, b as f64]
    }

    // AVX packs a second layer in the high half of each register.
    // The two SSE transposes, and the original tap order, stay independent.
    pub(super) fn layers(first: [&Self; 4], second: [&Self; 4]) -> ([f64; 4], [f64; 4]) {
        #[cfg(target_arch = "x86_64")]
        {
            if is_x86_feature_detected!("avx") {
                // SAFETY: runtime detection checks CPU and OS support for AVX.
                return unsafe { Self::eight(first, second) };
            }
            (Self::four(first), Self::four(second))
        }
        #[cfg(not(target_arch = "x86_64"))]
        (first.map(Self::decimate), second.map(Self::decimate))
    }

    #[cfg(target_arch = "x86_64")]
    #[target_feature(enable = "avx")]
    unsafe fn eight(first: [&Self; 4], second: [&Self; 4]) -> ([f64; 4], [f64; 4]) {
        use std::arch::x86_64::*;
        const {
            assert!(MID.is_multiple_of(4) && TAPS == 2 * MID + 1);
        }
        let x = first.map(Self::window);
        let y = second.map(Self::window);
        let mut low = x.map(|s| s[MID] * FIR[MID]);
        let mut high = y.map(|s| s[MID] * FIR[MID]);
        // SAFETY: Each unaligned read consumes exactly four elements.
        // The largest left and coefficient index is MID - 1, and mirrored
        // reads span MID + 1..TAPS. Each output array holds four elements.
        unsafe {
            let load = |a: *const f32, b: *const f32| {
                _mm256_insertf128_ps::<1>(_mm256_castps128_ps256(_mm_loadu_ps(a)), _mm_loadu_ps(b))
            };
            let mut sum = load(low.as_ptr(), high.as_ptr());
            for j in (0..MID).step_by(4) {
                let coeff = load(FIR.as_ptr().add(j), FIR.as_ptr().add(j));
                let tap = |i: usize| {
                    let left = load(x[i].as_ptr().add(j), y[i].as_ptr().add(j));
                    let k = TAPS - 4 - j;
                    let right = load(x[i].as_ptr().add(k), y[i].as_ptr().add(k));
                    _mm256_mul_ps(coeff, _mm256_add_ps(left, _mm256_permute_ps::<0x1b>(right)))
                };
                let [a, b, c, d] = [tap(0), tap(1), tap(2), tap(3)];
                let ab0 = _mm256_unpacklo_ps(a, b);
                let cd0 = _mm256_unpacklo_ps(c, d);
                let ab1 = _mm256_unpackhi_ps(a, b);
                let cd1 = _mm256_unpackhi_ps(c, d);
                sum = _mm256_add_ps(sum, _mm256_shuffle_ps::<0x44>(ab0, cd0));
                sum = _mm256_add_ps(sum, _mm256_shuffle_ps::<0xee>(ab0, cd0));
                sum = _mm256_add_ps(sum, _mm256_shuffle_ps::<0x44>(ab1, cd1));
                sum = _mm256_add_ps(sum, _mm256_shuffle_ps::<0xee>(ab1, cd1));
            }
            _mm_storeu_ps(low.as_mut_ptr(), _mm256_castps256_ps128(sum));
            _mm_storeu_ps(high.as_mut_ptr(), _mm256_extractf128_ps::<1>(sum));
        }
        (low.map(f64::from), high.map(f64::from))
    }

    // Transpose four voices into SIMD lanes so taps accumulate in scalar order.
    #[cfg(target_arch = "x86_64")]
    #[inline(never)]
    pub(super) fn four(windows: [&Self; 4]) -> [f64; 4] {
        use std::arch::x86_64::*;
        const {
            assert!(MID.is_multiple_of(4) && TAPS == 2 * MID + 1);
        }
        let rows = windows.map(Self::window);
        let mut y = rows.map(|s| s[MID] * FIR[MID]);
        // SAFETY: SSE is baseline on x86-64. Each window has TAPS=193
        // elements. j spans 0..=92, so the reads cover 0..=95 on the
        // left and 97..=192 on the right. y contains exactly four lanes.
        unsafe {
            let mut sum = _mm_loadu_ps(y.as_ptr());
            for j in (0..MID).step_by(4) {
                let coeff = _mm_loadu_ps(FIR.as_ptr().add(j));
                let tap = |s: &[f32]| {
                    let left = _mm_loadu_ps(s.as_ptr().add(j));
                    let right = _mm_loadu_ps(s.as_ptr().add(TAPS - 4 - j));
                    _mm_mul_ps(
                        coeff,
                        _mm_add_ps(left, _mm_shuffle_ps::<0x1b>(right, right)),
                    )
                };
                let mut a = tap(rows[0]);
                let mut b = tap(rows[1]);
                let mut c = tap(rows[2]);
                let mut d = tap(rows[3]);
                _MM_TRANSPOSE4_PS(&mut a, &mut b, &mut c, &mut d);
                sum = _mm_add_ps(sum, a);
                sum = _mm_add_ps(sum, b);
                sum = _mm_add_ps(sum, c);
                sum = _mm_add_ps(sum, d);
            }
            _mm_storeu_ps(y.as_mut_ptr(), sum);
        }
        y.map(f64::from)
    }
}

// Spell out one register to avoid a non-inlined array constructor inside the tap loop.
#[inline(always)]
fn products(s: &[f32], j: usize) -> [f32; 4] {
    let end = TAPS - 1 - j;
    [
        FIR[j] * (s[j] + s[end]),
        FIR[j + 1] * (s[j + 1] + s[end - 1]),
        FIR[j + 2] * (s[j + 2] + s[end - 2]),
        FIR[j + 3] * (s[j + 3] + s[end - 3]),
    ]
}

#[cfg(all(test, target_arch = "x86_64"))]
#[test]
fn four_windows_match_scalar_at_different_ring_offsets() {
    let mut rows = [Decimator::default(); 4];
    let mut other = rows;
    let mut state = 1u32;
    for frame in 0..200 {
        for (i, row) in rows.iter_mut().chain(other.iter_mut()).enumerate() {
            if frame >= i * 7 {
                row.push(std::array::from_fn(|_| {
                    state = state.wrapping_mul(1664525).wrapping_add(1013904223);
                    (state as i32) as f32 / i32::MAX as f32
                }));
            }
        }
        let (first, second) = Decimator::layers(rows.each_ref(), other.each_ref());
        assert_eq!(
            first.map(f64::to_bits),
            rows.each_ref().map(|r| r.decimate().to_bits())
        );
        assert_eq!(
            second.map(f64::to_bits),
            other.each_ref().map(|r| r.decimate().to_bits())
        );
        let actual = Decimator::four(rows.each_ref());
        assert_eq!(
            actual.map(f64::to_bits),
            rows.each_ref().map(|r| r.decimate().to_bits())
        );
    }
}
