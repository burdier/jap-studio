//! Listen through the public native-instrument path, including timeline notes.
use lab440_engine::{
    audio::synth::{NativeSynthEngine, NoteAction},
    devices::synth::guitar as g,
};

fn render(e: &mut NativeSynthEngine, frames: usize, block: usize) -> Vec<f32> {
    let mut left = vec![0.; frames];
    let mut right = left.clone();
    for (l, r) in left.chunks_mut(block).zip(right.chunks_mut(block)) {
        e.render(l, r);
    }
    assert!(
        left.iter()
            .chain(&right)
            .all(|x| x.is_finite() && x.abs() <= 1.)
    );
    left
}

#[test]
fn preview_clock_survives_uneven_blocks_and_wraps() {
    for funk in [0., 1.] {
        let mut p = g::preset();
        p.motion = funk;
        let mut a = NativeSynthEngine::new(p.clone(), 44100);
        let mut b = NativeSynthEngine::new(p, 44100);
        for e in [&mut a, &mut b] {
            e.control_param(g::PLAY, 1.);
        }
        let x = render(&mut a, 220500, 103);
        let y = render(&mut b, 220500, 1024);
        assert!(x[211680..].iter().any(|v| v.abs() > 0.01));
        assert_eq!(x.iter().zip(&y).filter(|(a, b)| a != b).count(), 0);
        a.control_param(g::MUTE, 0.);
        assert_eq!(a.active_voices(), 0);
        assert!(render(&mut a, 8192, 128).iter().all(|v| *v == 0.));
    }
}

#[test]
fn capo_transposes_live_and_scheduled_notes_together() {
    for (fret, hz) in [(0, 329.628_f32), (5, 440.), (12, 659.255)] {
        let mut p = g::preset();
        p.shape = fret as f32 / 12.;
        let mut a = NativeSynthEngine::new(p.clone(), 48000);
        let mut b = NativeSynthEngine::new(p, 48000);
        a.midi(0x90, 64, 100);
        b.scheduled_mpe(
            (Some(1), 12),
            64,
            NoteAction::On {
                velocity: 100,
                pan: 0,
                pressure: 0,
                slide: 64,
                cents: None,
            },
        );
        let x = render(&mut a, 24000, 256);
        let y = render(&mut b, 24000, 256);
        assert!(x == y);
        let power = |f: f32| {
            let mut sum = (0., 0.);
            for (i, &s) in x[5000..].iter().enumerate() {
                let (sin, cos) = (std::f32::consts::TAU * i as f32 * f / 48000.).sin_cos();
                sum.0 += s * cos;
                sum.1 += s * sin;
            }
            sum.0 * sum.0 + sum.1 * sum.1
        };
        let at = power(hz);
        assert!(
            at > 1. && at > power(hz * 1.05946) * 5. && at > power(hz / 1.05946) * 5.,
            "fret {fret} power {at}"
        );
        b.scheduled_mpe((Some(1), 12), 64, NoteAction::Off);
        b.panic();
        assert!(render(&mut b, 1024, 64).iter().all(|s| *s == 0.));
    }
}

#[test]
fn midi_fits_the_neck_and_releases_the_original_key() {
    for capo in [0, 5, 12] {
        let mut p = g::preset();
        p.shape = capo as f32 / 12.;
        let mut e = NativeSynthEngine::new(p, 48000);
        let trace = e.lfo_trace();
        for note in [0, 36, 39, 40, 64, 88, 96, 127] {
            e.midi(0x93, note, 98);
            let signal = render(&mut e, 4096, 127);
            assert!(signal.iter().any(|v| v.abs() > 0.001));
            let frets = trace.guitar_frets();
            assert_eq!(frets.iter().flatten().count(), 1);
            let string = frets.iter().position(Option::is_some).unwrap();
            let fret = frets[string].unwrap();
            assert!(fret + capo <= 24);
            assert_eq!((g::OPEN[string] + fret) % 12, note % 12);
            e.midi(0x83, note, 0);
            render(&mut e, 128, 128);
            assert_eq!(trace.guitar_frets(), [None; 6]);
        }
    }
}

#[test]
fn repeated_notes_repluck_the_same_string_and_pedal_holds_a_chord() {
    let mut e = NativeSynthEngine::new(g::preset(), 48000);
    let trace = e.lfo_trace();
    e.midi(0x90, 64, 96);
    let first = render(&mut e, 4096, 128);
    let frets = trace.guitar_frets();
    e.midi(0x90, 64, 0);
    render(&mut e, 128, 128);
    e.midi(0x90, 64, 96);
    let second = render(&mut e, 4096, 128);
    assert_eq!(frets, trace.guitar_frets());
    assert!(first != second);
    e.midi(0xb0, 64, 127);
    e.midi(0x90, 60, 96);
    e.midi(0x90, 67, 96);
    for n in [60, 64, 67] {
        e.midi(0x80, n, 0);
    }
    render(&mut e, 256, 128);
    assert_eq!(trace.guitar_frets().iter().flatten().count(), 3);
    e.midi(0xb0, 64, 0);
    render(&mut e, 256, 128);
    assert_eq!(trace.guitar_frets(), [None; 6]);
}

#[test]
fn steel_pick_contact_precedes_the_note_and_can_be_interrupted() {
    for rate in [44100, 48000, 96000] {
        let mut e = NativeSynthEngine::new(g::preset(), rate);
        let ms = rate as usize / 1000;
        let power = |x: &[f32]| x.iter().map(|s| s * s).sum::<f32>() / x.len() as f32;
        e.midi(0x90, 50, 90);
        let contact = render(&mut e, ms * 2, 37);
        let attack = render(&mut e, ms * 20, 113);
        assert!(power(&contact) > 1e-10);
        assert!(power(&attack) > 10. * power(&contact));
        let mut short = NativeSynthEngine::new(g::preset(), rate);
        short.midi(0x90, 50, 90);
        assert_eq!(render(&mut short, ms * 2, 64), contact);
        short.midi(0x80, 50, 0);
        let tail = render(&mut short, ms * 20, 113);
        assert!(power(&tail) < power(&attack) * 0.01);
    }
}
