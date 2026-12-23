//! Golden reference is the same DSP clocked through every sample, including rests.
use elevate::{
    ParameterId, Primitive, ProcessSpec,
    primitives::{compressor, echo, limiter, reverb},
};

struct Pair<P>(P, P);
impl<P: Primitive> Pair<P> {
    fn set(&mut self, id: ParameterId, value: f32) {
        for p in [&mut self.0, &mut self.1] {
            p.set_parameter(id, value).unwrap();
        }
    }

    fn compare(&mut self, input: &[[f32; 2]], key: Option<&[[f32; 2]]>) -> (bool, f32) {
        let mut reference = input.to_vec();
        let mut actual = reference.clone();
        self.0.process_sidechain(&mut reference, key);
        let slept = key.is_none()
            && input.iter().all(|f| *f == [0.; 2])
            && self.1.process_silence(input.len());
        if !slept {
            self.1.process_sidechain(&mut actual, key);
        }
        let mut peak = 0f32;
        for (i, (a, b)) in actual.iter().zip(reference).enumerate() {
            assert_eq!(
                a.map(f32::to_bits),
                b.map(f32::to_bits),
                "{} frame {i}",
                self.0.info().name
            );
            peak = peak.max(a[0].abs()).max(a[1].abs());
        }
        assert_eq!(
            self.0.gain_reduction_db().to_bits(),
            self.1.gain_reduction_db().to_bits()
        );
        (slept, peak)
    }

    fn rest(&mut self, count: usize) -> (usize, f32) {
        let mut asleep = 0;
        let mut peak = 0f32;
        for n in [127, 512, 73, 256, 91].into_iter().cycle().take(count) {
            let (slept, amp) = self.compare(&[[0.; 2]; 512][..n], None);
            if slept {
                asleep += n;
            }
            peak = peak.max(amp);
        }
        (asleep, peak)
    }
}

#[test]
fn echo_preserves_modulation_delayed_hits_and_tempo_across_sleep() {
    let new = || echo::Echo::new(ProcessSpec::new(48000.).unwrap());
    let mut pair = Pair(new(), new());
    pair.set(echo::SYNC, 1.);
    pair.set(echo::FEEDBACK, 0.);
    assert!(pair.rest(72).0 > 0);
    for p in [&mut pair.0, &mut pair.1] {
        p.set_tempo_bpm(91.);
    }
    pair.rest(58);
    pair.compare(&[[0.7, -0.53]], None);
    assert_eq!(pair.rest(40), (0, 0.));
    let (slept, peak) = pair.rest(2024);
    assert!(slept > 0 && peak > 0.001);
    pair.set(echo::FEEDBACK, 72.);
    pair.set(echo::MODE, 1.);
    pair.compare(&[[0.5, 0.9]], None);
    assert!(pair.rest(390).1 > 0.001);
}

#[test]
fn freeze_retains_energy_through_silent_input_then_drains_and_wakes() {
    let new = || reverb::Reverb::new(ProcessSpec::new(44100.).unwrap());
    let mut pair = Pair(new(), new());
    pair.set(reverb::PREDELAY_MS, 200.);
    pair.set(reverb::DECAY_S, 0.3);
    assert!(pair.rest(8).0 > 0);
    pair.compare(&[[0.8, -0.4]], None);
    assert_eq!(pair.rest(36), (0, 0.));
    assert!(pair.rest(22).1 > 0.);
    pair.set(reverb::FREEZE, 1.);
    let (slept, peak) = pair.rest(600);
    assert!(slept == 0 && peak > 0.0001);
    pair.set(reverb::FREEZE, 0.);
    assert!(pair.rest(1600).0 > 0);
    pair.compare(&[[0.6, 0.6]], None);
    assert!(pair.rest(120).1 > 0.);
}

#[test]
fn late_lookahead_change_release_hold_and_sidechain_match_always_on() {
    for rate in [44100., 48000., 96000.] {
        let spec = ProcessSpec::new(rate).unwrap();
        let new = || compressor::Compressor::new(spec);
        let mut c = Pair(new(), new());
        c.set(compressor::HOLD, 15.);
        c.set(compressor::LINK, 23.);
        c.set(compressor::LOOKAHEAD, 1.);
        c.compare(&[[1., 0.3]; 378], None);
        c.rest(1);
        c.set(compressor::LOOKAHEAD, 12.);
        assert!(c.rest(980).0 > 0);
        c.set(compressor::AUTO_RELEASE, 1.);
        c.set(compressor::MODE, 2.);
        c.compare(&[[0.; 2]; 254], Some(&[[0.89, -0.48]; 254]));
        c.compare(&[[0.5, -0.17]; 511], None);
        c.rest(81);

        let new = || limiter::Limiter::new(spec);
        let mut l = Pair(new(), new());
        l.set(limiter::RELEASE, 900.);
        l.compare(&[[2.4, -1.7]; 301], None);
        l.set(limiter::LOOKAHEAD, 2.);
        let (slept, peak) = l.rest(37);
        assert!(slept > 0 && peak > 0.);
        l.set(limiter::RELEASE, 27.);
        l.rest(30);
        l.compare(&[[0.3, -1.]; 511], None);
        l.rest(28);
    }
}
