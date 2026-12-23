use std::arch::x86_64::*;
use std::sync::atomic::{AtomicBool, Ordering};

static WIDE: AtomicBool = AtomicBool::new(false);
static ENABLED: AtomicBool = AtomicBool::new(false);

pub(super) fn prepare() {
    unsafe extern "C" {
        fn gnu_get_libc_version() -> *const std::ffi::c_char;
    }
    // Only match a libm with correctly rounded binary64 tanh. Older glibc
    // releases can differ by one ulp, which matters inside a feedback loop.
    // SAFETY: glibc returns a permanent NUL-terminated string.
    let version = unsafe { std::ffi::CStr::from_ptr(gnu_get_libc_version()) };
    WIDE.store(
        is_x86_feature_detected!("avx2") && is_x86_feature_detected!("fma"),
        Ordering::Relaxed,
    );
    ENABLED.store(version.to_bytes() == b"2.44", Ordering::Relaxed);
}

#[inline]
#[allow(deprecated)]
pub(super) fn enabled() -> bool {
    // SAFETY: x86-64 has SSE2. The cell index conversion requires nearest-even.
    ENABLED.load(Ordering::Relaxed) && unsafe { _mm_getcsr() } & 0x6000 == 0
}

#[inline]
pub(super) fn wide() -> bool {
    WIDE.load(Ordering::Relaxed) && enabled()
}

#[inline]
pub(super) fn evaluate(u: [f64; 4]) -> [f64; 4] {
    if wide() {
        // SAFETY: wide() checks AVX2, FMA, libm and the rounding mode.
        return unsafe { super::avx::compute(u) };
    }
    if enabled() {
        // SAFETY: the process and rounding mode match the table assumptions.
        unsafe { compute(u) }
    } else {
        u.map(f64::tanh)
    }
}

// Compile-time tanh(k/4096), 0 <= k <= 4096, as a high part plus residual.
// Q92 arithmetic: evaluate exp(k/2048) through degree 44, then divide
// (exp - 1)/(exp + 1) one bit at a time. Truncation and the exponential
// tail together contribute less than 2^-85. No audio-thread initialization.
const N: usize = 4097;
#[allow(long_running_const_eval)]
pub(super) static TABLE: [[f64; 2]; N] = {
    let mut table = [[0.; 2]; N];
    let mut k = 0;
    const ONE: i128 = 1 << 92;
    while k < N {
        let mut e = ONE;
        let mut n = 44;
        while n > 0 {
            e = ONE + e * k as i128 / (2048 * n);
            n -= 1;
        }
        let mut rem = e - ONE;
        let mut t = 0i128;
        let mut bit = ONE;
        while bit > 1 {
            bit >>= 1;
            rem *= 2;
            if rem >= e + ONE {
                rem -= e + ONE;
                t |= bit;
            }
        }
        let rounded = t as f64;
        table[k][0] = rounded / ONE as f64;
        table[k][1] = (t - rounded as i128) as f64 / ONE as f64;
        k += 1;
    }
    table
};
// The caller checks enabled() once per group of Newton steps. Mixed lanes
// are independent and a difficult input only pays libm for that lane.
#[inline(always)]
pub(super) fn duo(x: __m128d) -> __m128d {
    // SAFETY: SSE2 is baseline on x86-64. This ordered range test excludes
    // NaNs and infinity before the two table lookups. Each cell contains
    // exactly two f64 values. Out-of-range lanes use the scalar path.
    unsafe {
        let splat = _mm_set1_pd;
        let sign = _mm_and_pd(x, splat(-0.0));
        let a = _mm_andnot_pd(splat(-0.0), x);
        // Near zero a fixed cell size makes the general interval wider
        // than one ulp. Instead bound the correction to x, of order x³.
        // For |x| <= 1/32 the alternating tail after degree 11 is at most
        // (21844/6081075) |x|^13 < 4e-18 |x|³. The sum of absolute terms
        // in the correction polynomial is < .334 |x|³. Each term passes
        // through <= 20 roundings (count repeated uses of q and r, the
        // coefficient, cube and endpoint addition). With u=2^-53 their
        // total error is bounded by .334 * 20u/(1-20u) < 8e-16 times
        // |x|³. A 2e-15 margin also covers rounding the radius itself.
        // If the endpoints do not agree, use the native result.
        if _mm_movemask_pd(_mm_cmple_pd(a, splat(1. / 32.))) == 3 {
            // The bound above needs normal intermediates. For |x| < 2^-28,
            // |x-tanh(x)| <= |x|³/3 < 2^-54 |x|, below half a spacing
            // even at binade edges. Copy those input bits directly, also
            // preserving signed zeros and subnormals with DAZ/FTZ enabled.
            let tiny = _mm_cmplt_pd(a, splat(1. / 268435456.));
            let q = _mm_mul_pd(x, x);
            let r = _mm_mul_pd(q, q);
            let a = _mm_add_pd(splat(-1. / 3.), _mm_mul_pd(q, splat(2. / 15.)));
            let b = _mm_add_pd(splat(-17. / 315.), _mm_mul_pd(q, splat(62. / 2835.)));
            let poly = _mm_add_pd(
                a,
                _mm_mul_pd(r, _mm_add_pd(b, _mm_mul_pd(r, splat(-1382. / 155925.)))),
            );
            let cube = _mm_mul_pd(q, x);
            let corr = _mm_mul_pd(cube, poly);
            let radius = _mm_mul_pd(_mm_andnot_pd(splat(-0.), cube), splat(2.0e-15));
            let upper = _mm_add_pd(x, _mm_add_pd(corr, radius));
            let lower = _mm_add_pd(x, _mm_sub_pd(corr, radius));
            let bad = _mm_movemask_pd(_mm_cmpneq_pd(upper, lower));
            let result = _mm_or_pd(_mm_and_pd(tiny, x), _mm_andnot_pd(tiny, upper));
            return if bad == 0 {
                result
            } else {
                scalar(x, result, bad)
            };
        }
        if _mm_movemask_pd(_mm_cmple_pd(a, splat(1.))) != 3 {
            return scalar(x, x, 3);
        }
        let i = _mm_cvtpd_epi32(_mm_mul_pd(a, splat(4096.)));
        let k = _mm_cvtepi32_pd(i);
        let h = _mm_sub_pd(a, _mm_mul_pd(k, splat(1. / 4096.)));
        let ix = _mm_cvtsi128_si32(i) as usize;
        let iy = _mm_cvtsi128_si32(_mm_srli_si128::<4>(i)) as usize;
        let first = _mm_loadu_pd(TABLE.get_unchecked(ix).as_ptr());
        let second = _mm_loadu_pd(TABLE.get_unchecked(iy).as_ptr());
        let y = _mm_unpacklo_pd(first, second);
        let low = _mm_unpackhi_pd(first, second);

        // tanh(k/4096 + h) = y + tanh(h) (1-y²) / (1+y tanh(h)).
        // Keep the table residual until the last sum. For |h| <= 2^-13,
        // the first omitted term has magnitude below 3e-29.
        let square = _mm_mul_pd(h, h);
        let p = _mm_add_pd(_mm_mul_pd(square, splat(2. / 15.)), splat(-1. / 3.));
        let z = _mm_add_pd(h, _mm_mul_pd(_mm_mul_pd(h, square), p));
        let numerator = _mm_mul_pd(z, _mm_sub_pd(splat(1.), _mm_mul_pd(y, y)));
        let denominator = _mm_add_pd(splat(1.), _mm_mul_pd(z, y));
        let d = _mm_add_pd(low, _mm_div_pd(numerator, denominator));

        // Include roundoff from separate multiply/add instructions, the
        // table residual, and the interval endpoints. Hand ambiguous
        // results to libm instead of accepting an adjacent double.
        let error = _mm_add_pd(
            _mm_mul_pd(_mm_andnot_pd(splat(-0.), h), splat(2.0e-15)),
            splat(1e-24),
        );
        let upper = _mm_add_pd(y, _mm_add_pd(d, error));
        let lower = _mm_add_pd(y, _mm_sub_pd(d, error));
        let bad = _mm_movemask_pd(_mm_cmpneq_pd(upper, lower));
        let result = _mm_xor_pd(upper, sign);
        if bad == 0 {
            result
        } else {
            scalar(x, result, bad)
        }
    }
}

#[cold]
#[inline(never)]
fn scalar(x: __m128d, mut result: __m128d, bad: i32) -> __m128d {
    // SAFETY: both vectors consist of exactly two doubles.
    unsafe {
        if bad & 1 != 0 {
            result = _mm_move_sd(result, _mm_set_sd(_mm_cvtsd_f64(x).tanh()));
        }
        if bad & 2 != 0 {
            let hi = _mm_cvtsd_f64(_mm_unpackhi_pd(x, x)).tanh();
            result = _mm_unpacklo_pd(result, _mm_set_sd(hi));
        }
        result
    }
}

#[inline(always)]
pub(super) unsafe fn compute(u: [f64; 4]) -> [f64; 4] {
    let mut out = [0.; 4];
    // SAFETY: the two loads and stores cover the four elements exactly.
    unsafe {
        let a = duo(_mm_loadu_pd(u.as_ptr()));
        let b = duo(_mm_loadu_pd(u.as_ptr().add(2)));
        _mm_storeu_pd(out.as_mut_ptr(), a);
        _mm_storeu_pd(out.as_mut_ptr().add(2), b);
    }
    out
}

#[test]
fn pairs_match_libm_at_cells_midpoints_and_extremes() {
    prepare();
    let check = |u: [f64; 4]| {
        if enabled() {
            // SAFETY: exercise the pair fallback even on AVX2 machines.
            assert_eq!(
                unsafe { compute(u) }.map(f64::to_bits),
                u.map(f64::tanh).map(f64::to_bits)
            );
        }
        assert_eq!(
            evaluate(u).map(f64::to_bits),
            u.map(f64::tanh).map(f64::to_bits),
            "{u:?}"
        );
    };
    check([0., -0., f64::MIN_POSITIVE, -f64::from_bits(1)]);
    check([1., -1., f64::INFINITY, f64::NEG_INFINITY]);
    let tiny = 1.0_f64 / 268435456.;
    check([tiny.next_down(), tiny, tiny.next_up(), -tiny]);
    check([f64::from_bits(1), -f64::MIN_POSITIVE, -0., 1. / 32.]);
    assert!(evaluate([f64::NAN, 0., 0., 0.])[0].is_nan());
    for i in 0..=8192 {
        let x = f64::from(i) / 8192.;
        check([x.next_down(), x, x.next_up(), -x]);
    }
    // Probe the quiet branch at both sides of its threshold.
    for i in 0..=4096 {
        let x = f64::from(i) / 131072.;
        check([x.next_down(), -x, -x.next_down(), x]);
    }
    let mut state = 123456789_u64;
    for _ in 0..65536 {
        check(std::array::from_fn(|_| {
            state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
            (state as i64) as f64 / (1_u64 << 63) as f64
        }));
    }
}
