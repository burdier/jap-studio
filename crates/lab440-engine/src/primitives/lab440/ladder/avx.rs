//! Four independent BJT circuits on AVX2 + FMA. The runtime dispatch
//! verifies the CPU, libm and rounding mode before entering this module.
use super::{Bias, Ladder, pairs::TABLE};
use std::arch::x86_64::*;
type Row = [f64; 4];
#[target_feature(enable = "avx2,fma")]
#[inline]
pub(super) unsafe fn compute(u: [f64; 4]) -> [f64; 4] {
    // SAFETY: input and output each contain four contiguous doubles.
    let x = unsafe { _mm256_loadu_pd(u.as_ptr()) };
    let splat = _mm256_set1_pd;
    let sign = _mm256_and_pd(x, splat(-0.));
    let a = _mm256_andnot_pd(splat(-0.), x);
    if _mm256_movemask_pd(_mm256_cmp_pd::<_CMP_LE_OQ>(a, splat(1.))) != 15 {
        return u.map(f64::tanh);
    }
    let k = _mm256_round_pd::<{ _MM_FROUND_TO_NEAREST_INT | _MM_FROUND_NO_EXC }>(_mm256_mul_pd(
        a,
        splat(4096.),
    ));
    let i = _mm_slli_epi32::<1>(_mm256_cvttpd_epi32(k));
    let h = _mm256_fnmadd_pd(k, splat(1. / 4096.), a);
    // SAFETY: the ordered range check excludes NaN and infinity. Both
    // gathers use alternating high and low doubles of cells 0..=4096.
    let y = unsafe { _mm256_i32gather_pd::<8>(TABLE.as_ptr().cast::<f64>(), i) };
    let low = unsafe { _mm256_i32gather_pd::<8>(TABLE.as_ptr().cast::<f64>().add(1), i) };
    // x = k/4096 + h. Combine y = tanh(k/4096) and z = tanh(h) using
    // tanh(x) = y + z*(1-y²)/(1+y*z). Keep the residual until the last sum.
    let square = _mm256_mul_pd(h, h);
    let z = _mm256_fmadd_pd(
        _mm256_mul_pd(h, square),
        _mm256_fmadd_pd(square, splat(2. / 15.), splat(-1. / 3.)),
        h,
    );
    let dy = _mm256_fnmadd_pd(y, y, splat(1.));
    let d = _mm256_add_pd(
        low,
        _mm256_div_pd(_mm256_mul_pd(z, dy), _mm256_fmadd_pd(z, y, splat(1.))),
    );
    // |h| <= 2^-13, so the omitted seventh term is below 3e-29.
    // With |y| < .762 and denominator > .999, allow 11 unit roundoffs
    // times |h| for z, slope (including the low part of y), product,
    // denominator, division, residual addition and interval endpoints.
    // Accept only if the entire interval rounds to the same double.
    let error = _mm256_fmadd_pd(
        _mm256_andnot_pd(splat(-0.), h),
        splat(1.25e-15),
        splat(1e-24),
    );
    let upper = _mm256_add_pd(y, _mm256_add_pd(d, error));
    let lower = _mm256_add_pd(y, _mm256_sub_pd(d, error));
    let mut bad = _mm256_movemask_pd(_mm256_cmp_pd::<_CMP_NEQ_UQ>(upper, lower));
    let mut result = [0.; 4];
    // SAFETY: result has exactly four elements.
    unsafe { _mm256_storeu_pd(result.as_mut_ptr(), _mm256_xor_pd(upper, sign)) };
    while bad != 0 {
        let lane = bad.trailing_zeros() as usize;
        result[lane] = u[lane].tanh();
        bad &= bad - 1;
    }
    result
}

#[target_feature(enable = "avx2,fma")]
pub(super) unsafe fn run(
    lanes: [&mut Ladder; 4],
    x: &mut [[f64; 4]; 2],
    bias: [Bias; 4],
    hq: bool,
) {
    let mut history = [[0.; 4]; 4];
    let mut volts = [[0.; 4]; 4];
    for stage in 0..4 {
        for i in 0..4 {
            history[stage][i] = lanes[i].history[stage];
            volts[stage][i] = lanes[i].voltage[stage];
        }
    }
    for input in x.iter_mut().take(if hq { 2 } else { 1 }) {
        // SAFETY: inherited AVX2 and FMA requirements.
        *input = unsafe { simd(&mut history, &mut volts, *input, &bias) };
    }
    for stage in 0..4 {
        for i in 0..4 {
            lanes[i].voltage[stage] = volts[stage][i];
            lanes[i].history[stage] = history[stage][i];
        }
    }
}

#[target_feature(enable = "avx2,fma")]
unsafe fn simd(
    state: &mut [Row; 4],
    volts: &mut [Row; 4],
    mut input: Row,
    bias: &[Bias; 4],
) -> Row {
    let thermal = bias[0].thermal;
    let mut history = [[0.; 4]; 4];
    let mut u = [[0.; 4]; 4];
    for i in 0..4 {
        input[i] = input[i] * bias[i].input_scale / thermal;
        for stage in 0..4 {
            history[stage][i] = state[stage][i] / thermal;
            u[stage][i] = volts[stage][i] / thermal;
        }
    }
    let g = bias.map(|b| b.g);
    let fb = bias.map(|b| b.feedback);
    let mut running = 15u8;
    for _ in 0..12 {
        let mut here = [[0.; 4]; 5];
        // SIMD across voices only. Do not re-evaluate converged lanes.
        if running == 15 {
            // SAFETY: this solver runs only after the AVX2/FMA dispatch check.
            here[0] = unsafe { compute(std::array::from_fn(|i| input[i] - fb[i] * u[3][i])) };
            for stage in 0..4 {
                here[stage + 1] = unsafe { compute(u[stage]) };
            }
        } else {
            for i in 0..4 {
                if running & (1 << i) == 0 {
                    continue;
                }
                here[0][i] = (input[i] - fb[i] * u[3][i]).tanh();
                for stage in 0..4 {
                    here[stage + 1][i] = u[stage][i].tanh();
                }
            }
        }
        let mut a = [[0.; 4]; 4];
        let mut b = [[0.; 4]; 4];
        let mut da = [0.; 4];
        let mut db = fb;
        for stage in 0..4 {
            for i in 0..4 {
                let prev = here[stage][i];
                let curr = here[stage + 1][i];
                let upstream = g[i] * (1. - prev * prev);
                let inv = 1. / (1. + g[i] * (1. - curr * curr));
                let rhs = history[stage][i] - u[stage][i] + g[i] * (prev - curr);
                da[i] = (rhs + upstream * da[i]) * inv;
                db[i] *= upstream * inv;
                a[stage][i] = da[i];
                b[stage][i] = db[i];
            }
        }
        let mut d = [[0.; 4]; 4];
        for i in 0..4 {
            let last = a[3][i] / (1. + b[3][i]);
            for stage in 0..4 {
                d[stage][i] = a[stage][i] - b[stage][i] * last;
            }
        }
        for i in 0..4 {
            if running & (1 << i) == 0 {
                continue;
            }
            let norm = d.iter().fold(0f64, |m, x| m.max(x[i].abs()));
            let scale = 1. / norm.max(1.);
            for stage in 0..4 {
                u[stage][i] += d[stage][i] * scale;
            }
            if norm < 1e-8 {
                running &= !(1 << i);
            }
        }
        if running == 0 {
            break;
        }
    }
    for i in 0..4 {
        let valid = (thermal * u[3][i]).is_finite();
        for stage in 0..4 {
            volts[stage][i] = if valid { thermal * u[stage][i] } else { 0. };
            state[stage][i] = if valid {
                2. * volts[stage][i] - state[stage][i]
            } else {
                0.
            };
        }
    }
    volts[3].map(|v| 10. * v)
}
