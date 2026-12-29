use super::*;

fn check(rate: u32, frames: &[[f32; 2]], chunk: usize) -> Option<Fault> {
    let mut detector = Detector::new(rate);
    frames
        .chunks(chunk)
        .find_map(|block| detector.inspect(block))
}

#[test]
fn short_peak_last_sample_blanks_the_entire_callback_and_both_channels() {
    for sample in [
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        8.,
        -8.,
        f32::MAX,
        f32::from_le_bytes(*b"weed") * 0.01,
    ] {
        let gate = Cutout::new();
        let mut out = [0.25f32; 2048];
        let mut stream = Monitor::with_gate(&gate, Source::Playback, 48000);
        stream.begin();
        for (i, chunk) in out.chunks_mut(512).enumerate() {
            let mut input = [[0.25, -0.05]; 256];
            if i == 3 {
                input[255][1] = sample;
            }
            stream.write(chunk, &input, 2, 0);
        }
        stream.finish(&mut out);
        assert!(out.iter().all(|x| *x == 0.));
        let reason = if sample.is_finite() {
            Fault::Peak
        } else {
            Fault::Invalid
        };
        assert_eq!(gate.incident().unwrap().reason(), reason);
    }
}

#[test]
fn runaway_is_stopped_before_first_over_range_sample_for_all_block_alignments() {
    for offset in 0..256 {
        let mut ramp = vec![[0., 0.]; offset];
        for i in 0..1100 {
            let value = (0.001 * 1.01f64.powi(i)) as f32;
            ramp.push([value, -value]);
        }
        let gate = Cutout::new();
        let mut stream = Monitor::with_gate(&gate, Source::Instrument, 48000);
        for block in ramp.chunks(256) {
            let mut buffer = vec![1f32; block.len() * 2];
            stream.begin();
            stream.write(&mut buffer, block, 2, 0);
            stream.finish(&mut buffer);
            for (output, input) in buffer.chunks_exact(2).zip(block) {
                if input[0] >= 1. {
                    assert_eq!(output, &[0., 0.]);
                }
            }
        }
        assert_eq!(gate.incident().unwrap().reason(), Fault::Growth);
    }
}

#[test]
fn latched_on_every_route_and_a_replaced_stream_cannot_clear_the_incident() {
    for source in [
        Source::Playback,
        Source::Instrument,
        Source::Drums,
        Source::Preview,
        Source::Input,
    ] {
        let gate = Cutout::new();
        let mut faulty = Monitor::with_gate(&gate, source, 44100);
        faulty.begin();
        faulty.write(&mut [1f32; 2], &[[9., 0.]], 2, 0);
        assert_eq!(gate.incident().unwrap().source(), source);
        let mut fresh = Monitor::with_gate(&gate, Source::Preview, 96000);
        let mut out = [0u16; 4];
        fresh.begin();
        fresh.write(&mut out, &[[0.8, -0.5]], 4, 1);
        fresh.finish(&mut out);
        assert_eq!(out, [32768; 4]);
    }
}

#[test]
fn mute_during_render_wipes_the_pending_callback_even_after_fast_rearm() {
    let gate = Cutout::new();
    let mut stream = Monitor::with_gate(&gate, Source::Input, 48000);
    let mut out = [0i16; 8];
    stream.begin();
    stream.write(&mut out, &[[0.4, 0.3]; 4], 2, 0);
    assert_ne!(out, [0; 8]);
    gate.mute();
    gate.rearm(gate.incident().unwrap());
    stream.finish(&mut out);
    assert_eq!(out, [0; 8]);
}

#[test]
fn rearm_is_a_rate_aware_fade_and_persistent_faults_remute() {
    for rate in [44100, 48000, 96000, 192000] {
        let gate = Cutout::new();
        let mut stream = Monitor::with_gate(&gate, Source::Input, rate);
        gate.mute();
        gate.rearm(gate.incident().unwrap());
        let n = (rate / 25) as usize;
        let mut output = vec![0f32; 2 * (n + 1)];
        stream.begin();
        stream.write(&mut output, &vec![[0.25, -0.25]; n + 1], 2, 0);
        stream.finish(&mut output);
        assert_eq!((output[0], output[n * 2]), (0., 0.25));
        assert!(
            output
                .chunks(2)
                .map(|s| s[0])
                .collect::<Vec<_>>()
                .windows(2)
                .all(|p| p[1] > p[0])
        );
        gate.mute();
        gate.rearm(gate.incident().unwrap());
        stream.begin();
        stream.write(&mut [0f32; 2], &[[0., -10.]], 2, 0);
        assert_eq!(gate.incident().unwrap().reason(), Fault::Peak);
    }
}

#[test]
fn pinned_or_overdriven_signals_are_detected_per_channel_and_across_blocks() {
    for rate in [44100, 48000, 96000] {
        let count = ((rate * 128 + 24000) / 48000 * 4) as usize;
        let mut rail = vec![[0., 1.]; count];
        let mut overload = vec![[0.96, 0.]; count];
        for i in (1..count).step_by(2) {
            rail[i][1] = -1.;
            overload[i][0] = -0.96;
        }
        assert_eq!(check(rate, &rail, 17), Some(Fault::Rails));
        assert_eq!(check(rate, &overload, 31), Some(Fault::Energy));
        assert_eq!(check(rate, &overload[..count - 1], 64), None);
    }
}

#[test]
fn dc_needs_two_same_polarity_windows_and_a_bass_note_passes() {
    for rate in [44100, 48000, 96000] {
        let n = (rate / 10) as usize;
        assert_eq!(check(rate, &vec![[0., -0.4]; n], 77), Some(Fault::Offset));
        let low = (0..(n * 3))
            .map(|i| {
                [
                    0.91 * (std::f32::consts::TAU * 20. * i as f32 / rate as f32).sin(),
                    0.,
                ]
            })
            .collect::<Vec<_>>();
        assert!(check(rate, &low, 256).is_none());
    }
}

#[test]
fn abrupt_dense_noise_requires_persistence_after_a_quiet_window() {
    let mut data = vec![[0., 0.]; 128];
    let mut seed = 1u32;
    for _ in 0..384 {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        data.push([seed as i32 as f32 / i32::MAX as f32, 0.]);
    }
    assert_eq!(check(48000, &data[..383], 61), None);
    assert_eq!(check(48000, &data, 61), Some(Fault::Noise));
}

#[test]
fn invalid_layout_and_incomplete_frames_fail_silent_without_index_overflow() {
    for (channels, first) in [(0, 0), (1, 0), (2, usize::MAX), (4, 3), (3, 1)] {
        let gate = Cutout::new();
        let mut stream = Monitor::with_gate(&gate, Source::Input, 48000);
        let mut out = [1f32; 4];
        stream.begin();
        stream.write(&mut out, &[[0.5, 0.4]; 2], channels, first);
        stream.finish(&mut out);
        assert_eq!(out, [0.; 4]);
        assert_eq!(gate.incident().unwrap().reason(), Fault::Format);
    }
}

#[test]
fn transparent_below_knee_and_non_selected_channels_silent() {
    let mut out = [1f32; 8];
    write_stereo(&mut out, &[[-0.94, 0.94], [0.025, -0.63]], 4, 1);
    assert_eq!(out, [0., -0.94, 0.94, 0., 0., 0.025, -0.63, 0.]);
    let mut pcm = [0u16; 4];
    write_stereo(&mut pcm, &[[0., 0.]], 4, 1);
    assert_eq!(pcm, [32768; 4]);
}

#[test]
fn bursts_at_start_and_inside_music_cross_arbitrary_window_edges() {
    for delay in [0, 1, 64, 127, 128, 254, 382, 489, 512, 589, 1539] {
        let mut data = (0..delay)
            .map(|i| [0.18 * (i as f32 * 0.1).sin(), -0.15])
            .collect::<Vec<_>>();
        let mut seed = 19u32;
        data.extend((0..768).map(|_| {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            [0.1, if seed >> 31 == 0 { -0.66 } else { 0.66 }]
        }));
        for size in [1, 37, 127, 512] {
            assert_eq!(
                check(48000, &data, size),
                Some(Fault::Noise),
                "delay {delay}, block {size}"
            );
        }
    }
}
#[test]
fn gradual_hf_runaway_is_caught_but_a_brief_bright_hit_survives() {
    let samples = (0..8192)
        .map(|i| {
            [
                0.,
                if i % 2 == 0 { 1. } else { -1. } * (i as f32 / 6000.).min(0.75),
            ]
        })
        .collect::<Vec<_>>();
    assert_eq!(check(48000, &samples, 103), Some(Fault::Noise));
    let mut hit = vec![[0.; 2]; 600];
    for i in 0..210 {
        hit.push([0., if i % 2 == 0 { 0.8 } else { -0.8 }]);
    }
    hit.extend([[0.; 2]; 1024]);
    assert_eq!(check(48000, &hit, 69), None);
}
