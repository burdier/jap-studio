//! Listen to actual sfizz output. The 400 Hz fixture repeats exactly every
//! 120 frames, so the amplitude of overlapping voices is unambiguous.
use super::{SamplerParams, SamplerSnapshot, SfizzEngine, tests::sine_asset};
use elevate::devices::sampler::{
    FADE_OUT, RELEASE, SUSTAIN,
    chop::{FIRST_KEY, Page, Playback},
};

fn voice(mut p: SamplerParams) -> SfizzEngine {
    p.sync_chop();
    let snapshot = SamplerSnapshot {
        live_hits: None,
        asset: sine_asset(400., 1.),
        params: p,
    };
    let mut engine = SfizzEngine::prepare(snapshot, 48_000).unwrap();
    engine.enable_freewheeling();
    engine
}

fn read(s: &mut SfizzEngine, ms: usize) -> Vec<f32> {
    let mut l = vec![0.; ms * 48];
    let mut r = vec![0.; l.len()];
    s.render(&mut l, &mut r);
    assert!(l.iter().chain(&r).all(|x| x.is_finite()));
    l
}

fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|s| s * s).sum::<f32>() / x.len() as f32).sqrt()
}

#[test]
fn offline_chop_renders_the_entire_streamed_tail_after_input_ends() {
    use crate::audio::piano::{PreparedArrangementVoice, VoiceSource};
    use elevate::musical::{midi::MidiMessage, model::InstrumentId};

    let mut params = SamplerParams::new_chop();
    params.chop.as_mut().unwrap().select_page(Page::Shot);
    params.sync_chop();
    let source = VoiceSource::Sampler(SamplerSnapshot {
        live_hits: None,
        asset: sine_asset(400., 2.),
        params,
    });
    let mut voice = PreparedArrangementVoice::prepare(InstrumentId(1), source, 48_000).unwrap();
    voice.live_midi(MidiMessage::NoteOn {
        note: 60,
        velocity: 110,
    });
    let mut block = [[0.; 2]; 480];
    voice.render_tail(&mut block);
    voice.finish_input();
    // A 10 ms trigger must keep sounding well past sfizz's initial preload.
    for i in 1..199 {
        voice.render_tail(&mut block);
        assert!(
            block.iter().any(|f| f[0].abs() > 0.02),
            "gap at {} ms",
            i * 10
        );
    }
    for _ in 0..10 {
        voice.render_tail(&mut block);
    }
    assert!(!voice.has_sampler_tail());
    assert!(block.iter().flatten().all(|x| x.abs() < 0.001));
}

#[test]
fn classic_holds_two_pitches_and_releases_just_one() {
    let mut s = voice(SamplerParams::chop_instrument());
    s.note_on(60, 100);
    s.note_on(72, 100);
    read(&mut s, 50);
    let both = read(&mut s, 50);
    s.note_off(60);
    read(&mut s, 50);
    let high = read(&mut s, 50);
    // Subtracting a half-period shift isolates the lower note.
    let low_level = |x: &[f32]| {
        let delta: Vec<_> = x.iter().zip(&x[60..]).map(|(a, b)| a - b).collect();
        rms(&delta)
    };
    assert!(low_level(&both) > 0.05);
    assert!(rms(&high) > 0.03 && low_level(&high) < 0.01);
    s.note_off(72);
    assert!(rms(&read(&mut s, 60)[48 * 40..]) < 0.001);
}

#[test]
fn retrig_replaces_a_louder_release_without_stealing_other_pads() {
    for page in [Page::Classic, Page::Slice] {
        let measure = |retrig, prior: Option<u8>| {
            let mut p = SamplerParams::new_chop();
            let c = p.chop.as_mut().unwrap();
            c.select_page(page);
            c.playback = Playback::Poly;
            c.retrig = retrig;
            c.replace([50.]);
            p.set(RELEASE, 2000.);
            let mut s = voice(p);
            if let Some(key) = prior {
                s.note_on(key, 127);
                read(&mut s, 25);
                s.note_off(key);
                read(&mut s, 25);
            }
            s.note_on(if page == Page::Slice { FIRST_KEY } else { 60 }, 45);
            rms(&read(&mut s, 75)[48 * 25..])
        };
        let key = if page == Page::Slice { FIRST_KEY } else { 60 };
        let single = measure(true, None);
        assert!(single > 0.01);
        assert!((measure(true, Some(key)) / single - 1.).abs() < 0.03);
        assert!(measure(false, Some(key)) > 1.5 * single);
        if page == Page::Slice {
            assert!(measure(true, Some(key + 1)) > 1.5 * single);
        }
    }
}

#[test]
fn mono_stops_at_the_cut_and_thru_plays_to_the_correct_outer_flag() {
    for reverse in [false, true] {
        for playback in [Playback::Mono, Playback::Thru] {
            let mut p = SamplerParams::new_chop();
            p.reverse = reverse;
            let c = p.chop.as_mut().unwrap();
            c.replace_regions(0., 100., 4);
            c.playback = playback;
            let mut s = voice(p);
            s.note_on(FIRST_KEY + 1, 120);
            read(&mut s, 10);
            s.note_off(FIRST_KEY + 1);
            let x = read(&mut s, 900);
            let audible = |ms: usize| rms(&x[ms * 48..(ms + 40) * 48]) > 0.01;
            assert!(audible(50));
            assert_eq!(audible(300), playback == Playback::Thru);
            assert_eq!(audible(550), playback == Playback::Thru && !reverse);
            assert!(!audible(800));
        }
    }
}

#[test]
fn sixty_fourth_pad_plays_and_the_next_key_is_silent() {
    let mut p = SamplerParams::new_chop();
    let c = p.chop.as_mut().unwrap();
    c.first_key = 60;
    c.replace_regions(0., 100., 64);
    let mut s = voice(p);
    s.note_on(123, 100);
    assert!(rms(&read(&mut s, 10)) > 0.03);
    read(&mut s, 25);
    s.note_on(124, 127);
    assert!(rms(&read(&mut s, 10)) < 0.001);
}

#[test]
fn one_shot_uses_its_own_fade_and_follows_the_transposed_duration() {
    for gate in [false, true] {
        let mut p = SamplerParams::new_chop();
        let c = p.chop.as_mut().unwrap();
        c.select_page(Page::Shot);
        c.gate = gate;
        c.shot_keytrack = true;
        p.set(SUSTAIN, 0.);
        p.set(RELEASE, 2000.);
        p.set(FADE_OUT, 20.);
        let mut s = voice(p);
        s.note_on(48, 110);
        assert!(rms(&read(&mut s, 40)) > 0.04);
        s.note_off(48);
        let tail = read(&mut s, 2100);
        assert_eq!(rms(&tail[48 * 1200..48 * 1300]) > 0.03, !gate);
        assert!(rms(&tail[48 * 2000..]) < 0.001);
    }
}

#[test]
fn only_a_mapped_live_attack_steals_the_audition_tail() {
    let token = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
    let make = || {
        let mut p = SamplerParams::new_chop();
        p.chop.as_mut().unwrap().replace_regions(0., 100., 2);
        let mut v = voice(p);
        v.attach_live_hits(token.clone());
        v
    };
    let mut audition = make();
    audition.note_on(FIRST_KEY, 105);
    read(&mut audition, 15);
    audition.note_off(FIRST_KEY);
    let mut transport = make();
    let mut export = make();
    export.enable_freewheeling();
    export.note_on(FIRST_KEY, 100);
    transport.note_on(127, 100);
    assert!(rms(&read(&mut audition, 60)) > 0.02);
    transport.note_on(FIRST_KEY + 1, 70);
    assert!(rms(&read(&mut audition, 50)[1200..]) < 0.001);
    assert!(rms(&read(&mut transport, 30)) > 0.02);
    assert!(rms(&read(&mut export, 30)) > 0.02);
    audition.note_on(FIRST_KEY, 96);
    assert!(rms(&read(&mut transport, 50)[1200..]) < 0.001);
    assert!(rms(&read(&mut audition, 30)) > 0.02);
}

#[test]
fn short_live_tap_in_one_callback_is_audible_and_never_gets_stuck() {
    for page in [Page::Classic, Page::Shot, Page::Slice] {
        let mut p = SamplerParams::chop_instrument();
        p.chop.as_mut().unwrap().select_page(page);
        p.chop.as_mut().unwrap().gate = true;
        let key = if page == Page::Slice { FIRST_KEY } else { 60 };
        let mut s = voice(p);
        s.note_on(key, 101);
        s.note_off(key);
        let hit = read(&mut s, 55);
        assert!(rms(&hit[..256]) > 0.02, "{page:?}");
        assert!(rms(&hit[1600..]) < 0.0001, "{page:?}");
        s.note_on(key, 105);
        s.note_off(key);
        s.note_on(key, 92);
        assert!(rms(&read(&mut s, 40)[1000..]) > 0.02, "{page:?}");
        s.cut();
        assert!(rms(&read(&mut s, 40)[1000..]) < 0.0001, "{page:?}");
    }
}

#[test]
fn offline_and_live_chop_use_the_same_interpolation() {
    let mut p = SamplerParams::chop_instrument();
    p.chop.as_mut().unwrap().select_page(Page::Shot);
    let mut live = voice(p.clone());
    let mut bounce = voice(p);
    bounce.enable_freewheeling();
    for s in [&mut live, &mut bounce] {
        s.note_on(65, 110);
    }
    let a = read(&mut live, 50);
    let b = read(&mut bounce, 50);
    assert!(rms(&a) > 0.01);
    assert!(a.iter().zip(b).all(|(x, y)| (*x - y).abs() < 0.00001));
}
