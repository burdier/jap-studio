use super::*;
use crate::audio::effects::{ComponentEffect, compile_live, ports::Layout};
use std::collections::BTreeMap;

fn audio(
    bank: &LuaComponents,
    chain: &FxChain,
    frames: &[[f32; 2]],
    rate: u32,
    block: usize,
) -> Vec<[f32; 2]> {
    let mut instances = BTreeMap::new();
    for node in chain.nodes() {
        let FxKind::Effect {
            plugin_id: TrackDevice::Hay { catalog_id },
            parameters,
        } = &node.kind
        else {
            panic!()
        };
        let fx = ComponentEffect::prepare(bank.registry[catalog_id].clone(), rate).unwrap();
        for (&id, &value) in parameters {
            fx.set(id, value).unwrap();
        }
        instances.insert(node.id, fx);
    }
    let (plan, _) =
        compile_live(chain, &BTreeMap::new(), &instances, &BTreeMap::new(), rate).unwrap();
    let mut out = frames.to_vec();
    for chunk in out.chunks_mut(block) {
        plan.process(chunk, rate);
    }
    assert!(out.iter().flatten().all(|x| x.is_finite()));
    out
}

#[test]
fn lab440_auto_filter_roundtrip_matches_insert_and_unplugging_changes_the_sound() {
    let bank = LuaComponents::new();
    let chain = factory(&bank, &Source::Rack(Recipe::AutoFilter)).unwrap();
    let data = elevate::project::encode_chain_preset(&chain).unwrap();
    let modular = elevate::project::decode_chain_preset(&data).unwrap();
    assert_eq!(modular.wiring(), chain.wiring());
    let single = FxChain::restore(vec![
        device(&bank, "hay.fx.lab440_auto_filter", &[]).unwrap(),
    ])
    .unwrap();
    let mut fixed = modular.clone();
    fixed.apply(FxEdit::Wiring(None)).unwrap();
    let layout = Layout::new(&modular, &BTreeMap::new());
    for c in [
        Cable(Pin(1, 1, 0), Pin(OUTPUT, 0, 0)),
        Cable(Pin(INPUT, 0, 0), Pin(2, 1, 0)),
    ] {
        assert_eq!(layout.check(&Wiring(vec![c])).unwrap_err(), "ports.cv");
    }
    for rate in [44100, 48000, 96000] {
        let hit: Vec<_> = (0..16511)
            .map(|i| {
                let t = (i % 4096) as f32 / rate as f32;
                let x = 0.65 * (-t * 50.).exp() * (t * std::f32::consts::TAU * 2100.).sin();
                [x, 0.]
            })
            .collect();
        let actual = audio(&bank, &modular, &hit, rate, 1133);
        let insert = audio(&bank, &single, &hit, rate, 127);
        let closed = audio(&bank, &fixed, &hit, rate, 256);
        assert_eq!(actual, insert);
        assert!(actual.iter().all(|f| f[1] == 0.));
        let energy = |v: &[[f32; 2]]| v.iter().map(|f| f[0] * f[0]).sum::<f32>();
        assert!(energy(&actual) > energy(&closed) * 10.);
        let dry = FxChain::restore(vec![
            device(&bank, "hay.fx.lab440_auto_filter", &[(4, 0.)]).unwrap(),
        ])
        .unwrap();
        assert_eq!(audio(&bank, &dry, &hit, rate, 512), hit);
    }
}
#[test]
fn lab440_devices_are_block_invariant_and_silent_on_silence() {
    let bank = LuaComponents::new();
    let src: Vec<_> = (0..3097)
        .map(|i| [(i as f32 * 0.08).sin() * 0.3, -0.07])
        .collect();
    for (key, _) in bank
        .registry
        .iter()
        .filter(|(k, _)| k.starts_with("hay.fx.lab440_"))
    {
        let chain = FxChain::restore(vec![device(&bank, key, &[]).unwrap()]).unwrap();
        let a = audio(&bank, &chain, &src, 48000, 64);
        assert_eq!(a, audio(&bank, &chain, &src, 48000, 1023), "{key}");
        assert_eq!(
            audio(&bank, &chain, &[[0.; 2]; 1024], 48000, 128),
            vec![[0.; 2]; 1024],
            "{key}"
        );
    }
}

#[test]
fn lab440_control_only_slew_and_cap_osc_follow_a_gate_without_leaking_input() {
    let bank = LuaComponents::new();
    let mut patch = FxChain::restore(vec![
        device(&bank, "hay.fx.lab440_rc_env", &[]).unwrap(),
        device(&bank, "hay.fx.lab440_slew", &[]).unwrap(),
        device(&bank, "hay.fx.lab440_cap_osc", &[(3, 100.)]).unwrap(),
    ])
    .unwrap();
    let wires = Wiring(vec![
        Cable(Pin(INPUT, 0, 1), Pin(1, 0, 0)),
        Cable(Pin(1, 1, 0), Pin(2, 1, 0)),
        Cable(Pin(2, 1, 0), Pin(3, 1, 0)),
        Cable(Pin(3, 0, 0), Pin(OUTPUT, 0, 0)),
        Cable(Pin(3, 0, 1), Pin(OUTPUT, 0, 1)),
    ]);
    patch.apply(FxEdit::Wiring(Some(wires))).unwrap();
    let mut hit = vec![[0., 0.]; 5000];
    hit[200..].fill([0., 0.5]);
    let out = audio(&bank, &patch, &hit, 48000, 256);
    assert!(out[..200].iter().all(|&x| x == [0.; 2]));
    assert!(out.iter().all(|f| f[0] == f[1]));
    assert!(out.iter().any(|f| f[0] > 0.1) && out.iter().any(|f| f[0] < -0.1));
}

#[test]
fn lab440_external_key_sweeps_in_both_directions_without_entering_the_mix() {
    let bank = LuaComponents::new();
    let render = |amount, key| {
        let mut patch = FxChain::restore(vec![
            device(
                &bank,
                "hay.fx.lab440_auto_filter",
                &[(0, 1800.), (2, amount)],
            )
            .unwrap(),
        ])
        .unwrap();
        let wires = Wiring(vec![
            Cable(Pin(INPUT, 0, 0), Pin(1, 0, 0)),
            Cable(Pin(INPUT, 0, 1), Pin(1, 1, 1)),
            Cable(Pin(1, 0, 0), Pin(OUTPUT, 0, 0)),
            Cable(Pin(1, 0, 1), Pin(OUTPUT, 0, 1)),
        ]);
        patch.apply(FxEdit::Wiring(Some(wires))).unwrap();
        let src: Vec<_> = (0..8192)
            .map(|i| [(i as f32 * 0.35).sin() * 0.1, key])
            .collect();
        let out = audio(&bank, &patch, &src, 48000, 125);
        assert!(out.iter().all(|f| f[1] == 0.));
        out[2048..].iter().map(|f| f[0] * f[0]).sum::<f32>()
    };
    let dry_key = render(4., 0.);
    assert!(render(4., 0.8) > dry_key * 2.);
    assert!(render(-4., 0.8) < dry_key * 0.1);
}

#[test]
fn lab_drive_dynamic_reloads_its_cv_patch_and_all_controls() {
    let bank = LuaComponents::new();
    let chain = factory(&bank, &Source::Rack(Recipe::DynamicDrive)).unwrap();
    let data = elevate::project::encode_chain_preset(&chain).unwrap();
    let mut copy = elevate::project::decode_chain_preset(&data).unwrap();
    assert_eq!(chain.wiring(), copy.wiring());
    assert_eq!(chain.nodes()[1].kind, copy.nodes()[1].kind);
    let hit: Vec<_> = (0..8192)
        .map(|i| [0.6 * (i as f32 * 0.19).sin(), 0.])
        .collect();
    let envelope = audio(&bank, &chain, &hit, 48000, 256);
    assert_eq!(envelope, audio(&bank, &copy, &hit, 48000, 113));
    copy.apply(FxEdit::Wiring(None)).unwrap();
    let fixed = audio(&bank, &copy, &hit, 48000, 256);
    assert!(
        envelope
            .iter()
            .zip(fixed)
            .any(|(a, b)| (a[0] - b[0]).abs() > 0.01)
    );
    assert!(envelope.iter().all(|f| f[1] == 0.));
}
