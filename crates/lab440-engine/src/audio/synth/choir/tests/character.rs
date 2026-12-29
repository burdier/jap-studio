use super::{NativeSynthEngine, choir, run};

fn solo(first: usize, character: f32, propagation: f32) -> NativeSynthEngine {
    let mut p = choir::preset(4);
    p.distance = 0.;
    p.motion = 0.;
    p.voice.noise_level = 0.;
    p.voice.osc_a_detune = 0.;
    p.set_param_normalized(
        choir::FIRST_VOICE,
        first as f32 / (choir::MAX_SINGERS - 1) as f32,
    );
    p.set_param_normalized(choir::CHARACTER, character);
    p.set_param_normalized(choir::PROPAGATION, propagation);
    let mut e = NativeSynthEngine::new(p, 48000);
    e.note_on(57, 92, 0.);
    e
}

#[test]
fn profiles_have_distinct_timbres_at_the_same_pitch_on_both_paths() {
    for mix in [0., 1.] {
        let mut reference_phase = None;
        let mut previous: Vec<Vec<f32>> = Vec::new();
        for i in 0..choir::MAX_SINGERS {
            let mut e = solo(i, 1., mix);
            run(&mut e, 16800);
            let mut audio = run(&mut e, 4096);
            let v = e.voices.iter().find(|v| v.active).unwrap();
            let phase = v.choir.people[0].phase;
            assert_eq!(phase, *reference_phase.get_or_insert(phase));
            // Remove loudness as a cue. Moving the selector must change more
            // than gain, even with breath, detune and vibrato switched off.
            let norm = audio.iter().map(|x| x * x).sum::<f32>().sqrt();
            assert!(norm > 0.001);
            audio.iter_mut().for_each(|x| *x /= norm);
            for other in &previous {
                let diff = audio
                    .iter()
                    .zip(other)
                    .map(|(x, y)| (x - y).powi(2))
                    .sum::<f32>();
                assert!(diff > 0.001, "indistinct seat {i} at mix {mix}");
            }
            previous.push(audio);
        }
    }
}

#[test]
fn zero_character_bypasses_the_cast_until_enabled_on_a_held_note() {
    let mut a = solo(0, 0., 0.35);
    let mut b = solo(13, 0., 0.35);
    assert_eq!(run(&mut a, 12000), run(&mut b, 12000));
    for e in [&mut a, &mut b] {
        e.control_param_normalized(choir::CHARACTER, 1.);
    }
    assert_ne!(run(&mut a, 4800), run(&mut b, 4800));
}

#[test]
fn changing_people_mid_vowel_is_block_independent() {
    let mut a = solo(0, 1., 0.35);
    let mut b = solo(0, 1., 0.35);
    for i in 0..choir::MAX_SINGERS {
        for e in [&mut a, &mut b] {
            e.control_param_normalized(
                choir::FIRST_VOICE,
                i as f32 / (choir::MAX_SINGERS - 1) as f32,
            );
        }
        let whole = run(&mut a, 2048);
        let chunks: Vec<_> = (0..16).flat_map(|_| run(&mut b, 128)).collect();
        assert_eq!(whole, chunks);
    }
}

#[test]
fn a_firm_and_an_airy_voice_keep_their_roles_across_new_attacks() {
    let mut firm = solo(1, 1., 0.);
    let mut airy = solo(3, 1., 0.);
    for key in [48, 60, 64, 60, 57] {
        let sing = |e: &mut NativeSynthEngine| {
            e.panic();
            e.note_on(key, 95, 0.);
            run(e, 24000);
            e.voices.iter().find(|v| v.active).unwrap().choir.people[0].current
        };
        let a = sing(&mut firm);
        let b = sing(&mut airy);
        assert!(a.effort > b.effort && a.air < b.air);
    }
}
