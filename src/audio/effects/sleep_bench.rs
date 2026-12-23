//! End-to-end A/B through the live rack, including its meter taps.
//! Run with --release -- sleep_bench --include-ignored --nocapture --test-threads=1.
use super::{
    ComponentEffect, CrossoverHistory, Rack, Routing, SLEEP_DISABLED, SidechainInputs,
    TransportContext, compile_live,
};
use elevate::{
    musical::{
        fx::{FxChain, FxEdit, FxKind, FxNode, FxPlacement, SidechainSource, cabinet},
        track::TrackDevice,
    },
    scripting::audio_components::parse,
};
use std::{collections::BTreeMap, sync::Arc, time::Instant};

const RATE: u32 = 48_000;
type Frame = [f32; 2];
macro_rules! effect {
    ($file:literal) => {
        include_str!(concat!(
            "../../../assets/scripts/components/audio/",
            $file,
            ".lua"
        ))
    };
}
const COMP: &str = effect!("compressor");
const LIMIT: &str = effect!("limiter");
const VOL: &str = effect!("double_volume");
const HALL: &str = cabinet::ID;
const MIX: &[&str] = &[VOL, COMP, effect!("saturator"), HALL, LIMIT];

struct Rig {
    route: Routing,
    history: CrossoverHistory,
    gain: Option<Arc<ComponentEffect>>,
}

impl Rig {
    fn new(devices: &[&str], keyed: bool) -> Self {
        let mut chain = FxChain::new();
        let mut components = BTreeMap::new();
        let mut gain = None;
        for &source in devices {
            let component = (source != HALL)
                .then(|| ComponentEffect::prepare(Arc::new(parse(source).unwrap()), RATE).unwrap());
            let (id, params) = match &component {
                None => (
                    HALL.to_owned(),
                    [(0, 1.0), (cabinet::PREDELAY_PARAMETER, 17.125)].into(),
                ),
                Some(fx) => (
                    fx.descriptor().id.clone(),
                    fx.descriptor()
                        .controls
                        .iter()
                        .map(|c| (c.id, c.default))
                        .collect(),
                ),
            };
            let mut node = FxNode::new(
                id.clone(),
                FxKind::Effect {
                    plugin_id: TrackDevice::Hay { catalog_id: id },
                    parameters: params,
                },
            );
            if keyed && source == COMP {
                node.sidechain = Some(SidechainSource::Drums);
            }
            if source == VOL {
                gain = component.clone();
            }
            if let Some(fx) = component {
                components.insert(node.id, fx);
            }
            chain
                .apply(FxEdit::Insert(node, FxPlacement::Inside(None)))
                .unwrap();
        }
        let (plan, _) = compile_live(
            &chain,
            &BTreeMap::new(),
            &components,
            &BTreeMap::new(),
            RATE,
        )
        .unwrap();
        let route = Routing::new();
        route.set(Some(Rack::new(plan, RATE)), RATE);
        Self {
            route,
            history: CrossoverHistory::new(),
            gain,
        }
    }

    fn process(&mut self, block: &mut [Frame], frame: usize, key: Option<&[Frame]>) {
        let time = TransportContext {
            frame: frame as u64,
            rate: RATE,
            bpm: 120.,
            meter: Default::default(),
            loop_range: None,
            playing: true,
        };
        let sidechain = key.map(|frames| SidechainInputs {
            drums: Some(frames),
            len: block.len(),
            ..Default::default()
        });
        self.route.process_timed_automated_sidechain(
            block,
            Some(time),
            &mut self.history,
            None,
            sidechain,
        );
    }
}

fn assert_same(a: &[Frame], b: &[Frame], offset: usize, case: &str) {
    assert_eq!(a.len(), b.len());
    for (i, (&x, &y)) in a.iter().zip(b).enumerate() {
        if !x.into_iter().all(f32::is_finite) || x.map(f32::to_bits) != y.map(f32::to_bits) {
            panic!(
                "{case} at frame {}: always on {x:?}, sleep {y:?}",
                offset + i
            );
        }
    }
}

#[test]
fn irregular_wakes_preserve_stereo_tail_and_sidechain() {
    let mut a = Rig::new(MIX, true);
    let mut b = Rig::new(MIX, true);
    let mut frame = 0;
    let mut late = 0f32;
    let mut wake = 0f32;
    for (i, n) in [1, 127, 512, 63, 257, 23, 192, 256]
        .into_iter()
        .cycle()
        .take(2100)
        .enumerate()
    {
        let mut input = [[0.; 2]; 512];
        let mut key = [[0.; 2]; 512];
        match i {
            25 => input[n - 1] = [0.73, -0.5],
            1550 => input[n - 1] = [0., 1e-12],
            1620 => {
                a.gain.as_ref().unwrap().set(0, 0.63).unwrap();
                b.gain.as_ref().unwrap().set(0, 0.63).unwrap();
            }
            1621..=1626 => key[..n].fill([0.92, -0.61]),
            1627 => input[2] = [0., -0.48],
            1750 => input[0] = [0.94, 0.],
            _ => {}
        }
        let mut expected = input;
        SLEEP_DISABLED.set(true);
        a.process(&mut expected[..n], frame, Some(&key[..n]));
        SLEEP_DISABLED.set(false);
        b.process(&mut input[..n], frame, Some(&key[..n]));
        assert_same(&expected[..n], &input[..n], frame, "irregular + key");
        for &[l, r] in &input[..n] {
            if (101_000..107_000).contains(&frame) {
                late = late.max(l.abs()).max(r.abs());
            }
            if i >= 1627 {
                wake = wake.max(l.abs()).max(r.abs());
            }
            frame += 1;
        }
    }
    assert!(late > 0. && wake > 0.001, "tail={late}, wake={wake}");
}

// Thread time excludes preemption. On other hosts use elapsed time, labelled below.
#[cfg(target_os = "linux")]
fn clock_ns() -> u64 {
    let mut t = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: t is a writable timespec and the call does not retain the pointer.
    assert_eq!(
        unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut t) },
        0
    );
    t.tv_sec as u64 * 1_000_000_000 + t.tv_nsec as u64
}
#[cfg(not(target_os = "linux"))]
fn clock_ns() -> u64 {
    static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_nanos() as u64
}

const PHASES: [(&str, usize); 5] = [
    ("empty", 24_000),
    ("active", 48_000),
    ("release", 132_000),
    ("gap", 144_000),
    ("restart", 24_000),
];

fn signal(phase: &str, len: usize) -> Vec<Frame> {
    let mut buf = vec![[0.; 2]; len];
    if matches!(phase, "active" | "restart") {
        for (i, frame) in buf.iter_mut().enumerate() {
            let t = i as f32 / RATE as f32 * std::f32::consts::TAU;
            *frame = [0.7 * (220. * t).cos(), 1.12 * (293.665 * t).sin()];
        }
    }
    buf
}

#[derive(Default)]
struct Stats {
    cpu: Vec<u64>,
    wall: Vec<u64>,
}

fn timed(rig: &mut Rig, frames: &mut [Frame], offset: usize, size: usize, stats: &mut Stats) {
    stats.wall.reserve(frames.len().div_ceil(size));
    let start = clock_ns();
    for (index, block) in frames.chunks_mut(size).enumerate() {
        let t = Instant::now();
        rig.process(block, offset + index * size, None);
        stats.wall.push(t.elapsed().as_nanos() as u64);
    }
    stats.cpu.push(clock_ns() - start);
}

#[test]
#[ignore = "manual A/B performance measurement, use a release build"]
fn live_rack_sleep_cost() {
    const CASES: &[(&str, &[&str])] = &[
        ("comp", &[COMP]),
        ("limiter", &[LIMIT]),
        ("hall", &[HALL]),
        ("echo", &[effect!("echo")]),
        ("reverb", &[effect!("reverb")]),
        (
            "native",
            &[VOL, effect!("utility_pro"), effect!("saturator")],
        ),
        (
            "bands",
            &[
                effect!("disperser"),
                effect!("transient_shaper"),
                effect!("ott"),
                effect!("multiband_filter"),
            ],
        ),
        (
            "lab_cv",
            &[
                effect!("lab440_follower"),
                effect!("lab440_rc_env"),
                effect!("lab440_slew"),
            ],
        ),
        ("lab_filter", &[effect!("lab440_auto_filter")]),
        ("mixed", MIX),
    ];
    let input = PHASES.map(|(phase, n)| signal(phase, n));
    println!(
        "timer={} rate={RATE} live taps, five paired passes; CPU ms and wall p99/max us",
        if cfg!(target_os = "linux") {
            "thread_cpu"
        } else {
            "elapsed"
        }
    );
    for &(name, devices) in CASES {
        for size in [128, 256, 512] {
            let mut stats = PHASES.map(|_| [Stats::default(), Stats::default()]);
            let mut total = [Stats::default(), Stats::default()];
            for pass in 0..5 {
                let mut rigs = [Rig::new(devices, false), Rig::new(devices, false)];
                let mut offset = 0;
                let mut elapsed = [0u64; 2];
                for (p, src) in input.iter().enumerate() {
                    let mut data = [src.clone(), src.clone()];
                    for which in [pass % 2, 1 - pass % 2] {
                        SLEEP_DISABLED.set(which == 0);
                        timed(
                            &mut rigs[which],
                            &mut data[which],
                            offset,
                            size,
                            &mut stats[p][which],
                        );
                        elapsed[which] += stats[p][which].cpu[pass];
                    }
                    SLEEP_DISABLED.set(false);
                    assert_same(&data[0], &data[1], offset, name);
                    offset += src.len();
                }
                for i in 0..2 {
                    total[i].cpu.push(elapsed[i]);
                }
            }
            for (p, pair) in stats.iter().enumerate() {
                for i in 0..2 {
                    total[i].wall.extend_from_slice(&pair[i].wall);
                }
                report(name, size, PHASES[p].0, pair);
            }
            report(name, size, "total", &total);
        }
    }
}

fn report(name: &str, size: usize, phase: &str, pair: &[Stats; 2]) {
    let values = pair.each_ref().map(|s| {
        let mut cpu = s.cpu.clone();
        let mut wall = s.wall.clone();
        cpu.sort_unstable();
        wall.sort_unstable();
        (
            cpu[cpu.len() / 2] as f64 * 1e-6,
            wall[(wall.len() * 99).div_ceil(100) - 1] as f64 * 1e-3,
            *wall.last().unwrap() as f64 * 1e-3,
        )
    });
    let [(a, p, m), (b, q, n)] = values;
    println!(
        "sleep_ab {name} {size} {phase} {a:.4} {b:.4} {:+.2}% {p:.2} {q:.2} {m:.2} {n:.2}",
        100. * (a - b) / a
    );
}
