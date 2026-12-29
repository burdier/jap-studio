use super::*;
use crate::audio::effects::{ComponentEffect, compile_live};
use elevate::musical::fx::{FxEdit, FxNode};

fn native(id: &str) -> FxNode {
    FxNode::new(
        id,
        FxKind::Effect {
            plugin_id: TrackDevice::Hay {
                catalog_id: id.into(),
            },
            parameters: BTreeMap::new(),
        },
    )
}
fn wire(a: u8, x: u8, b: u8, y: u8) -> Cable {
    Cable(Pin(a, 0, x), Pin(b, 0, y))
}

#[test]
fn reversed_order_fanout_average_and_non_aligned_block() {
    let chain = FxChain::restore(vec![native("hay.utility"), native("hay.utility")]).unwrap();
    let w = Wiring(vec![
        wire(0, 0, 2, 1),
        wire(2, 1, 1, 0),
        wire(1, 0, OUTPUT, 1),
        wire(2, 1, OUTPUT, 0),
        wire(0, 1, OUTPUT, 0),
    ]);
    let plan = compile(
        &chain,
        &BTreeMap::new(),
        vec![Plan::Gain(0.25), Plan::Gain(2.)],
        &w,
    )
    .unwrap();
    let mut frames = vec![[0.25, -0.125]; 1541];
    plan.process(&mut frames, 48000);
    assert!(frames.iter().all(|&s| s == [0.1875, 0.125]));
}
#[test]
fn branch_alignment_is_sample_accurate_across_chunks() {
    let chain = FxChain::restore(vec![native("hay.utility")]).unwrap();
    let w = Wiring(vec![
        wire(0, 0, 1, 0),
        wire(0, 0, OUTPUT, 1),
        wire(1, 0, OUTPUT, 0),
    ]);
    let plan = compile(
        &chain,
        &BTreeMap::new(),
        vec![Plan::Delay(FxId(134), 553)],
        &w,
    )
    .unwrap();
    assert_eq!(plan.latency_samples(), 553);
    let mut frames = vec![[0.; 2]; 1027];
    frames[0][0] = 1.;
    plan.process(&mut frames, 48000);
    assert_eq!(frames[553], [1., 1.]);
    assert!(frames[..553].iter().all(|f| *f == [0.; 2]));
}
#[test]
fn local_key_reaches_hay_detector_through_meter_wrappers() {
    let node = native("hay.fx.compressor");
    let desc = elevate::scripting::audio_components::parse(include_str!(
        "../../../../assets/scripts/components/audio/compressor.lua"
    ))
    .unwrap();
    let effect = ComponentEffect::prepare(Arc::new(desc), 48000).unwrap();
    let instances = BTreeMap::from([(node.id, effect)]);
    let mut chain = FxChain::restore(vec![node]).unwrap();
    let w = Wiring(vec![
        wire(0, 0, 1, 0),
        Cable(Pin(0, 0, 1), Pin(1, 1, 0)),
        wire(1, 0, OUTPUT, 0),
    ]);
    chain.apply(FxEdit::Wiring(Some(w))).unwrap();
    let (plan, _) = compile_live(
        &chain,
        &BTreeMap::new(),
        &instances,
        &BTreeMap::new(),
        48000,
    )
    .unwrap();
    let mut frames = vec![[0.04, 0.99]; 4097];
    plan.process(&mut frames, 48000);
    assert!(frames[4096][0] > 0. && frames[4096][0] < 0.02);
    assert!(frames.iter().all(|s| s[1] == 0.));
}

#[test]
#[ignore = "requires a locally installed multibus VST3 and its class ID"]
fn real_aux_output_through_jap() {
    let path = std::env::var("JAP_TEST_VST_PATH").unwrap();
    let class_id = std::env::var("JAP_TEST_VST_CLASS").unwrap();
    let effect = Effect::load(std::path::Path::new(&path), &class_id, 48000).unwrap();
    let editor = effect.editor.clone();
    println!("{} buses {:?}", effect.name, effect.buses);
    let aux = effect.buses[1]
        .iter()
        .find(|b| b.index > 0)
        .expect("choose an effect with auxiliary outputs")
        .index;
    let vst = FxNode::new(
        "vst",
        FxKind::Effect {
            plugin_id: TrackDevice::Vst3 { class_id },
            parameters: BTreeMap::new(),
        },
    );
    let effects = BTreeMap::from([(vst.id, effect)]);
    let util = native("hay.utility");
    let mut chain = FxChain::restore(vec![vst, util]).unwrap();
    let w = Wiring(vec![
        wire(0, 0, 1, 0),
        wire(0, 1, 1, 1),
        Cable(Pin(1, aux, 0), Pin(2, 0, 1)),
        wire(2, 1, OUTPUT, 1),
        wire(1, 0, OUTPUT, 0),
    ]);
    chain.apply(FxEdit::Wiring(Some(w))).unwrap();
    let (plan, _) =
        compile_live(&chain, &effects, &BTreeMap::new(), &BTreeMap::new(), 48000).unwrap();
    let mut audio: Vec<_> = (0..48001)
        .map(|i| [if i % 4096 == 0 { 0.7 } else { 0. }, 0.])
        .collect();
    plan.process(&mut audio, 48000);
    let peak = audio.iter().map(|s| s[1].abs()).fold(0_f32, f32::max);
    println!("aux to right peak {peak}");
    assert!(peak > 1e-6 && audio.iter().flatten().all(|v| v.is_finite()) && !plan.failed());
    drop(plan);
    drop(effects);
    editor.wait_for_shutdown();
}

#[test]
fn unplugged_container_still_meters_input_but_never_reaches_output() {
    let node = FxNode::new("Container", FxKind::SerialChain { children: vec![] });
    let id = node.id;
    let mut chain = FxChain::restore(vec![node]).unwrap();
    let mut w = Wiring(vec![wire(0, 0, 1, 0), wire(0, 1, 1, 1)]);
    for connected in 0..=2 {
        chain.apply(FxEdit::Wiring(Some(w.clone()))).unwrap();
        let (plan, mut bank) = compile_live(
            &chain,
            &BTreeMap::new(),
            &BTreeMap::new(),
            &BTreeMap::new(),
            48000,
        )
        .unwrap();
        let mut frames = vec![[0.2, -0.3]; 1541];
        plan.process(&mut frames, 48000);
        bank.poll(0.);
        let expected = match connected {
            0 => [0., 0.],
            1 => [0.2, 0.],
            _ => [0.2, -0.3],
        };
        assert!(frames.iter().all(|&s| s == expected));
        assert_eq!(bank.rack.read().0.peak, [0.2, 0.3]);
        assert_eq!(bank.devices[&id].read().1.peak, [0.2, 0.3]);
        assert_eq!(bank.rack.read().1.peak, expected.map(f32::abs));
        if connected < 2 {
            w.0.push(wire(1, connected, OUTPUT, connected));
        }
    }
}

#[test]
fn partially_wired_mix_finishes_with_the_output_not_an_unrelated_branch() {
    let chain = FxChain::restore(vec![native("hay.utility"), native("hay.utility")]).unwrap();
    let w = Wiring(vec![
        wire(0, 0, OUTPUT, 0),
        wire(0, 1, 1, 1),
        wire(2, 0, OUTPUT, 0),
    ]);
    let plan = compile(
        &chain,
        &BTreeMap::new(),
        vec![Plan::Gain(2.), Plan::Gain(3.)],
        &w,
    )
    .unwrap();
    let mut frames = [[0.25, 0.5]; 512];
    plan.process(&mut frames, 48000);
    assert!(frames.iter().all(|&s| s == [0.25, 0.]));
}

#[test]
fn no_cables_means_silence_even_without_effects() {
    let mut chain = FxChain::restore(vec![]).unwrap();
    chain
        .apply(FxEdit::Wiring(Some(Wiring::default())))
        .unwrap();
    let (plan, _) = compile_live(
        &chain,
        &BTreeMap::new(),
        &BTreeMap::new(),
        &BTreeMap::new(),
        48000,
    )
    .unwrap();
    let mut frames = [[0.5, -0.5]; 513];
    plan.process(&mut frames, 48000);
    assert!(frames.iter().all(|&s| s == [0., 0.]));
}

#[test]
#[ignore = "requires a local VST3 effect and expected input/output/key counts"]
fn real_vst_port_layout() {
    let path = std::env::var("JAP_TEST_VST_PATH").unwrap();
    let class_id = std::env::var("JAP_TEST_VST_CLASS").unwrap();
    let effect = Effect::load(std::path::Path::new(&path), &class_id, 48000).unwrap();
    let editor = effect.editor.clone();
    let [ins, outs] = &effect.buses;
    println!("{} buses {:?}", effect.name, effect.buses);
    let actual = format!(
        "{},{},{}",
        ins.len(),
        outs.len(),
        u8::from(effect.has_sidechain())
    );
    drop(effect);
    editor.wait_for_shutdown();
    assert_eq!(actual, std::env::var("JAP_TEST_VST_EXPECT").unwrap());
}

#[test]
fn lab_drive_env_jack_modulates_the_live_fx_plan_and_rejects_a_main_cable() {
    let render = |connect: bool| {
        use elevate::scripting::audio_components::parse;
        let follower = native("hay.fx.lab440_follower");
        let drive = native("hay.fx.lab_drive");
        let component =
            |source| ComponentEffect::prepare(Arc::new(parse(source).unwrap()), 48000).unwrap();
        let a = component(include_str!(
            "../../../../assets/scripts/components/audio/lab440_follower.lua"
        ));
        let b = component(include_str!(
            "../../../../assets/scripts/components/audio/lab_drive.lua"
        ));
        let instances = BTreeMap::from([(follower.id, a), (drive.id, b.clone())]);
        let mut chain = FxChain::restore(vec![follower, drive]).unwrap();
        let layout = Layout::new(&chain, &BTreeMap::new());
        assert_eq!(layout.buses[1][0][1].name, "Drive CV");
        let mut wires = layout.serial();
        let mut invalid = wires.clone();
        invalid.0.push(Cable(Pin(1, 0, 0), Pin(2, 1, 0)));
        assert!(layout.check(&invalid).is_err());
        if connect {
            wires.0.push(Cable(Pin(1, 1, 0), Pin(2, 1, 0)));
        }
        layout.check(&wires).unwrap();
        chain.apply(FxEdit::Wiring(Some(wires))).unwrap();
        let (plan, _) = compile_live(
            &chain,
            &BTreeMap::new(),
            &instances,
            &BTreeMap::new(),
            48000,
        )
        .unwrap();
        let mut input: Vec<_> = (0..4891)
            .map(|n| [(n as f32 * 0.12).sin() * 0.3, 0.])
            .collect();
        plan.process(&mut input, 48000);
        assert_eq!(b.monitor_value() > 0.05, connect);
        assert!(input.iter().all(|f| f[1] == 0.));
        input
    };
    assert_ne!(render(true), render(false));
}
