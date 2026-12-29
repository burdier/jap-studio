use super::*;
#[test]
fn stereo_and_mono_short_clips_keep_both_edges_and_drain_once() {
    for sr in [8_000, 44_100, 48_000, 192_000] {
        for ch in [1, 2] {
            for n in [0, 1, 5, 16, 47, 239, 245, 246, 249, 400, 1090] {
                let mut limiter = TruePeakLimiter::new(ch, sr, -1.);
                let input: Vec<_> = (0..n * ch)
                    .map(|i| if i % 2 == 0 { 0.2 } else { -0.4 })
                    .collect();
                let mut output = vec![];
                let mut chunk = vec![];
                for frames in input.chunks(ch * 37) {
                    limiter.process_interleaved(frames, 1., &mut chunk);
                    output.extend_from_slice(&chunk);
                }
                limiter.flush(&mut chunk);
                output.extend_from_slice(&chunk);
                assert_eq!(input, output, "rate={sr}, channels={ch}, frames={n}");
                limiter.flush(&mut chunk);
                assert!(chunk.is_empty());
            }
        }
    }
}

#[test]
fn stereo_limit_keeps_pan_on_the_very_first_and_last_impulses() {
    for at in [0, 499] {
        let mut limiter = TruePeakLimiter::new(2, 48_000, -3.);
        let mut input = vec![0.; 1000];
        input[2 * at..2 * at + 2].copy_from_slice(&[3., -0.75]);
        let (mut out, mut tail) = (vec![], vec![]);
        limiter.process_interleaved(&input, 1., &mut out);
        limiter.flush(&mut tail);
        out.extend(tail);
        assert!(out[2 * at] > 0.65 && out[2 * at] < 0.71);
        assert_eq!(out[2 * at], -4. * out[2 * at + 1]);
        assert!(limiter.max_gain_reduction_db() > 12.);
    }
}

#[test]
fn meter_requires_whole_valid_frames_and_preserves_float_headroom() {
    let mut meter = ExportMeter::new(2, 48_000).unwrap();
    assert!(meter.push_interleaved(&[0.2]).is_err());
    assert!(meter.push_interleaved(&[0.2, f32::INFINITY]).is_err());
    assert!(meter.push_interleaved(&[32., 64.]).is_err());
    meter.push_interleaved(&[1.5, -2.]).unwrap();
    assert_eq!(meter.samples, 2);
}
