use super::*;

fn make(sr: f64) -> Compressor {
    let mut c = Compressor::new(ProcessSpec::new(sr).unwrap());
    c.set_v2(true);
    c.set_v3(true);
    c.set_parameter(RATIO, 4.).unwrap();
    c.set_parameter(KNEE, 0.).unwrap();
    c.set_parameter(MODE, 1.).unwrap();
    c.reset();
    c
}

#[test]
fn rms_step_response_tracks_reference_attack_and_release() {
    // 48 kHz, 1 kHz sine, -36 -> -6 -> -36 dBFS. Reference 1 ms RMS
    // gains measured in ReaComp 7.83 with -18 dB, 4:1, 2/50 ms, RMS 5 ms.
    let dry: Vec<_> = (0..72_000)
        .map(|n| {
            let db = if (24_000..48_000).contains(&n) {
                -6.
            } else {
                -36.
            };
            let x = 10f32.powf(db / 20.) * (std::f32::consts::TAU * (n % 48) as f32 / 48.).sin();
            [x, x]
        })
        .collect();
    let mut wet = dry.clone();
    make(48_000.).process(&mut wet);
    let sum = |data: &[StereoFrame]| data.iter().map(|f| f[0] * f[0]).sum::<f32>();
    for (step, ms, expected) in [
        (24_000, 0, -0.01565),
        (24_000, 2, -2.10442),
        (24_000, 7, -6.31175),
        (24_000, 40, -6.74228),
        (48_000, 5, -6.46156),
        (48_000, 20, -4.58205),
        (48_000, 52, -0.66518),
        (48_000, 60, 0.),
    ] {
        let start = step + ms * 48;
        let gain = 10. * (sum(&wet[start..start + 48]) / sum(&dry[start..start + 48])).log10();
        assert!(
            (gain - expected).abs() < 0.002,
            "{step} +{ms} ms: {gain} dB"
        );
    }
}

#[test]
fn rms_links_channel_power_after_measurement_and_honours_custom_windows() {
    let mut c = make(44_100.);
    assert_eq!(c.rms.len(), 220);
    c.prepare(ProcessSpec::new(96_000.).unwrap());
    assert_eq!(c.rms.len(), 480);
    c.configure_detector(Path::Instant, 10.);
    assert_eq!(c.rms.len(), 960);
    let mut audio = [[0.5; 2]; 1920];
    // Disjoint pulses in the two channels. Taking the max before integration
    // would make the detector read 0 dB rather than -3.01 dB.
    let mut key = [[0.; 2]; 1920];
    key[..480].fill([1., 0.]);
    key[480..960].fill([0., -1.]);
    c.process_sidechain(&mut audio, Some(&key));
    let gr = -20. * (audio[959][0] / 0.5).log10();
    assert!((gr - 11.24228).abs() < 0.001);
    assert_eq!(audio[959][0], audio[959][1]);
    assert_eq!(audio[1919], [0.5; 2]);
    c.reset();
    c.set_parameter(LINK, 0.).unwrap();
    let mut audio = [[0.5; 2]; 480];
    c.process_sidechain(&mut audio, Some(&key));
    assert_eq!(audio[479][1], 0.5);
    assert!(audio[479][0] < 0.2);
}

fn signal(n: usize) -> Vec<StereoFrame> {
    (0..n)
        .map(|i| {
            let x = if i % 173 < 41 { 0.9 } else { 0.02 };
            [(i as f32 * 0.061).sin() * x, (i as f32 * 0.18).cos() * x]
        })
        .collect()
}

#[test]
fn rms_is_partition_invariant_at_multiple_rates_and_extreme_controls() {
    for rate in [8000., 44100., 48000., 96000., 192000.] {
        let dry = signal(17_501);
        let mut c = make(rate);
        for (id, val) in [
            (ATTACK, 0.01),
            (RELEASE, 3000.),
            (HOLD, 12.),
            (LINK, 55.),
            (THRESHOLD, -60.),
            (SC_GAIN, 24.),
            (AUTO_RELEASE, 1.),
            (LOOKAHEAD, 20.),
        ] {
            c.set_parameter(id, val).unwrap();
        }
        let mut reference = dry.clone();
        c.process(&mut reference);
        assert!(
            reference
                .iter()
                .flatten()
                .all(|x| x.is_finite() && x.abs() <= 1.)
        );
        for block in [1, 77, 2048] {
            c.reset();
            let mut actual = dry.clone();
            for slice in actual.chunks_mut(block) {
                c.process(slice);
            }
            assert_eq!(reference, actual, "rate {rate}, block {block}");
        }
    }
}

#[test]
fn rms_sleep_flushes_long_sidechain_history_and_resumes_exactly() {
    let mut a = make(48_000.);
    let mut b = make(48_000.);
    let key = signal(6000);
    for c in [&mut a, &mut b] {
        c.configure_detector(Path::Level, 200.);
        c.process_sidechain(&mut vec![[0.; 2]; key.len()], Some(&key));
        c.process(&mut [[0.; 2]; 4200]);
    }
    assert!(
        !b.process_silence(64),
        "the external key is still in the RMS window"
    );
    let mut slept = false;
    for _ in 0..400 {
        a.process(&mut [[0.; 2]; 173]);
        if b.process_silence(173) {
            slept = true;
        } else {
            b.process(&mut [[0.; 2]; 173]);
        }
    }
    assert!(slept);
    let mut resumed = signal(25_000);
    let mut reference = resumed.clone();
    a.process(&mut reference);
    b.process(&mut resumed);
    assert_eq!(reference, resumed);
}

#[test]
fn peak_opto_and_punch_ignore_the_rms_revision() {
    for mode in [0., 2., 3.] {
        let mut a = make(48_000.);
        let mut b = make(48_000.);
        a.set_v3(false);
        let mut v2 = signal(14_400);
        let mut v3 = v2.clone();
        for (device, data) in [(&mut a, &mut v2), (&mut b, &mut v3)] {
            device.set_parameter(MODE, mode).unwrap();
            device.reset();
            device.process(data);
        }
        assert_eq!(v2, v3);
    }
}
