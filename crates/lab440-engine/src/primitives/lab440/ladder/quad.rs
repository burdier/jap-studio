//! SSE2 across two independent voices. Each voice keeps its own capacitor
//! history, convergence mask and gain. HQ steps remain strictly sequential.
use super::{Bias, Ladder};
type Pair = [f64; 2];

pub fn run(
    [a, b, c, d]: [&mut Ladder; 4],
    x: &mut [[f64; 4]; 2],
    [ba, bb, bc, bd]: [Bias; 4],
    hq: bool,
) {
    #[cfg(all(target_arch = "x86_64", target_os = "linux", target_env = "gnu"))]
    if super::pairs::wide()
        && ba.thermal == bb.thermal
        && ba.thermal == bc.thermal
        && ba.thermal == bd.thermal
    {
        // SAFETY: wide() checks AVX2 and FMA. This solver shares only the
        // thermal voltage, never the voice histories or convergence flags.
        return unsafe { super::avx::run([a, b, c, d], x, [ba, bb, bc, bd], hq) };
    }
    let mut left = x.map(|r| [r[0], r[1]]);
    let mut right = x.map(|r| [r[2], r[3]]);
    run_two([a, b], &mut left, [ba, bb], hq);
    run_two([c, d], &mut right, [bc, bd], hq);
    for i in 0..if hq { 2 } else { 1 } {
        x[i] = [left[i][0], left[i][1], right[i][0], right[i][1]];
    }
}

#[inline]
pub fn run_two(lanes: [&mut Ladder; 2], x: &mut [Pair; 2], bias: [Bias; 2], hq: bool) {
    let mut state = std::array::from_fn(|s| [lanes[0].history[s], lanes[1].history[s]]);
    let mut volts = std::array::from_fn(|s| [lanes[0].voltage[s], lanes[1].voltage[s]]);
    for v in x.iter_mut().take(if hq { 2 } else { 1 }) {
        *v = solve_two(&mut state, &mut volts, *v, &bias);
    }
    for i in 0..2 {
        for s in 0..4 {
            lanes[i].history[s] = state[s][i];
            lanes[i].voltage[s] = volts[s][i];
        }
    }
}

#[inline]
pub fn solve_two(
    state: &mut [Pair; 4],
    volts: &mut [Pair; 4],
    input: Pair,
    bias: &[Bias; 2],
) -> Pair {
    #[cfg(all(target_arch = "x86_64", target_os = "linux", target_env = "gnu"))]
    if super::pairs::enabled() {
        return simd(state, volts, input, bias);
    }
    std::array::from_fn(|i| {
        let mut v = Ladder {
            history: state.map(|r| r[i]),
            voltage: volts.map(|r| r[i]),
        };
        let y = v.process(input[i], bias[i]);
        for s in 0..4 {
            state[s][i] = v.history[s];
            volts[s][i] = v.voltage[s];
        }
        y
    })
}

#[cfg(all(target_arch = "x86_64", target_os = "linux", target_env = "gnu"))]
#[inline(never)]
fn simd(state: &mut [Pair; 4], volts: &mut [Pair; 4], input: Pair, bias: &[Bias; 2]) -> Pair {
    use super::pairs::duo;
    use std::arch::x86_64::*;
    // SAFETY: SSE2 is part of x86-64. The two unaligned vector transfers
    // always address complete two-element f64 arrays. No FMA or AVX.
    unsafe {
        let pack = |a: Pair| _mm_setr_pd(a[0], a[1]);
        let one = _mm_set1_pd(1.);
        let zero = _mm_setzero_pd();
        let abs = |v| _mm_andnot_pd(_mm_set1_pd(-0.), v);
        let thermal = pack(bias.map(|b| b.thermal));
        let scale = pack(bias.map(|b| b.input_scale));
        let input = _mm_div_pd(_mm_mul_pd(pack(input), scale), thermal);
        let g = pack(bias.map(|b| b.g));
        let fb = pack(bias.map(|b| b.feedback));
        let original = state.map(pack);
        let history = original.map(|v| _mm_div_pd(v, thermal));
        let mut u = volts.map(|v| _mm_div_pd(pack(v), thermal));
        let slope = |x| _mm_mul_pd(g, _mm_sub_pd(one, _mm_mul_pd(x, x)));
        let mut running = _mm_cmpeq_pd(zero, zero);
        for _ in 0..12 {
            let first = duo(_mm_sub_pd(input, _mm_mul_pd(fb, u[3])));
            let here = u.map(duo);
            let prev = [first, here[0], here[1], here[2]];
            let slopes = here.map(slope);
            let inv = slopes.map(|s| _mm_div_pd(one, _mm_add_pd(one, s)));
            let mut a = [zero; 4];
            let mut b = [zero; 4];
            let (mut da, mut db) = (zero, fb);
            let mut upstream = slope(first);
            for s in 0..4 {
                let rhs = _mm_add_pd(
                    _mm_sub_pd(history[s], u[s]),
                    _mm_mul_pd(g, _mm_sub_pd(prev[s], here[s])),
                );
                da = _mm_mul_pd(_mm_add_pd(rhs, _mm_mul_pd(upstream, da)), inv[s]);
                db = _mm_mul_pd(db, _mm_mul_pd(upstream, inv[s]));
                a[s] = da;
                b[s] = db;
                upstream = slopes[s];
            }
            let last = _mm_div_pd(a[3], _mm_add_pd(one, b[3]));
            let mut d: [_; 4] = std::array::from_fn(|s| _mm_sub_pd(a[s], _mm_mul_pd(b[s], last)));
            let norm = d.iter().fold(zero, |m, &x| _mm_max_pd(abs(x), m));
            if _mm_movemask_pd(_mm_cmpgt_pd(norm, one)) != 0 {
                let scale = _mm_div_pd(one, _mm_max_pd(norm, one));
                d = d.map(|x| _mm_mul_pd(x, scale));
            }
            for s in 0..4 {
                // A completed lane must not change, even from -0 to +0.
                let next = _mm_add_pd(u[s], d[s]);
                u[s] = _mm_or_pd(_mm_and_pd(running, next), _mm_andnot_pd(running, u[s]));
            }
            running = _mm_and_pd(running, _mm_cmpge_pd(norm, _mm_set1_pd(1e-8)));
            if _mm_movemask_pd(running) == 0 {
                break;
            }
        }
        let next = u.map(|x| _mm_mul_pd(thermal, x));
        let valid = _mm_cmple_pd(abs(next[3]), _mm_set1_pd(f64::MAX));
        for s in 0..4 {
            let h = _mm_sub_pd(_mm_mul_pd(_mm_set1_pd(2.), next[s]), original[s]);
            _mm_storeu_pd(volts[s].as_mut_ptr(), _mm_and_pd(valid, next[s]));
            _mm_storeu_pd(state[s].as_mut_ptr(), _mm_and_pd(valid, h));
        }
        volts[3].map(|x| 10. * x)
    }
}

#[cfg(all(test, target_arch = "x86_64", target_os = "linux", target_env = "gnu"))]
#[test]
fn paired_state_matches_independent_ladders() {
    super::prepare_ladder();
    if !super::pairs::enabled() {
        return;
    }
    let mut seed = 1u64;
    let mut random = || {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
        (seed >> 11) as f64 / ((1u64 << 53) as f64)
    };
    let mut scalar = [Ladder::default(); 4];
    let mut paired = scalar;
    for frame in 0..4096 {
        let hq = frame % 3 != 0;
        let mut input: [[f64; 4]; 2] = std::array::from_fn(|_| {
            std::array::from_fn(|i| {
                if frame % 11 == i || (frame < 500 && i == 3) {
                    0.
                } else {
                    (random() - 0.5) * if frame % 2 == 0 { 0.015 } else { 1.4 }
                }
            })
        });
        let mut reference = input;
        let bias = std::array::from_fn(|_| {
            Bias::new(
                21000. * random(),
                random(),
                if hq { 96000. } else { 48000. },
                random(),
                1. + 18. * random(),
                -5. + 65. * random(),
            )
        });
        for sample in reference.iter_mut().take(if hq { 2 } else { 1 }) {
            for i in 0..4 {
                sample[i] = scalar[i].process(sample[i], bias[i]);
            }
        }
        run(paired.each_mut(), &mut input, bias, hq);
        for (actual, expected) in input.into_iter().zip(reference) {
            assert_eq!(actual.map(f64::to_bits), expected.map(f64::to_bits));
        }
        for (actual, expected) in paired.iter().zip(&scalar) {
            assert_eq!(
                actual.voltage.map(f64::to_bits),
                expected.voltage.map(f64::to_bits)
            );
            assert_eq!(
                actual.history.map(f64::to_bits),
                expected.history.map(f64::to_bits)
            );
        }
    }
}
