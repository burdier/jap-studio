use super::Coopiano;
use crate::audio::effects::{CrossoverHistory, Rack, Routing, compile_live};
use elevate::musical::{
    fx::{FxChain, FxKind, FxNode},
    track::TrackDevice,
};

// Same room and piano in both passes. Only the analysis mode changes.
fn render(lufs: bool) -> (Vec<[f32; 2]>, f64) {
    let mut piano = Coopiano::new(48000, 64).unwrap();
    let node = FxNode::new(
        "Room",
        FxKind::Effect {
            plugin_id: TrackDevice::Hay {
                catalog_id: "hey.convolver".into(),
            },
            parameters: [(0, 0.), (1, 1.), (2, 0.18), (3, 0.), (4, 24.), (5, 0.75)].into(),
        },
    );
    let id = node.id;
    let chain = FxChain::restore(vec![node]).unwrap();
    let (plan, mut bank) = compile_live(
        &chain,
        &Default::default(),
        &Default::default(),
        &Default::default(),
        48000,
    )
    .unwrap();
    let route = Routing::new();
    route.set(Some(Rack::new(plan, 48000)), 48000);
    let mut history = CrossoverHistory::new();
    bank.enable_lufs(lufs);
    let mut audio = vec![[0.; 2]; 48000 * 4];
    let start = std::time::Instant::now();
    for (block, frames) in audio.chunks_exact_mut(256).enumerate() {
        let beat = block * 256 / 24000;
        if block * 256 % 24000 < 256 {
            for key in [48, 60, 64, 67] {
                if beat > 0 {
                    piano.midi(0x80, key + [0, 5, 7, 0][(beat - 1) % 4], 0);
                }
                piano.midi(0x90, key + [0, 5, 7, 0][beat % 4], 85);
            }
        }
        let (mut left, mut right) = ([0.; 256], [0.; 256]);
        piano.render(&mut left, &mut right);
        for (i, frame) in frames.iter_mut().enumerate() {
            *frame = [left[i], right[i]];
        }
        route.process_timed(frames, None, &mut history);
    }
    let elapsed = start.elapsed().as_secs_f64();
    bank.poll(0.);
    let (i, o) = bank.devices[&id].read();
    assert!(i.rms > 0. && o.rms > 0.);
    assert_eq!(i.change(o, true).is_some(), lufs);
    if lufs {
        let mut reference = ebur128::EbuR128::new(2, 48000, ebur128::Mode::S).unwrap();
        reference.add_frames_f32(audio.as_flattened()).unwrap();
        assert!((reference.loudness_shortterm().unwrap() - o.lufs.unwrap() as f64).abs() < 0.01);
    }
    (audio, elapsed)
}

#[test]
fn choppin_convolver_lufs_is_passive() {
    let (rms, _) = render(false);
    let (lufs, _) = render(true);
    assert!(
        rms.as_flattened()
            .iter()
            .zip(lufs.as_flattened())
            .all(|(a, b)| a.to_bits() == b.to_bits())
    );
}

#[test]
#[ignore = "release timing, run alone on a pinned core"]
fn benchmark_lufs() {
    for n in 0..16 {
        let a = n % 2 == 0;
        let (_, t) = render(a);
        let (_, u) = render(!a);
        let (rms, lufs) = if a { (u, t) } else { (t, u) };
        println!("run {n} rms {rms:.7} lufs {lufs:.7}");
    }
}
