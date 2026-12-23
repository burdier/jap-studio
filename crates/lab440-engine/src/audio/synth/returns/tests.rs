use super::*;
use crate::{audio::synth::NativeSynthEngine, devices::lab440 as lab};

fn controls(values: &[(u16, f32)]) -> Controls {
    let mut p = lab::preset(0);
    for &(id, x) in values {
        p.set_param(id, x);
    }
    lab::LabPatch::from_params(&p).fx
}

#[test]
fn ping_pong_follows_host_tempo_and_clears_on_disconnect() {
    let mut rack = Returns::new(48000);
    let c = controls(&[
        (DELAY_SYNC, 3. / 8.),
        (DELAY_CROSS, 1.),
        (DELAY_MIX, 1.),
        (DELAY_FEEDBACK, 0.5),
    ]);
    for (tempo, lag) in [(120., 12000), (90., 16000), (240., 6000)] {
        assert!(rack.configure(&c, tempo, true));
        assert_eq!(rack.process([1.; 2], &c), [0.; 2]);
        for i in 1..=2 * lag {
            let y = rack.process([0.; 2], &c);
            if i == lag {
                assert_eq!(y, [1., 0.]);
            } else if i == 2 * lag {
                assert_eq!(y, [0., 0.47]);
            } else {
                assert_eq!(y, [0.; 2]);
            }
        }
        assert!(!rack.configure(&c, tempo, false));
    }
}

#[test]
fn slowest_whole_note_survives_buffer_wrap() {
    let mut rack = Returns::new(8000);
    let c = controls(&[(DELAY_SYNC, 1.), (DELAY_MIX, 1.), (DELAY_FEEDBACK, 0.)]);
    rack.configure(&c, 20., true);
    rack.process([0.5, -0.2], &c);
    for _ in 1..96000 {
        assert_eq!(rack.process([0.; 2], &c), [0.; 2]);
    }
    assert_eq!(rack.process([0.; 2], &c), [0.5, -0.2]);
}

#[test]
fn reverb_diffuses_a_mono_impulse_then_decays_and_resets() {
    let mut rack = Returns::new(44100);
    let c = controls(&[(REVERB_MIX, 1.), (REVERB_DECAY, 0.3)]);
    rack.configure(&c, 120., true);
    assert_eq!(rack.process([1.; 2], &c), [0.; 2]);
    let mut energy = [0.; 2];
    let mut side = 0.;
    for t in 0..88200 {
        let [l, r] = rack.process([0.; 2], &c);
        side += (l - r).abs();
        energy[t / 44100] += l * l + r * r;
    }
    assert!(side > 0.1 && energy[0] > 1e-3 && energy[1] < energy[0] * 1e-4);
    rack.process([1.; 2], &c);
    rack.reset();
    assert!(rack.configure(&c, 120., true));
    for _ in 0..4410 {
        assert_eq!(rack.process([0.; 2], &c), [0.; 2]);
    }
}

#[test]
fn compressor_is_stereo_linked_and_releases() {
    let mut rack = Returns::new(48000);
    let c = controls(&[(COMP_MIX, 1.), (COMP_THRESHOLD, 0.5), (COMP_RATIO, 0.5)]);
    rack.configure(&c, 120., true);
    for _ in 0..4800 {
        rack.process([1., 0.25], &c);
    }
    let [l, r] = rack.process([1., 0.25], &c);
    assert!((l - 10_f32.powf(-18. / 20.)).abs() < 0.001);
    assert_eq!(l, r * 4.);
    for _ in 0..48000 {
        rack.process([0.; 2], &c);
    }
    assert_eq!(rack.process([0.025, 0.01], &c), [0.025, 0.01]);
}

#[test]
fn wet_synth_is_block_invariant_and_panic_discards_the_tail() {
    fn render(n: usize) -> Vec<f32> {
        let mut s = NativeSynthEngine::new(lab::preset(0), 48000);
        assert!(!s.has_lab_tail_fx());
        for (id, x) in [
            (SINE_BLEND, 0.83),
            (COMP_MIX, 0.5),
            (REVERB_MIX, 0.28),
            (DELAY_MIX, 0.52),
            (DELAY_TIME, 0.15),
        ] {
            s.control_param(id, x);
        }
        assert!(s.has_lab_tail_fx());
        s.note_on(60, 108, 0.);
        let mut out = vec![0.; 48000];
        let mut right = vec![0.; n];
        for a in out.chunks_mut(n) {
            s.render(a, &mut right[..a.len()]);
        }
        s.panic();
        let mut zeroes = [0.; 4096];
        s.render(&mut zeroes, &mut [0.; 4096]);
        assert!(zeroes.iter().all(|&x| x == 0.));
        out
    }
    let a = render(83);
    let b = render(512);
    assert!(
        a.iter()
            .zip(&b)
            .all(|(x, y)| x.is_finite() && x.to_bits() == y.to_bits())
    );
    assert!(a.iter().any(|x| x.abs() > 0.01));
}

#[test]
fn native_arrangement_tail_tracks_bpm_and_preserves_dry_length() {
    let mut s = NativeSynthEngine::new(lab::preset(0), 48000);
    assert_eq!(s.lab_tail_frames(), 0);
    s.control_param(DELAY_SYNC, 1.);
    s.control_param(DELAY_FEEDBACK, 0.);
    s.control_param(DELAY_MIX, 0.25);
    s.set_tempo(120.);
    let fast = s.lab_tail_frames();
    s.set_tempo(60.);
    assert_eq!(s.lab_tail_frames() - fast, 96000);
    s.control_param(DELAY_FEEDBACK, 1.);
    assert_eq!(s.lab_tail_frames(), 30 * 48000);
    s.render(&mut [0.; 256], &mut [0.; 256]);
    s.control_param(DELAY_MIX, 0.);
    assert!(s.has_lab_tail_fx());
    s.render(&mut [0.; 256], &mut [0.; 256]);
    assert!(!s.has_lab_tail_fx());
}
