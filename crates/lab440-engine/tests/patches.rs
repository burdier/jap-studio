//! The two plugin formats and Jap must speak the same patch and MIDI language.
use lab440_engine::{
    Engine, PARAMS, PRESETS, State, audio::synth::NativeSynthEngine, devices::lab440 as lab,
};

#[test]
fn every_program_survives_host_recall_and_matches_jap() {
    let mut plugin = Engine::new(48_000);
    for (index, name) in PRESETS.iter().enumerate() {
        plugin.set_param(0, index as f64 / (PRESETS.len() - 1) as f64);
        let bytes = plugin.state().encode();
        let restored = State::decode(&bytes).expect(name);
        plugin.set_param(lab::CUTOFF.into(), 0.);
        plugin.set_state(restored);
        plugin.reset();
        let params = lab::preset(index);
        for spec in &PARAMS[1..] {
            assert_eq!(
                restored.get(spec.id) as f32,
                params.get_param(spec.id as u16),
                "{name} {}",
                spec.name
            );
        }
        let mut jap = NativeSynthEngine::new(params, 48_000);
        for event in [
            [0x90, 48, 100],
            [0x90, 63, 87],
            [0xe0, 32, 70],
            [0x80, 48, 0],
            [0x80, 63, 0],
        ] {
            let [cmd, a, b] = event;
            plugin.midi(cmd, a, b);
            jap.midi(cmd, a, b);
            let mut l = [0.; 257];
            let mut r = l;
            let mut x = l;
            let mut y = l;
            jap.render(&mut l, &mut r);
            plugin.render(&mut x, &mut y);
            for i in 0..l.len() {
                assert_eq!(
                    [l[i], r[i]].map(f32::to_bits),
                    [x[i], y[i]].map(f32::to_bits),
                    "{name} {event:?} sample {i}"
                );
            }
        }
    }
}

#[test]
fn reject_bad_state_and_nonfinite_automation() {
    let mut state = State::default();
    let bytes = state.encode();
    for len in 0..bytes.len() {
        assert!(State::decode(&bytes[..len]).is_none());
    }
    for i in [0, 4, 7] {
        let mut bad = bytes;
        bad[i] = 255;
        assert!(State::decode(&bad).is_none());
    }
    for v in [f32::NAN, f32::NEG_INFINITY, f32::INFINITY, -1., 1.1] {
        let mut bad = bytes;
        bad[8..12].copy_from_slice(&v.to_le_bytes());
        assert!(State::decode(&bad).is_none());
    }
    for p in PARAMS {
        state.set(p.id, f64::NAN);
        assert_eq!(PARAMS.iter().filter(|other| other.id == p.id).count(), 1);
    }
    assert_eq!(bytes, state.encode());
}
