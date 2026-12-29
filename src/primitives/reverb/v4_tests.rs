use super::*;

fn room(sr: usize) -> Reverb {
    let mut reverb = Reverb::new(ProcessSpec::new(sr as f64).unwrap());
    reverb.set_v2(true);
    reverb.set_v3(true);
    reverb.set_v4(true);
    reverb.set_parameter(MIX_PCT, 100.).unwrap();
    reverb
}

#[test]
fn dense_stereo_tail_tracks_the_decay_knob_across_rates() {
    for (sr, v5) in [44_100, 48_000, 96_000, 192_000]
        .into_iter()
        .flat_map(|sr| [(sr, false), (sr, true)])
    {
        let mut reverb = room(sr);
        reverb.set_v5(v5);
        let mut ir = vec![[0.; 2]; 2 * sr];
        ir[0] = [0.75; 2];
        for block in ir.chunks_mut(241) {
            reverb.process(block);
        }
        let onset = (0.018 * sr as f64).round() as usize;
        assert_eq!(ir.iter().position(|x| *x != [0.; 2]), Some(onset));
        // The initial 80 ms should have many arrivals, not a handful of
        // strong taps. A Gaussian field exceeds one sigma 31.73% of the time.
        for window in ir[onset..].chunks_exact(sr / 50).take(4) {
            for ch in 0..2 {
                let avg = window.iter().map(|f| f[ch]).sum::<f32>() / window.len() as f32;
                let variance =
                    window.iter().map(|f| (f[ch] - avg).powi(2)).sum::<f32>() / window.len() as f32;
                let count = window
                    .iter()
                    .filter(|f| (f[ch] - avg).powi(2) > variance)
                    .count();
                assert!(count as f32 / window.len() as f32 > 0.20, "sparse at {sr}");
            }
        }
        let power = |f: &StereoFrame| f64::from(f[0] * f[0] + f[1] * f[1]);
        let total = ir.iter().map(power).sum::<f64>();
        let mono = ir
            .iter()
            .map(|f| f64::from((f[0] + f[1]).powi(2)) * 0.5)
            .sum::<f64>();
        // Mono fold-down retains half the mean stereo energy for a diffuse field.
        assert!((0.42..0.58).contains(&(mono / total)), "mono at {sr}");
        // Schroeder integration, 20 dB span. A two-second capture comfortably
        // contains the -25 dB crossing for the default 2.4 second tail.
        let mut energy = 0.;
        let mut t25 = None;
        let mut t5 = None;
        for (i, frame) in ir.iter().enumerate().rev() {
            energy += power(frame);
            if energy >= total * 10_f64.powf(-2.5) {
                t25.get_or_insert(i);
            }
            if energy >= total * 10_f64.powf(-0.5) {
                t5 = Some(i);
                break;
            }
        }
        let rt60 = 3. * (t25.unwrap() - t5.unwrap()) as f64 / sr as f64;
        assert!((2.15..2.65).contains(&rt60), "{sr} Hz: {rt60}s");
    }
}

#[test]
fn freeze_holds_the_field_and_rejects_new_audio() {
    let render = |input| {
        let mut reverb = room(48_000);
        let mut excitation = vec![[0.; 2]; 10_000];
        excitation[0] = [0.75, 0.];
        reverb.process(&mut excitation);
        reverb.set_parameter(FREEZE, 1.).unwrap();
        let mut tail = vec![input; 24_000];
        reverb.process(&mut tail);
        tail
    };
    let silent = render([0.; 2]);
    assert!(silent[20_000..].iter().flatten().any(|x| x.abs() > 0.0001));
    assert!(silent == render([0.3, -0.3]));
}

#[test]
fn synced_early_field_keeps_the_requested_first_arrival() {
    let mut reverb = room(48_000);
    reverb.set_tempo_bpm(100.);
    reverb.set_parameter(SYNC, 1.).unwrap();
    reverb.set_parameter(PRE_DIV, 4.).unwrap();
    let mut ir = vec![[0.; 2]; 16000];
    ir[0] = [0.75; 2];
    reverb.process(&mut ir);
    assert_eq!(ir.iter().position(|f| *f != [0.; 2]), Some(14_400));
}

#[test]
fn opening_the_input_cut_keeps_headroom_for_a_sustained_sub() {
    // A near-coherent excitation of the delay lines used to exceed full
    // scale even at -3 dBFS input. This is a regression case, not a limiter.
    for seconds in [0.3, 2.4] {
        let mut reverb = room(48_000);
        for (id, value) in [
            (PREDELAY_MS, 25.),
            (DECAY_S, seconds),
            (SIZE_PCT, 50.),
            (LOW_CUT_HZ, 20.),
            (HIGH_CUT_HZ, 20000.),
            (DAMP_PCT, 50.),
        ] {
            reverb.set_parameter(id, value).unwrap();
        }
        let mut tone: Vec<_> = (0..96_000)
            .map(|i| {
                let phase = std::f32::consts::TAU * 32.7 * i as f32 / 48_000.;
                [0.7 * phase.sin(); 2]
            })
            .collect();
        reverb.process(&mut tone);
        let peak = tone.iter().flatten().map(|x| x.abs()).fold(0_f32, f32::max);
        assert!((0.1..0.95).contains(&peak), "room {seconds}, peak {peak}");
    }
}

#[test]
fn bass_pickup_preserves_short_rooms_open_sub_and_dry_signal() {
    let render = |v5, decay, low_cut, mix, block| {
        let mut reverb = room(48_000);
        reverb.set_v5(v5);
        reverb.set_parameter(DECAY_S, decay).unwrap();
        reverb.set_parameter(LOW_CUT_HZ, low_cut).unwrap();
        reverb.set_parameter(MIX_PCT, mix).unwrap();
        let mut data = vec![[0.; 2]; 48_000];
        for (i, frame) in data.iter_mut().take(12_000).enumerate() {
            let t = i as f32 / 48_000.;
            *frame = [0.5 * (std::f32::consts::TAU * 55. * t).sin() * (-12. * t).exp(); 2];
        }
        for buf in data.chunks_mut(block) {
            reverb.process(buf);
        }
        reverb.reset();
        assert!(reverb.process_silence(128));
        data
    };
    for (decay, cut, mix) in [(0.3, 120., 100.), (2.4, 20., 100.), (2.4, 120., 0.)] {
        assert!(render(false, decay, cut, mix, 128) == render(true, decay, cut, mix, 128));
    }
    let old = render(false, 2.4, 120., 100., 128);
    let new = render(true, 2.4, 120., 100., 128);
    assert!(new == render(true, 2.4, 120., 100., 241));
    let tail_ratio = |y: &[StereoFrame]| {
        let energy = |x: &[StereoFrame]| x.iter().flatten().map(|v| v * v).sum::<f32>();
        energy(&y[14_400..]) / energy(&y[..14_400])
    };
    assert!(tail_ratio(&new) > tail_ratio(&old));
}
