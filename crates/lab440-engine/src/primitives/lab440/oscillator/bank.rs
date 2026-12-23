//! One double-precision lane per oscillator. The capacitor recurrence
//! always advances in time order. Do not use fused multiply-add here.
use super::{OS, Oscillator};

impl Oscillator {
    #[target_feature(enable = "avx")]
    pub(super) unsafe fn batch(v: [&mut Self; 4], dt: [f64; 4]) {
        use std::arch::x86_64::*;
        let pack = |w: [f64; 4]| _mm256_setr_pd(w[0], w[1], w[2], w[3]);
        let eq = pack(v.each_ref().map(|o| o.steps[o.high as usize].eq));
        let avg = pack(v.each_ref().map(|o| o.steps[o.high as usize].average));
        let intercept = pack(v.each_ref().map(|o| o.steps[o.high as usize].intercept));
        let slope = pack(v.each_ref().map(|o| o.steps[o.high as usize].slope));
        let change = pack(v.each_ref().map(|o| o.steps[o.high as usize].change));
        let top = pack(v.each_ref().map(|o| o.steps[1].end));
        let gain = pack(
            v.each_ref()
                .map(|o| if o.high { o.ramp_gain } else { -o.ramp_gain }),
        );
        let rdc = pack(v.each_ref().map(|o| o.ramp_dc));
        let [a, b, bias] = [0, 1, 2].map(|i| pack(v.each_ref().map(|o| o.gains[i])));
        let saw = pack(v.each_ref().map(|o| o.saw));
        let mut cap = pack(v.each_ref().map(|o| o.cap));
        let mut left = pack(v.each_ref().map(|o| o.left));
        let dt = pack(dt);
        const {
            assert!(OS.is_multiple_of(4));
        }
        let mut frame = [[0.; OS]; 4];
        for j in 0..OS / 4 {
            let mut rows = [_mm_setzero_ps(); 4];
            for row in &mut rows {
                let u = _mm256_add_pd(eq, _mm256_mul_pd(_mm256_sub_pd(cap, eq), avg));
                cap = _mm256_add_pd(cap, _mm256_mul_pd(_mm256_sub_pd(eq, cap), change));
                left = _mm256_sub_pd(left, dt);
                let out = _mm256_add_pd(intercept, _mm256_mul_pd(slope, u));
                let ramp = _mm256_sub_pd(_mm256_mul_pd(gain, _mm256_sub_pd(top, u)), rdc);
                let dry = _mm256_add_pd(
                    bias,
                    _mm256_add_pd(_mm256_mul_pd(a, u), _mm256_mul_pd(b, out)),
                );
                *row = _mm256_cvtpd_ps(_mm256_add_pd(
                    dry,
                    _mm256_mul_pd(saw, _mm256_sub_pd(ramp, dry)),
                ));
            }
            let [mut w, mut x, mut y, mut z] = rows;
            _MM_TRANSPOSE4_PS(&mut w, &mut x, &mut y, &mut z);
            // SAFETY: j selects one complete group of four samples per frame.
            for (r, s) in frame.iter_mut().zip([w, x, y, z]) {
                unsafe { _mm_storeu_ps(r.as_mut_ptr().add(j * 4), s) }
            }
        }
        let mut charges = [0.; 4];
        let mut remaining = [0.; 4];
        // SAFETY: each destination holds exactly four f64 values.
        unsafe {
            _mm256_storeu_pd(charges.as_mut_ptr(), cap);
            _mm256_storeu_pd(remaining.as_mut_ptr(), left);
        }
        for i in 0..4 {
            v[i].cap = charges[i];
            v[i].left = remaining[i];
            v[i].fir.push(frame[i]);
        }
    }
}

impl Oscillator {
    #[target_feature(enable = "sse2")]
    pub(super) unsafe fn batch_two(v: [&mut Self; 2], dt: [f64; 2]) {
        use std::arch::x86_64::*;
        let pack = |w: [f64; 2]| _mm_setr_pd(w[0], w[1]);
        let eq = pack(v.each_ref().map(|o| o.steps[o.high as usize].eq));
        let avg = pack(v.each_ref().map(|o| o.steps[o.high as usize].average));
        let intercept = pack(v.each_ref().map(|o| o.steps[o.high as usize].intercept));
        let slope = pack(v.each_ref().map(|o| o.steps[o.high as usize].slope));
        let change = pack(v.each_ref().map(|o| o.steps[o.high as usize].change));
        let top = pack(v.each_ref().map(|o| o.steps[1].end));
        let gain = pack(
            v.each_ref()
                .map(|o| if o.high { o.ramp_gain } else { -o.ramp_gain }),
        );
        let rdc = pack(v.each_ref().map(|o| o.ramp_dc));
        let [a, b, bias] = [0, 1, 2].map(|i| pack(v.each_ref().map(|o| o.gains[i])));
        let saw = pack(v.each_ref().map(|o| o.saw));
        let mut cap = pack(v.each_ref().map(|o| o.cap));
        let mut left = pack(v.each_ref().map(|o| o.left));
        let dt = pack(dt);
        const {
            assert!(OS.is_multiple_of(4));
        }
        let mut frame = [[0.; OS]; 2];
        for j in 0..OS / 4 {
            let mut rows = [_mm_setzero_ps(); 4];
            for row in &mut rows {
                let u = _mm_add_pd(eq, _mm_mul_pd(_mm_sub_pd(cap, eq), avg));
                cap = _mm_add_pd(cap, _mm_mul_pd(_mm_sub_pd(eq, cap), change));
                left = _mm_sub_pd(left, dt);
                let out = _mm_add_pd(intercept, _mm_mul_pd(slope, u));
                let ramp = _mm_sub_pd(_mm_mul_pd(gain, _mm_sub_pd(top, u)), rdc);
                let dry = _mm_add_pd(bias, _mm_add_pd(_mm_mul_pd(a, u), _mm_mul_pd(b, out)));
                *row = _mm_cvtpd_ps(_mm_add_pd(dry, _mm_mul_pd(saw, _mm_sub_pd(ramp, dry))));
            }
            // Each conversion stores [A(t), B(t), 0, 0]. Group lane A and B
            // in time order without horizontal floating-point operations.
            let [w, x, y, z] = rows;
            let wx = _mm_unpacklo_ps(w, x);
            let yz = _mm_unpacklo_ps(y, z);
            // SAFETY: j selects one complete group of four samples per frame.
            unsafe {
                _mm_storeu_ps(frame[0].as_mut_ptr().add(j * 4), _mm_movelh_ps(wx, yz));
                _mm_storeu_ps(frame[1].as_mut_ptr().add(j * 4), _mm_movehl_ps(yz, wx));
            }
        }
        let mut charges = [0.; 2];
        let mut remaining = [0.; 2];
        // SAFETY: each destination holds two f64 values.
        unsafe {
            _mm_storeu_pd(charges.as_mut_ptr(), cap);
            _mm_storeu_pd(remaining.as_mut_ptr(), left);
        }
        for i in 0..2 {
            v[i].cap = charges[i];
            v[i].left = remaining[i];
            v[i].fir.push(frame[i]);
        }
    }
}

#[test]
fn bank_preserves_charge_and_crossings_through_pitch_changes() {
    use super::{Fm, LabPatch};
    let mut patch = LabPatch::default();
    let mut scalar = [Oscillator::default(); 4];
    for (i, o) in scalar.iter_mut().enumerate() {
        o.start(
            35. + i as f64 * 16.,
            48000.,
            &patch,
            0.,
            [patch.shape, patch.mix],
            0.23 * i as f64,
        );
    }
    let mut batched = scalar;
    let mut switches = 0;
    for t in 0..2048 {
        let mut scale = Fm::default();
        patch.saw = if t < 700 { 0. } else { 0.84 };
        let dt = std::array::from_fn(|i| {
            let fm = (0.006 * t as f32 + i as f32).sin();
            let bend = if t < 600 { 0. } else { -1.5 };
            let pitch = 1. + 0.0002 * (t / 15 + i) as f64;
            let high = scalar[i].high;
            for o in [&mut scalar[i], &mut batched[i]] {
                o.set_goal(&patch, bend, [patch.shape, patch.mix]);
            }
            scalar[i].advance(fm, patch.saw, pitch);
            switches += usize::from(high != scalar[i].high);
            batched[i].prepare_frame(fm, patch.saw, pitch, &mut scale)
        });
        Oscillator::bank(batched.each_mut(), dt);
        for (a, b) in scalar.iter().zip(&batched) {
            assert_eq!(a.cap.to_bits(), b.cap.to_bits());
            assert_eq!(a.left.to_bits(), b.left.to_bits());
            assert_eq!(a.high, b.high);
            assert_eq!(a.fir.decimate().to_bits(), b.fir.decimate().to_bits());
        }
    }
    assert!(switches > 0);
}

#[test]
fn two_voice_banks_match_scalar_outputs_with_independent_layers() {
    use super::{Fm, LabPatch};
    let mut patch = LabPatch::default();
    for rate in [44_100., 48_000., 96_000.] {
        let mut reference = [Oscillator::default(); 4];
        for (i, o) in reference.iter_mut().enumerate() {
            o.start(
                29. + i as f64 * 23.,
                rate,
                &patch,
                0.,
                [patch.shape, patch.mix],
                0.21 * i as f64,
            );
        }
        let mut voices = reference;
        let mut pair = reference;
        for t in 0..4096 {
            let mut scale = Fm::default();
            patch.saw = if t < 700 { 0.0 } else { 0.84 };
            let bend = if t < 800 { 0.0 } else { -1.25 };
            let pitch = std::array::from_fn(|i| 1. + 0.0002 * (i + t / 15) as f64);
            let fm: [f32; 4] = std::array::from_fn(|i| (0.006 * t as f32 + (i / 2) as f32).sin());
            for o in reference
                .iter_mut()
                .chain(voices.iter_mut())
                .chain(pair.iter_mut())
            {
                o.set_goal(&patch, bend, [patch.shape, patch.mix]);
            }
            let expected: [f64; 4] =
                std::array::from_fn(|i| reference[i].oscillator(fm[i], patch.saw, pitch[i]));
            let dt: [f64; 4] = std::array::from_fn(|i| {
                voices[i].prepare_frame(fm[i], patch.saw, pitch[i], &mut scale)
            });
            let [a, b, c, d] = &mut voices;
            Oscillator::bank_two([a, c], [dt[0], dt[2]]);
            Oscillator::bank_two([b, d], [dt[1], dt[3]]);
            let ([w, y], [x, z]) = Oscillator::layers2([(a, b), (c, d)]);
            assert_eq!([w, x, y, z].map(f64::to_bits), expected.map(f64::to_bits));
            let [a, b, _, _] = &mut pair;
            let pair_out = Oscillator::pair(a, b, [fm[0], fm[1]], patch.saw, pitch);
            assert_eq!(
                pair_out.map(f64::to_bits),
                [expected[0].to_bits(), expected[1].to_bits()]
            );
        }
    }
}
