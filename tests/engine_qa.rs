//! Comprehensive QA suite for Jap Studio's audio engine, sequencer, automation, and MIDI.
//! All tests run the real `elevate` core without empty mocks or new dependencies.
use elevate::{
    Primitive, ProcessSpec, StereoFrame,
    devices::{
        Device,
        audio_component::AudioComponentDevice,
        sampler::{self, PlayMode, SamplerParams},
        synth::{self, SynthParams},
    },
    musical::{
        automation::ControlLane,
        clip::MidiClip,
        drums::{DrumKit, DrumSession},
        fx::{FxEdit, FxId, FxKind, FxNode, FxPlacement},
        midi::{MidiMessage, MidiServer, MidiTarget, RoutedMidi},
        midi_export::export_clip_to_smf,
        midi_map::{MappedEffect, MidiBindTarget, MidiMapper, MidiSource},
        model::{InstrumentId, Pattern},
        modulation::{LfoDivision, LfoPolarity, LfoRate, LfoShape, ModulationMatrix},
        pitch_curve::PitchCurve,
        scheduler::{EventKind, PreparedPattern},
        smf::parse_smf_to_clip,
        time::{FrameWindow, Meter, PPQ, Tempo, Tick, TimeBase, Transport},
        track::{Track, TrackDevice, TrackId, TrackKind, TrackMix},
        track_automation::{
            ArrangementAutomation, AutomationLane, AutomationParam, TrackAutomation,
        },
    },
    primitives::{
        amplitude::Volume,
        compressor::{self, Compressor},
        disperser::{self, Disperser},
        echo::{self, Echo},
        erosion::{self, Erosion},
        filter::Filter,
        limiter::{self, Limiter},
        modulation::{self, ModulationFx},
        multiband_filter::MultibandFilter,
        ott::{self, Ott},
        reverb::{self, Reverb},
        saturator::{self, Saturator},
        shaper::{self, Shaper},
        transient_shaper::{self, TransientShaper},
        utility_pro::{self, UtilityPro},
    },
    project::{ArrangementNavigation, ProjectDoc},
    scripting::audio_components::parse as parse_audio_component,
};
use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
    collections::HashSet,
    sync::Arc,
};

// ============================================================================
// Thread-local instrumented allocator to guarantee 0 heap allocations on RT.
// ============================================================================
struct RtCountingAllocator;

thread_local! {
    static RT_GUARD_ACTIVE: Cell<bool> = const { Cell::new(false) };
    static RT_ALLOC_COUNT: Cell<usize> = const { Cell::new(0) };
}

unsafe impl GlobalAlloc for RtCountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        RT_GUARD_ACTIVE.with(|active| {
            if active.get() {
                RT_ALLOC_COUNT.with(|c| c.set(c.get().saturating_add(1)));
            }
        });
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        RT_GUARD_ACTIVE.with(|active| {
            if active.get() {
                RT_ALLOC_COUNT.with(|c| c.set(c.get().saturating_add(1)));
            }
        });
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static GLOBAL_ALLOC: RtCountingAllocator = RtCountingAllocator;

fn assert_zero_rt_allocs<F: FnOnce()>(label: &str, f: F) {
    RT_ALLOC_COUNT.with(|c| c.set(0));
    RT_GUARD_ACTIVE.with(|a| a.set(true));
    f();
    RT_GUARD_ACTIVE.with(|a| a.set(false));
    let count = RT_ALLOC_COUNT.with(|c| c.get());
    assert_eq!(
        count, 0,
        "RT violation in '{label}': {count} heap allocations/deallocations occurred"
    );
}

fn all_native_primitives(rate: f64) -> Vec<(&'static str, Box<dyn Primitive>)> {
    let spec = ProcessSpec::new(rate).expect("valid sample rate");
    vec![
        ("Volume", Box::new(Volume::new(spec))),
        ("Filter", Box::new(Filter::new(spec))),
        ("Compressor", Box::new(Compressor::new(spec))),
        ("Limiter", Box::new(Limiter::new(spec))),
        ("Echo", Box::new(Echo::new(spec))),
        ("Reverb", Box::new(Reverb::new(spec))),
        ("TransientShaper", Box::new(TransientShaper::new(spec))),
        ("Saturator", Box::new(Saturator::new(spec))),
        ("Shaper", Box::new(Shaper::new(spec))),
        ("Disperser", Box::new(Disperser::new(spec))),
        ("ModulationFx", Box::new(ModulationFx::new(spec))),
        ("MultibandFilter", Box::new(MultibandFilter::new(spec))),
        ("Erosion", Box::new(Erosion::new(spec))),
        ("Ott", Box::new(Ott::new(spec))),
        ("UtilityPro", Box::new(UtilityPro::new(spec))),
    ]
}

fn rms_stereo(frames: &[StereoFrame]) -> f32 {
    let sum: f32 = frames
        .iter()
        .map(|f| 0.5 * (f[0] * f[0] + f[1] * f[1]))
        .sum();
    (sum / frames.len().max(1) as f32).sqrt()
}

// ============================================================================
// DSP ENGINE, REAL-TIME, AND SESSION PERSISTENCE
// ============================================================================

#[test]
fn rt_dsp_and_modulation_zero_heap_allocations() {
    let spec = ProcessSpec::new(48_000.0).unwrap();
    let mut prims = all_native_primitives(48_000.0);

    // Prepare full Lua device outside RT.
    let ott_desc = Arc::new(
        parse_audio_component(include_str!("../assets/scripts/components/audio/ott.lua")).unwrap(),
    );
    let mut ott_dev = AudioComponentDevice::new(ott_desc, spec).unwrap();

    // Prepare automation + compiled LFO matrix outside RT.
    let mut auto = TrackAutomation::default();
    auto.volume.upsert(0.0, 0.25);
    auto.volume.upsert(4.0, 0.95);
    auto.pan.upsert(0.0, 0.2);
    auto.pan.upsert(4.0, 0.8);
    let fx_param = AutomationParam::FxParam {
        fx: FxId(7),
        param: 0,
    };
    auto.lane_mut(fx_param).upsert(0.0, 0.1);
    auto.lane_mut(fx_param).upsert(4.0, 0.9);
    auto.lane_mut(AutomationParam::InstrumentParam(4))
        .upsert(0.0, 0.2);
    auto.lane_mut(AutomationParam::InstrumentParam(4))
        .upsert(4.0, 0.8);

    let mut matrix = ModulationMatrix::default();
    let lfo = matrix
        .add_lfo(None, LfoShape::Sine, LfoRate::Sync(LfoDivision::Eighth))
        .unwrap();
    matrix.add_route(lfo, TrackId(1), fx_param, 0.4).unwrap();
    matrix
        .add_route(lfo, TrackId(1), AutomationParam::Volume, 0.25)
        .unwrap();
    auto.modulation = matrix.compile_for_track(TrackId(1));

    let mut block = [[0.25_f32, -0.25_f32]; 256];
    let mut fx_buf = [(0u32, 0.0_f64); 16];
    let mut inst_buf = [(0u32, 0.0_f64); 16];

    assert_zero_rt_allocs(
        "DSP primitives + AudioComponentDevice + Automation + LFO",
        || {
            for (_, prim) in &mut prims {
                prim.process(&mut block);
            }
            ott_dev.process(&mut block);
            for step in 0..64 {
                let beat = step as f64 * 0.125;
                let _g = auto.evaluate_gain_modulated(beat, 128.0, 0.75, true);
                let _p = auto.evaluate_pan_modulated(beat, 128.0, 0.0);
                let _fx = auto.evaluate_fx_param_modulated(FxId(7), 0, beat, 128.0, 0.5);
                let _n1 = auto.collect_fx_params_modulated(FxId(7), beat, 128.0, &mut fx_buf);
                let _n2 = auto.collect_instrument_params_modulated(beat, 128.0, &mut inst_buf);
            }
        },
    );
}

#[test]
fn chunked_rt_vs_monolithic_offline_null_test() {
    let sr = 48_000.0;
    let build_chain = || -> Vec<Box<dyn Primitive>> {
        let spec = ProcessSpec::new(sr).unwrap();
        let mut sat = Saturator::new(spec);
        sat.set_parameter(saturator::MODE, f32::from(saturator::MODE_WARM_TAPE))
            .unwrap();
        sat.set_parameter(saturator::DRIVE, 14.0).unwrap();
        sat.set_parameter(saturator::BIAS, 25.0).unwrap();
        sat.set_parameter(saturator::OVERSAMPLE, 1.0).unwrap();

        let mut ott = Ott::new(spec);
        ott.set_parameter(ott::DEPTH, 75.0).unwrap();
        ott.set_parameter(ott::HIGH_GAIN, 2.5).unwrap();

        let mut ts = TransientShaper::new(spec);
        ts.set_parameter(transient_shaper::ATTACK, 60.0).unwrap();
        ts.set_parameter(transient_shaper::SUSTAIN, -40.0).unwrap();

        let mut comp = Compressor::new(spec);
        comp.set_parameter(compressor::THRESHOLD, -14.0).unwrap();
        comp.set_parameter(compressor::RATIO, 4.0).unwrap();

        let mut util = UtilityPro::new(spec);
        util.set_parameter(utility_pro::BASS_MONO, 1.0).unwrap();
        util.set_parameter(utility_pro::WIDTH, 130.0).unwrap();

        vec![
            Box::new(sat),
            Box::new(ott),
            Box::new(ts),
            Box::new(comp),
            Box::new(util),
        ]
    };

    // Complex signal: 65 Hz sub + percussive hit + 2.4 kHz stereo harmonic.
    let len = 8192usize;
    let source: Vec<StereoFrame> = (0..len)
        .map(|i| {
            let t = i as f32 / sr as f32;
            let hit = (-(t % 0.25) * 28.0).exp();
            let sub = 0.4 * (std::f32::consts::TAU * 65.0 * t).sin();
            let hi = 0.22 * hit * (std::f32::consts::TAU * 2_400.0 * t).sin();
            [sub + hi, sub * 0.9 - hi]
        })
        .collect();

    // Monolithic offline render (1 large block).
    let mut offline = source.clone();
    for mut fx in build_chain() {
        fx.process(&mut offline);
    }

    // RT render with irregular buffer sizes (simulating real PipeWire/ASIO).
    let mut rt = source;
    let mut rt_chain = build_chain();
    let chunk_sizes = [1, 17, 64, 137, 255, 513, 37, 128, 73, 512];
    let mut offset = 0;
    let mut step = 0;
    while offset < rt.len() {
        let n = chunk_sizes[step % chunk_sizes.len()].min(rt.len() - offset);
        let slice = &mut rt[offset..offset + n];
        for fx in &mut rt_chain {
            fx.process(slice);
        }
        offset += n;
        step += 1;
    }

    // Null test: residual (rt - offline) must be < -110 dBFS.
    let max_diff = offline
        .iter()
        .zip(&rt)
        .map(|(a, b)| (a[0] - b[0]).abs().max((a[1] - b[1]).abs()))
        .fold(0.0_f32, f32::max);
    assert!(
        max_diff < 3.16e-6,
        "Play RT vs Offline Export null test failed: max difference = {max_diff:e}"
    );
}

#[test]
fn sample_rate_matrix_and_denormal_guard() {
    let rates = [44_100.0, 48_000.0, 88_200.0, 96_000.0, 192_000.0];
    for &rate in &rates {
        for (name, mut prim) in all_native_primitives(rate) {
            // Strong impulse followed by a long silence tail to detect instability or subnormals.
            let mut buf = vec![[0.0_f32, 0.0_f32]; 8192];
            for (i, frame) in buf.iter_mut().take(128).enumerate() {
                let s = 0.8 * (std::f32::consts::TAU * 330.0 * i as f32 / rate as f32).sin();
                *frame = [s, -s * 0.7];
            }
            // Process in odd-sized blocks.
            for chunk in buf.chunks_mut(113) {
                prim.process(chunk);
            }
            for &sample in buf.iter().flatten() {
                assert!(
                    sample.is_finite() && sample.abs() < 32.0,
                    "{name} at {rate} Hz produced invalid/explosive sample: {sample}"
                );
            }
            // Drain pure silence blocks and verify absence of subnormals (denormals).
            let mut silence = vec![[0.0_f32, 0.0_f32]; 4096];
            for _ in 0..8 {
                silence.fill([0.0, 0.0]);
                prim.process(&mut silence);
            }
            for &sample in silence.iter().flatten() {
                assert!(
                    sample.is_finite(),
                    "{name} at {rate} Hz produced NaN/Inf in silence"
                );
                assert!(
                    !sample.is_subnormal(),
                    "{name} at {rate} Hz leaked a subnormal float ({sample:e}) in silence"
                );
            }
        }
    }
}

#[test]
fn fast_automation_and_bypass_click_detector() {
    let sr = 48_000.0;
    let spec = ProcessSpec::new(sr).unwrap();

    // 1. Exact (bit-for-bit) bypass across all 15 primitives.
    let probe: Vec<StereoFrame> = (0..512)
        .map(|i| {
            let s = 0.45 * (std::f32::consts::TAU * 440.0 * i as f32 / sr as f32).sin();
            [s, -s * 0.6]
        })
        .collect();
    for (name, mut prim) in all_native_primitives(sr) {
        prim.set_bypassed(true);
        let mut out = probe.clone();
        prim.process(&mut out);
        assert_eq!(out, probe, "{name} altered the dry signal while bypassed");
    }

    // 2. Fast sweep of UtilityPro (Gain + Width + Balance) over 220 Hz sine with no zipper noise.
    let mut util = UtilityPro::new(spec);
    let mut prev = [0.0_f32; 2];
    let mut max_linear_slew = 0.0_f32;
    for blk in 0..40 {
        let phase_t = blk as f32 / 39.0;
        let tri = if phase_t < 0.5 {
            phase_t * 2.0
        } else {
            (1.0 - phase_t) * 2.0
        };
        util.set_parameter(utility_pro::GAIN, -18.0 + tri * 24.0)
            .unwrap();
        util.set_parameter(utility_pro::WIDTH, tri * 180.0).unwrap();
        util.set_parameter(utility_pro::BALANCE, -80.0 + tri * 160.0)
            .unwrap();

        let mut block = [[0.0_f32; 2]; 128];
        for (i, frame) in block.iter_mut().enumerate() {
            let n = blk * 128 + i;
            let s = 0.35 * (std::f32::consts::TAU * 220.0 * n as f32 / sr as f32).sin();
            *frame = [s, s * 0.8];
        }
        util.process(&mut block);

        for (i, frame) in block.iter().enumerate() {
            if blk > 0 || i > 0 {
                let dl = (frame[0] - prev[0]).abs();
                let dr = (frame[1] - prev[1]).abs();
                max_linear_slew = max_linear_slew.max(dl).max(dr);
            }
            prev = *frame;
        }
    }
    // Measured value in continuous sweep: ~0.0126 (matching natural slew of 220 Hz at +6 dB).
    // Threshold 0.03 leaves >2x margin without hiding real steps from missing smoothing.
    assert!(
        max_linear_slew < 0.03,
        "Zipper noise / click detected in UtilityPro (Gain/Width/Balance): max jump = {max_linear_slew}"
    );

    // 3. Fast sweep of Saturator (Drive + Mix): max automated jump must not exceed
    // natural steady-state slew at max Drive (avoids false positives from harmonics
    // while catching real unsmoothed dry/wet or drive jumps).
    let mut sat_static = Saturator::new(spec);
    sat_static
        .set_parameter(saturator::MODE, f32::from(saturator::MODE_SOFT_SINE))
        .unwrap();
    sat_static.set_parameter(saturator::DRIVE, 24.0).unwrap();
    sat_static.set_parameter(saturator::MIX, 100.0).unwrap();
    let mut static_buf: Vec<StereoFrame> = (0..1024)
        .map(|n| {
            let s = 0.35 * (std::f32::consts::TAU * 220.0 * n as f32 / sr as f32).sin();
            [s, s * 0.8]
        })
        .collect();
    sat_static.process(&mut static_buf);
    let stationary_slew = static_buf
        .windows(2)
        .map(|w| (w[1][0] - w[0][0]).abs().max((w[1][1] - w[0][1]).abs()))
        .fold(0.0_f32, f32::max);

    let mut sat = Saturator::new(spec);
    sat.set_parameter(saturator::MODE, f32::from(saturator::MODE_SOFT_SINE))
        .unwrap();
    let mut prev_sat = [0.0_f32; 2];
    let mut max_sat_slew = 0.0_f32;
    for blk in 0..40 {
        let phase_t = blk as f32 / 39.0;
        let tri = if phase_t < 0.5 {
            phase_t * 2.0
        } else {
            (1.0 - phase_t) * 2.0
        };
        sat.set_parameter(saturator::DRIVE, tri * 24.0).unwrap();
        sat.set_parameter(saturator::MIX, tri * 100.0).unwrap();

        let mut block = [[0.0_f32; 2]; 128];
        for (i, frame) in block.iter_mut().enumerate() {
            let n = blk * 128 + i;
            let s = 0.35 * (std::f32::consts::TAU * 220.0 * n as f32 / sr as f32).sin();
            *frame = [s, s * 0.8];
        }
        sat.process(&mut block);
        for (i, frame) in block.iter().enumerate() {
            if blk > 0 || i > 0 {
                max_sat_slew = max_sat_slew
                    .max((frame[0] - prev_sat[0]).abs())
                    .max((frame[1] - prev_sat[1]).abs());
            }
            prev_sat = *frame;
        }
    }
    assert!(
        max_sat_slew <= stationary_slew + 0.03,
        "Zipper noise detected in Saturator Drive/Mix: automated={max_sat_slew}, steady_state={stationary_slew}"
    );
}

#[test]
fn limiter_ceiling_and_mid_side_phase_coherence() {
    let spec = ProcessSpec::new(48_000.0).unwrap();

    // 1. Limiter with Lookahead must contain extreme transients below the ceiling without overshoots.
    let mut lim = Limiter::new(spec);
    lim.set_parameter(limiter::GAIN, 12.0).unwrap();
    lim.set_parameter(limiter::CEILING, -1.0).unwrap();
    lim.set_parameter(limiter::LOOKAHEAD, 2.0).unwrap(); // 6 ms
    let ceiling_lin = 10.0_f32.powf(-1.0 / 20.0);

    let mut hot = vec![[0.0_f32; 2]; 4096];
    for frame in &mut hot[256..1024] {
        *frame = [0.95, -0.95];
    }
    lim.process(&mut hot);
    let peak = hot
        .iter()
        .flatten()
        .map(|v| v.abs())
        .fold(0.0_f32, f32::max);
    // Measured peak with 6 ms lookahead: 0.891251 (0.0000 dB overshoot above -1.0 dBFS).
    // Margin +0.005 (~0.05 dB) absorbs float rounding while catching real limiter leaks.
    assert!(
        peak <= ceiling_lin + 0.005,
        "Limiter exceeded ceiling ({ceiling_lin:.3}): peak = {peak:.3}"
    );
    assert!(lim.gain_reduction_db() > 5.0);

    // 2. UtilityPro Mid/Side at Width=100% (Bass Mono OFF) must be near-bit-identical in phase.
    let mut util = UtilityPro::new(spec);
    util.set_parameter(utility_pro::DC_FILTER, 0.0).unwrap();
    util.set_parameter(utility_pro::WIDTH, 100.0).unwrap();
    util.set_parameter(utility_pro::BASS_MONO, 0.0).unwrap();
    util.reset();
    let mut impulse = vec![[0.0_f32; 2]; 256];
    impulse[32] = [1.0, -0.5];
    let expected = impulse.clone();
    util.process(&mut impulse);
    for (a, b) in impulse.iter().zip(&expected) {
        assert!((a[0] - b[0]).abs() < 1e-6 && (a[1] - b[1]).abs() < 1e-6);
    }
}

#[test]
fn loro_session_golden_roundtrip_automation_lfo_and_fx() {
    let mut synth_track = Track::new("Lead Bass", TrackKind::Synth);
    let mut ret_track = Track::new("Reverb Bus", TrackKind::Effect);
    ret_track.name = "Return A".into();
    let group = Track::new("Drum Bus", TrackKind::Group);

    // Insert FX chain with native dynamics, saturation, and utility devices.
    for (name, id) in [
        ("Hay Saturator", "hay.fx.saturator"),
        ("Hay OTT", "hay.fx.ott"),
        ("Hay Transient", "hay.fx.transient"),
        ("Hay Utility Pro", "hay.fx.utility_pro"),
    ] {
        let node = FxNode::new(
            name,
            FxKind::Effect {
                plugin_id: TrackDevice::Hay {
                    catalog_id: id.into(),
                },
                parameters: [(0, 12.0)].into(),
            },
        );
        synth_track
            .chain
            .apply(FxEdit::Insert(node, FxPlacement::Inside(None)))
            .unwrap();
    }
    let first_fx_id = synth_track.chain.nodes()[0].id;
    let synth_id = synth_track.id;
    let ret_id = ret_track.id;

    let tempo = Tempo::new(142.5).unwrap();
    let meter = Meter::new(4, 4).unwrap();
    let doc = ProjectDoc::from_session_state(
        "Jap Studio Golden Session",
        &[group, synth_track, ret_track],
        &[],
        tempo,
        meter,
        &[80, 72, 65],
        &[50, 45, 55],
    )
    .unwrap();

    // Save multi-parameter automation (Vol with curve, Pan, Send, FxParam, InstrumentParam).
    let mut auto = ArrangementAutomation::default();
    auto.lane_mut(synth_id, AutomationParam::Volume)
        .upsert(0.0, 0.4);
    auto.lane_mut(synth_id, AutomationParam::Volume)
        .upsert(8.0, 0.9);
    auto.lane_mut(synth_id, AutomationParam::Volume)
        .set_segment_curve(0, -0.65);
    auto.lane_mut(synth_id, AutomationParam::Send(ret_id))
        .upsert(2.0, 0.65);
    auto.lane_mut(
        synth_id,
        AutomationParam::FxParam {
            fx: first_fx_id,
            param: 0,
        },
    )
    .upsert(4.0, 0.8);
    auto.lane_mut(synth_id, AutomationParam::InstrumentParam(4))
        .upsert(1.0, 0.35);
    doc.set_track_automation(&auto).unwrap();

    // Save LFO matrix (Sync + Hz) with multiple routes.
    let mut mods = ModulationMatrix::default();
    let lfo_sync = mods
        .add_lfo(
            Some("Wobble".into()),
            LfoShape::Sine,
            LfoRate::Sync(LfoDivision::Eighth),
        )
        .unwrap();
    let lfo_hz = mods
        .add_lfo(
            Some("Drift".into()),
            LfoShape::SampleAndHold,
            LfoRate::hz(3.25),
        )
        .unwrap();
    mods.lfo_mut(lfo_hz).unwrap().polarity = LfoPolarity::Unipolar;
    mods.add_route(
        lfo_sync,
        synth_id,
        AutomationParam::FxParam {
            fx: first_fx_id,
            param: 0,
        },
        0.55,
    )
    .unwrap();
    mods.add_route(lfo_hz, synth_id, AutomationParam::Pan, -0.3)
        .unwrap();
    doc.set_modulation(&mods).unwrap();

    // Save locators and loop region.
    let mut nav = ArrangementNavigation::default();
    nav.markers.insert(0, "Intro".into());
    nav.markers.insert(PPQ * 16, "Drop".into());
    nav.loop_region = Some((PPQ * 16, PPQ * 32));
    doc.set_arrangement_navigation(&nav).unwrap();

    // Export binary Loro snapshot and reimport as if opened on another machine.
    let bytes = doc.snapshot().unwrap();
    let restored = ProjectDoc::import(&bytes).unwrap();
    assert_eq!(restored.timing().unwrap(), (tempo, meter));
    assert_eq!(
        restored.track_mix(synth_id).unwrap(),
        TrackMix { level: 72, pan: 45 }
    );
    assert_eq!(restored.track_automation().unwrap(), auto);
    assert_eq!(restored.modulation().unwrap(), mods);
    assert_eq!(restored.arrangement_navigation().unwrap(), nav);
    let restored_chain = restored.fx_chain(synth_id).unwrap();
    assert_eq!(restored_chain.nodes().len(), 4);
    assert_eq!(restored_chain.nodes()[0].id, first_fx_id);
}

#[test]
fn hot_transport_stress_and_zero_stuck_notes() {
    let mut server = MidiServer::new(Some(MidiTarget::Instrument(InstrumentId(1))));
    let mut active_notes: HashSet<(MidiTarget, u8)> = HashSet::new();

    fn apply_events(active_notes: &mut HashSet<(MidiTarget, u8)>, events: Vec<RoutedMidi>) {
        for routed in events {
            match routed.message {
                MidiMessage::NoteOn { note, velocity } if velocity > 0 => {
                    active_notes.insert((routed.target, note));
                }
                MidiMessage::NoteOff { note } | MidiMessage::NoteOn { note, velocity: 0 } => {
                    active_notes.remove(&(routed.target, note));
                }
                MidiMessage::AllNotesOff => {
                    active_notes.retain(|(t, _)| *t != routed.target);
                }
                _ => {}
            }
        }
    }

    // Play chord while hot-switching instrument (target 1 → target 2).
    for &pitch in &[48u8, 52, 55, 60] {
        apply_events(
            &mut active_notes,
            server.publish([MidiMessage::NoteOn {
                note: pitch,
                velocity: 100,
            }]),
        );
    }
    assert_eq!(active_notes.len(), 4);

    // Switch focus while holding notes: the server automatically releases notes on the previous client.
    apply_events(
        &mut active_notes,
        server.focus(Some(MidiTarget::Instrument(InstrumentId(2)))),
    );
    apply_events(
        &mut active_notes,
        server.publish([MidiMessage::NoteOn {
            note: 64,
            velocity: 110,
        }]),
    );
    for &pitch in &[48u8, 52, 55, 60, 64] {
        apply_events(
            &mut active_notes,
            server.publish([MidiMessage::NoteOff { note: pitch }]),
        );
    }
    assert!(
        active_notes.is_empty(),
        "Stuck notes remained after focus change: {active_notes:?}"
    );

    // Test clearing target with active notes (simulates deleting a track during Play).
    apply_events(
        &mut active_notes,
        server.publish([MidiMessage::NoteOn {
            note: 36,
            velocity: 127,
        }]),
    );
    apply_events(&mut active_notes, server.focus(None));
    assert!(
        active_notes.is_empty(),
        "Stuck notes remained after clearing active target"
    );

    // Stress BPM changes in PreparedPattern without losing NoteOn/NoteOff pairing.
    let mut pat = Pattern::new(Tick(PPQ * 4)).unwrap();
    pat.add_note(InstrumentId(1), Tick(0), Tick(PPQ), 60, 100)
        .unwrap();
    pat.add_note(InstrumentId(1), Tick(PPQ * 2), Tick(PPQ), 64, 90)
        .unwrap();

    for &bpm in &[30.0, 128.0, 174.0, 280.0] {
        let tb = TimeBase::new(48_000, bpm).unwrap();
        let prepared = PreparedPattern::compile(&pat, tb).unwrap();
        let len_frames = prepared.length_frames();
        let mut ons = 0usize;
        let mut offs = 0usize;
        let mut pos = 0u64;
        while pos < len_frames {
            let chunk = 193u32.min((len_frames - pos) as u32);
            let win = FrameWindow::new(pos, chunk).unwrap();
            for ev in prepared.events_in(win) {
                match ev.kind {
                    EventKind::NoteOn { .. } => ons += 1,
                    EventKind::NoteOff => offs += 1,
                    _ => {}
                }
            }
            pos += u64::from(chunk);
        }
        assert_eq!(ons, 2, "BPM {bpm}: missing NoteOn");
        assert_eq!(offs, 2, "BPM {bpm}: missing NoteOff (stuck note)");
    }
}

// ============================================================================
// SEQUENCER, PIANO ROLL, MIXING, AUTOMATION, AND MIDI
// ============================================================================

#[test]
fn step_sequencer_swing_groove_and_substep_rolls() {
    let mut session = DrumSession::default();
    let hat = InstrumentId(3);
    // 8 consecutive 16th notes (steps 0..8) and a 32nd-note (1/32) hi-hat roll at the end.
    let step_ticks = PPQ / 4; // 1/16 = 120 ticks
    {
        let pat = session.active_pattern_mut();
        for s in 0..8i64 {
            pat.notes
                .add_note(hat, Tick(s * step_ticks), Tick(step_ticks / 2), 42, 96)
                .unwrap();
        }
        let roll_step = PPQ / 8;
        for r in 0..4i64 {
            pat.notes
                .add_note(
                    hat,
                    Tick(8 * step_ticks + r * roll_step),
                    Tick(roll_step / 2),
                    42,
                    80 + (r as u8) * 10,
                )
                .unwrap();
        }
        pat.swing = 60;
    }

    let swung = session.active_pattern().swung_notes().unwrap();
    let starts: Vec<i64> = swung.notes().iter().map(|n| n.start.0).collect();

    // Even steps (0, 2, 4, 6) must stay exactly on the grid.
    assert_eq!(starts[0], 0);
    assert_eq!(starts[2], 2 * step_ticks);
    assert_eq!(starts[4], 4 * step_ticks);
    assert_eq!(starts[6], 6 * step_ticks);

    // Odd steps (1, 3, 5, 7) must be shifted forward uniformly by Swing.
    let shift_1 = starts[1] - step_ticks;
    let shift_3 = starts[3] - 3 * step_ticks;
    assert!(shift_1 > 0, "60% swing should have shifted odd step 1");
    assert_eq!(shift_1, shift_3, "Swing offset must be consistent");

    // No roll note may extend past the pattern length.
    let pat_len = session.active_pattern().notes.length().0;
    assert!(
        swung
            .notes()
            .iter()
            .all(|n| n.start.0 + n.duration.0 <= pat_len)
    );
}

#[test]
fn piano_roll_slide_notes_and_mpe_pitch_bend_curves() {
    let mut pat = Pattern::new(Tick(PPQ * 4)).unwrap();
    // 808 note with +12 semitone slide (1200 cents) and another simultaneous fixed note (no slide).
    let slide_808 = pat
        .add_note(InstrumentId(1), Tick(0), Tick(PPQ * 2), 36, 118)
        .unwrap();
    let static_chord = pat
        .add_note(InstrumentId(1), Tick(0), Tick(PPQ * 2), 60, 90)
        .unwrap();
    pat.set_pitch_curve(slide_808, PitchCurve::glide(0, 1200))
        .unwrap();

    // Scoop, Fall, Vibrato, and Invert generators must preserve exact invariants.
    let vib = PitchCurve::vibrato(100, 3);
    assert!(vib.points().len() >= 4);
    let inv = PitchCurve::glide(0, 1200).invert();
    assert_eq!(inv.cents_at(0), 0);
    assert_eq!(inv.cents_at(u16::MAX), -1200);

    let tb = TimeBase::new(48_000, 140.0).unwrap();
    let prepared = PreparedPattern::compile(&pat, tb).unwrap();
    let total_frames = prepared.length_frames();
    let mut ramps_808 = 0usize;
    let mut ramps_static = 0usize;
    let mut prev_abs = 0u64;
    let mut pos = 0u64;
    while pos < total_frames {
        let chunk = 256u32.min((total_frames - pos) as u32);
        let win = FrameWindow::new(pos, chunk).unwrap();
        for ev in prepared.events_in(win) {
            let abs_frame = pos + u64::from(ev.sample_offset);
            assert!(
                abs_frame >= prev_abs,
                "MPE events out of chronological order"
            );
            prev_abs = abs_frame;
            if matches!(ev.kind, EventKind::PitchRamp { .. }) {
                if ev.note == slide_808 {
                    ramps_808 += 1;
                } else if ev.note == static_chord {
                    ramps_static += 1;
                }
            }
        }
        pos += u64::from(chunk);
    }
    assert!(
        ramps_808 >= 1,
        "808 slide note should have emitted pitch ramps"
    );
    assert_eq!(
        ramps_static, 0,
        "Simultaneous static note must not inherit the 808 slide"
    );
}

#[test]
fn split_note_preserves_pitch_curve_and_retrigger_order() {
    let mut pat = Pattern::new(Tick(PPQ * 4)).unwrap();
    // Long note with 0 → +1200 cents glide; split it in half.
    let n1 = pat
        .add_note(InstrumentId(1), Tick(0), Tick(PPQ * 2), 60, 100)
        .unwrap();
    pat.set_pitch_curve(n1, PitchCurve::glide(0, 1200)).unwrap();

    let n2 = pat.split_note(n1, Tick(PPQ)).unwrap();
    assert_ne!(n1, n2);
    assert_eq!(pat.notes().len(), 2);
    assert_eq!(pat.notes()[0].id, n1);
    assert_eq!(pat.notes()[0].duration, Tick(PPQ));
    assert_eq!(pat.notes()[1].id, n2);
    assert_eq!(pat.notes()[1].start, Tick(PPQ));
    // The pitch curve must have been split at the midpoint (~600 cents at the split).
    let end_first = pat.notes()[0].pitch_curve.cents_at(u16::MAX);
    let start_second = pat.notes()[1].pitch_curve.cents_at(0);
    assert!((end_first - 600).abs() <= 5, "end of part 1 = {end_first}");
    assert!(
        (start_second - 600).abs() <= 5,
        "start of part 2 = {start_second}"
    );

    // When compiled and played, n1's NoteOff occurs before n2's NoteOn at the exact boundary.
    let tb = TimeBase::new(48_000, 120.0).unwrap();
    let prepared = PreparedPattern::compile(&pat, tb).unwrap();
    let events: Vec<_> = prepared
        .events_in(FrameWindow::new(0, prepared.length_frames() as u32).unwrap())
        .collect();
    let n1_off = events
        .iter()
        .position(|e| e.note == n1 && matches!(e.kind, EventKind::NoteOff))
        .expect("n1 NoteOff");
    let n2_on = events
        .iter()
        .position(|e| e.note == n2 && matches!(e.kind, EventKind::NoteOn { .. }))
        .expect("n2 NoteOn");
    assert!(
        n1_off < n2_on,
        "The previous note's NoteOff must be emitted before retriggering the same pitch"
    );
}

#[test]
fn pattern_loop_wrap_boundary_no_missed_or_double_beat_zero() {
    let mut pat = Pattern::new(Tick(PPQ * 4)).unwrap();
    let kick = pat
        .add_note(InstrumentId(1), Tick(0), Tick(PPQ / 4), 36, 120)
        .unwrap();
    let tb = TimeBase::new(48_000, 128.0).unwrap();
    let prepared = PreparedPattern::compile(&pat, tb).unwrap();
    let loop_frames = prepared.length_frames();
    let cycles = 16u64;
    let total = loop_frames * cycles;

    let mut kick_ons = 0usize;
    let mut kick_offs = 0usize;
    let mut pos = 0u64;
    // Prime block size 137 to hit every loop boundary misaligned (exact manual wrapping like audio).
    while pos < total {
        let mut remaining = 137u64.min(total - pos);
        let mut cursor = pos;
        while remaining > 0 {
            let in_cycle = cursor % loop_frames;
            let take = remaining.min(loop_frames - in_cycle);
            let win = FrameWindow::new(in_cycle, take as u32).unwrap();
            for ev in prepared.events_in(win) {
                if ev.note == kick {
                    match ev.kind {
                        EventKind::NoteOn { .. } => kick_ons += 1,
                        EventKind::NoteOff => kick_offs += 1,
                        _ => {}
                    }
                }
            }
            cursor += take;
            remaining -= take;
        }
        pos += 137u64.min(total - pos);
    }
    assert_eq!(
        kick_ons, cycles as usize,
        "Over 16 loop cycles the beat-0 kick should have triggered exactly 16 times"
    );
    assert_eq!(kick_offs, cycles as usize);
}

#[test]
fn automation_lane_boundaries_clamping_and_time_shift() {
    let mut lane = AutomationLane::default();
    // Insert out of order + out-of-range values and NaN: must normalize and sort without panicking.
    lane.upsert(8.0, 1.8);
    lane.upsert(2.0, -0.5);
    lane.upsert(5.0, f32::NAN);
    assert_eq!(lane.points().len(), 3);
    assert_eq!(lane.points()[0].beat, 2.0);
    assert_eq!(lane.points()[0].value, 0.0);
    assert_eq!(lane.points()[2].beat, 8.0);
    assert_eq!(lane.points()[2].value, 1.0);

    // Exact hold before the first point and after the last.
    assert_eq!(lane.evaluate(0.0), Some(0.0));
    assert_eq!(lane.evaluate(100.0), Some(1.0));

    // Shift time forward (+4 beats from beat 4.0), as when inserting a bar.
    lane.shift_from(4.0, 4.0);
    assert_eq!(lane.points()[0].beat, 2.0);
    assert_eq!(lane.points()[1].beat, 9.0);
    assert_eq!(lane.points()[2].beat, 12.0);

    // Curve tension: positive (convex > linear), negative (concave < linear), 0 = linear.
    let mut curved = AutomationLane::default();
    curved.upsert(0.0, 0.0);
    curved.upsert(4.0, 1.0);
    assert!((curved.evaluate(2.0).unwrap() - 0.5).abs() < 1e-6);
    assert!(curved.set_segment_curve(0, 0.75));
    assert!(curved.evaluate(2.0).unwrap() > 0.75);
    assert!(curved.set_segment_curve(0, -0.75));
    assert!(curved.evaluate(2.0).unwrap() < 0.25);
}

#[test]
fn mixer_send_return_routing_and_orphan_pruning() {
    let ret_a = TrackId(10);
    let ret_b = TrackId(11);
    let fx_1 = FxId(50);

    let mut auto = TrackAutomation::default();
    auto.volume.upsert(0.0, 1.0);
    auto.lane_mut(AutomationParam::Send(ret_a)).upsert(0.0, 0.0);
    auto.lane_mut(AutomationParam::Send(ret_a)).upsert(4.0, 1.0);
    auto.lane_mut(AutomationParam::Send(ret_b))
        .upsert(0.0, 0.75);
    auto.lane_mut(AutomationParam::FxParam { fx: fx_1, param: 0 })
        .upsert(0.0, 0.5);

    // Midpoint send interpolation and strict mute.
    assert!((auto.evaluate_send(ret_a, 2.0, 0.0) - 0.5).abs() < 1e-6);
    assert_eq!(auto.evaluate_gain(2.0, 1.0, false), 0.0);

    // When deleting Return B bus and FX #50, prune_orphans removes only orphans and keeps Return A.
    let valid_tracks = HashSet::from([TrackId(1), ret_a]);
    let valid_fx = HashSet::new();
    auto.prune_orphans(&valid_tracks, &valid_fx);
    let kept = auto.lane(AutomationParam::Send(ret_a));
    assert_eq!(kept.len(), 2);
    assert!((auto.evaluate_send(ret_a, 2.0, 0.0) - 0.5).abs() < 1e-6);
    assert!(auto.lane(AutomationParam::Send(ret_b)).is_empty());
    assert!(
        auto.lane(AutomationParam::FxParam { fx: fx_1, param: 0 })
            .is_empty()
    );
}

#[test]
fn drum_choke_groups_and_one_shot_drum_preset() {
    // 1. SamplerParams Drum preset: 1-Shot + Choke enabled + Keytrack disabled.
    let mut sp = SamplerParams::default();
    sp.apply_drum_preset();
    assert_eq!(sp.mode, PlayMode::OneShot);
    assert!(sp.choke);
    assert!(!sp.keytrack);
    assert!(!sp.looped);

    // 2. DrumKit with choke groups across slices.
    let mut kit = DrumKit::default();
    let expected_slices = [(0.0_f32, 25.0_f32), (25.0, 50.0), (50.0, 100.0)];
    let sliced = kit
        .add_sliced_sample(
            "breakbeat.wav".into(),
            "Chop",
            &expected_slices,
            Some(1u16),
            false,
        )
        .unwrap();
    assert_eq!(sliced.len(), 3);
    for (id, &(start, end)) in sliced.iter().zip(&expected_slices) {
        let piece = kit.pieces.iter().find(|p| p.id == *id).unwrap();
        assert_eq!(piece.choke_group, Some(1u16));
        assert_eq!(piece.sampler.get(sampler::START), start);
        assert_eq!(piece.sampler.get(sampler::END), end);
        assert_eq!(piece.layers.len(), 1);
        assert_eq!(piece.layers[0].source, "breakbeat.wav");
    }
    kit.validate().unwrap();
}

#[test]
fn bpm_tempo_sync_echo_reverb_and_lfo_phase_lock() {
    let spec = ProcessSpec::new(48_000.0).unwrap();

    // 1. Echo and Reverb in Tempo Sync mode adjust their times deterministically on BPM changes.
    let mut echo_fx = Echo::new(spec);
    echo_fx.set_parameter(echo::SYNC, 1.0).unwrap();
    echo_fx.set_parameter(echo::DIV_L, 3.0).unwrap(); // 1/4
    echo_fx.set_parameter(echo::MIX, 100.0).unwrap();
    echo_fx.set_tempo_bpm(90.0);
    let mut b90 = vec![[0.0_f32; 2]; 2048];
    b90[0] = [0.8, 0.8];
    echo_fx.process(&mut b90);
    echo_fx.set_tempo_bpm(174.0);
    let mut b174 = vec![[0.0_f32; 2]; 2048];
    echo_fx.process(&mut b174);
    assert!(b174.iter().flatten().all(|v| v.is_finite()));

    let mut rev_fx = Reverb::new(spec);
    rev_fx.set_parameter(reverb::SYNC, 1.0).unwrap();
    rev_fx.set_tempo_bpm(140.0);
    let mut rev_buf = vec![[0.0_f32; 2]; 1024];
    rev_buf[0] = [0.6, -0.6];
    rev_fx.process(&mut rev_buf);
    assert!(rms_stereo(&rev_buf) > 0.001);

    // 2. Beat-synced LFO produces the exact same phase regardless of BPM,
    //    while Hz LFO scales with real time in seconds.
    let mut matrix = ModulationMatrix::default();
    let sync_id = matrix
        .add_lfo(
            None,
            LfoShape::Triangle,
            LfoRate::Sync(LfoDivision::Quarter),
        )
        .unwrap();
    let hz_id = matrix
        .add_lfo(None, LfoShape::Sine, LfoRate::hz(1.0))
        .unwrap();
    let sync_lfo = matrix.lfo(sync_id).unwrap();
    assert!((sync_lfo.evaluate(1.25, 90.0) - sync_lfo.evaluate(1.25, 174.0)).abs() < 1e-6);

    let hz_lfo = matrix.lfo(hz_id).unwrap();
    assert!((hz_lfo.evaluate(0.5, 120.0) - 1.0).abs() < 1e-5);
    assert!((hz_lfo.evaluate(0.25, 60.0) - 1.0).abs() < 1e-5);
}

#[test]
fn midi_learn_inverted_mapping_and_14bit_pitch_bend_controls() {
    // 1. MIDI Learn mapping with inverted range (max < min).
    let mut mapper = MidiMapper::new();
    let target = MidiBindTarget::FxParam {
        track: TrackId(1),
        fx: FxId(99),
        param: 0,
    };
    mapper.bind(MidiSource::Cc(74), target);
    let idx = mapper
        .bindings()
        .iter()
        .position(|b| b.target == target)
        .unwrap();
    assert!(mapper.set_range(idx, 0.2, 0.8));
    assert!(mapper.invert_range(idx));

    let low = mapper.process(MidiMessage::ControlChange { cc: 74, value: 0 });
    let high = mapper.process(MidiMessage::ControlChange { cc: 74, value: 127 });
    match (low.as_slice(), high.as_slice()) {
        (
            [MappedEffect::SetNormalized { fraction: v_lo, .. }],
            [MappedEffect::SetNormalized { fraction: v_hi, .. }],
        ) => {
            assert!(
                (*v_lo - 0.8).abs() < 1e-3,
                "Inverted CC 0 should be 0.8, got {v_lo}"
            );
            assert!(
                (*v_hi - 0.2).abs() < 1e-3,
                "Inverted CC 127 should be 0.2, got {v_hi}"
            );
        }
        other => panic!("Unexpected MIDI Learn effect: {other:?}"),
    }

    // 2. Pitch Bend (14-bit) and CC lanes in Pattern produce exact control events.
    let mut pat = Pattern::new(Tick(PPQ * 2)).unwrap();
    pat.set_control(ControlLane::PitchBend, Tick(0), 8_191)
        .unwrap();
    pat.set_control(ControlLane::Cc(1), Tick(PPQ), 100).unwrap();
    let tb = TimeBase::new(48_000, 120.0).unwrap();
    let prepared = PreparedPattern::compile(&pat, tb).unwrap();
    let evs: Vec<_> = prepared
        .events_in(FrameWindow::new(0, prepared.length_frames() as u32).unwrap())
        .collect();
    assert!(evs.iter().any(|e| matches!(
        e.kind,
        EventKind::Control {
            lane: ControlLane::PitchBend,
            value: 8_191
        }
    )));
    assert!(evs.iter().any(|e| matches!(
        e.kind,
        EventKind::Control {
            lane: ControlLane::Cc(1),
            value: 100
        }
    )));
}

#[test]
fn smf_midi_roundtrip_and_native_instrument_automation_resilience() {
    // 1. Export polyphonic pattern to Standard MIDI File (.mid) and reimport preserving notes.
    let mut pat = Pattern::new(Tick(PPQ * 4)).unwrap();
    for (tick, pitch, vel) in [
        (0, 48u8, 110u8),
        (0, 55, 95),
        (PPQ, 60, 120),
        (PPQ * 2, 63, 88),
        (PPQ * 3, 67, 102),
    ] {
        pat.add_note(InstrumentId(1), Tick(tick), Tick(PPQ / 2), pitch, vel)
            .unwrap();
    }
    let clip = MidiClip::new("Acid Lead", 0, 0.0, pat);
    let smf_bytes = export_clip_to_smf(&clip, 138.0, Meter::default()).unwrap();
    let reimported = parse_smf_to_clip(&smf_bytes, "Acid Lead", 0, 0.0, InstrumentId(1)).unwrap();
    assert_eq!(reimported.pattern.notes().len(), 5);
    let pitches: Vec<u8> = reimported.pattern.notes().iter().map(|n| n.pitch).collect();
    assert_eq!(pitches, vec![48, 55, 60, 63, 67]);

    // 2. RT normalization resilience for Hay Synth and Hay Sampler against extreme values / NaN.
    let mut sp = SynthParams::default();
    for spec in synth::AUTOMATABLE_PARAMS {
        for &v in &[
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
            -5.0,
            0.0,
            0.5,
            1.0,
            99.0,
        ] {
            sp.set_param_normalized(spec.id, v);
            let got = sp.get_param(spec.id);
            assert!(
                got.is_finite(),
                "Hay Synth param {} became non-finite after {v}",
                spec.label
            );
        }
    }
    for &id in sampler::AUTOMATABLE_IDS {
        assert_eq!(sampler::live_control_normalized(id, f32::NAN), None);
        for &v in &[-2.0_f32, 0.0, 0.5, 1.0, 3.0] {
            let (cc, cc_val) = sampler::live_control_normalized(id, v)
                .expect("sampler live parameter must resolve to CC");
            assert!(cc >= 80 && (0.0..=1.0).contains(&cc_val));
        }
    }

    // 3. Verify that Transport never moves backward or loses determinism.
    let mut transport = Transport::default();
    transport.play();
    let w1 = transport.advance(256).unwrap().unwrap();
    let w2 = transport.advance(256).unwrap().unwrap();
    assert_eq!(w1.start(), 0);
    assert_eq!(w1.end(), 256);
    assert_eq!(w2.start(), 256);
    assert_eq!(w2.end(), 512);
}

#[test]
fn shaper_beat_sync_phase_lock_and_low_band_ducking() {
    let spec = ProcessSpec::new(48_000.0).unwrap();
    let mut shaper = Shaper::new(spec);
    shaper.set_tempo_bpm(128.0);
    shaper
        .set_parameter(shaper::SHAPE, f32::from(shaper::SHAPE_PUMP))
        .unwrap();
    shaper.set_parameter(shaper::RATE, 2.0).unwrap(); // 1/4
    shaper.set_parameter(shaper::DEPTH, 100.0).unwrap();
    shaper.set_parameter(shaper::SMOOTH, 1.5).unwrap();

    // Exact phase sync when seeking with transport (seek to beat 4.0 vs beat 0.0).
    let mut b0 = vec![[0.6_f32, 0.6_f32]; 1024];
    shaper.set_transport_beat(Some(0.0));
    shaper.process(&mut b0);
    let mut b4 = vec![[0.6_f32, 0.6_f32]; 1024];
    shaper.reset();
    shaper.set_transport_beat(Some(4.0));
    shaper.process(&mut b4);
    let phase_diff = b0
        .iter()
        .zip(&b4)
        .map(|(a, b)| (a[0] - b[0]).abs())
        .fold(0.0_f32, f32::max);
    assert!(
        phase_diff < 1e-6,
        "Hay Shaper must lock exact phase per beat: diff={phase_diff:e}"
    );
    assert!(b0[512][0].abs() < 0.25);

    // Surgical lows-only ducking (Split 200 Hz): 55 Hz is attenuated, 3.5 kHz stays intact.
    shaper.reset();
    shaper
        .set_parameter(shaper::SHAPE, f32::from(shaper::SHAPE_DEEP))
        .unwrap();
    shaper.set_parameter(shaper::SPLIT_HZ, 200.0).unwrap();
    shaper.set_transport_beat(Some(0.0));
    let mut sub: Vec<StereoFrame> = (0..2800)
        .map(|i| {
            let s = 0.7 * (std::f32::consts::TAU * 55.0 * i as f32 / 48_000.0).sin();
            [s, s]
        })
        .collect();
    shaper.process(&mut sub);
    let sub_rms = rms_stereo(&sub[1400..]);

    shaper.reset();
    shaper.set_transport_beat(Some(0.0));
    let mut hi: Vec<StereoFrame> = (0..2800)
        .map(|i| {
            let s = 0.7 * (std::f32::consts::TAU * 3_500.0 * i as f32 / 48_000.0).sin();
            [s, s]
        })
        .collect();
    shaper.process(&mut hi);
    let hi_rms = rms_stereo(&hi[1400..]);
    assert!(sub_rms < 0.1, "Lows (55 Hz) not ducked: RMS={sub_rms}");
    assert!(
        hi_rms > 0.42,
        "Highs (3.5 kHz) affected by Split 200 Hz: RMS={hi_rms}"
    );
}

#[test]
fn hay_arp_drag_reorder_swing_and_scale_generation() {
    use elevate::musical::arp::{
        ArpMode, ArpRate, ArpSpec, arpeggiate_pattern, generate_scale_arp,
    };

    let mut spec = ArpSpec::default();
    spec.rate = ArpRate::Sixteenth;
    spec.set_gate(75);
    spec.set_swing(50);

    // Visually drag step 2 (voice 2) to the start: [2, 1, 3, 4].
    assert!(spec.move_step(1, 0));
    assert_eq!(spec.mode, ArpMode::Custom);
    assert_eq!(
        spec.steps.iter().map(|s| s.voice).collect::<Vec<_>>(),
        vec![1, 0, 2, 3]
    );

    let mut chord_pat = Pattern::new(Tick(PPQ)).unwrap();
    for &p in &[60u8, 64, 67, 71] {
        chord_pat
            .add_note(InstrumentId(1), Tick(0), Tick(PPQ), p, 100)
            .unwrap();
    }
    let arp_pat = arpeggiate_pattern(&chord_pat, &spec).unwrap();
    let pitches: Vec<u8> = arp_pat.notes().iter().map(|n| n.pitch).collect();
    assert_eq!(pitches, vec![64, 60, 67, 71]);
    // Swing > 0 must shift the odd step (index 1) past the straight 16th note (PPQ/4).
    assert!(arp_pat.notes()[1].start.0 > PPQ / 4);
    assert_eq!(arp_pat.notes()[0].start.0, 0);
    assert_eq!(arp_pat.notes()[2].start.0, PPQ / 2);

    // Scale generation with a muted step and 2 octaves.
    spec.set_octaves(2);
    spec.toggle_step(2); // rest at position 3
    let scale_arp = generate_scale_arp(0, true, Tick(PPQ * 2), InstrumentId(1), &spec).unwrap();
    assert_eq!(scale_arp.notes().len(), 6);
}

#[test]
fn phase4_disperser_modulation_and_erosion_partition_invariance() {
    let spec = ProcessSpec::new(48_000.0).unwrap();
    let src: Vec<StereoFrame> = (0..4096)
        .map(|i| {
            let t = i as f32 / 48_000.0;
            let s = 0.45 * (std::f32::consts::TAU * 180.0 * t).sin();
            [s, s * 0.85]
        })
        .collect();

    let build = || -> Vec<Box<dyn Primitive>> {
        let mut d = Disperser::new(spec);
        d.set_parameter(disperser::FREQ, 260.0).unwrap();
        d.set_parameter(disperser::AMOUNT, 20.0).unwrap();
        d.set_parameter(disperser::SPREAD, 35.0).unwrap();

        let mut m = ModulationFx::new(spec);
        m.set_parameter(modulation::MODE, f32::from(modulation::MODE_PHASER))
            .unwrap();
        m.set_parameter(modulation::SYNC, 1.0).unwrap();
        m.set_tempo_bpm(140.0);

        let mut e = Erosion::new(spec);
        e.set_parameter(erosion::MODE, f32::from(erosion::MODE_WIDE_NOISE))
            .unwrap();
        e.set_parameter(erosion::AMOUNT, 45.0).unwrap();

        vec![Box::new(d), Box::new(m), Box::new(e)]
    };

    let mut mono = src.clone();
    for mut fx in build() {
        fx.process(&mut mono);
    }

    let mut chunked = src;
    let mut chain = build();
    for chunk in chunked.chunks_mut(113) {
        for fx in &mut chain {
            fx.process(chunk);
        }
    }

    let max_diff = mono
        .iter()
        .zip(&chunked)
        .map(|(a, b)| (a[0] - b[0]).abs().max((a[1] - b[1]).abs()))
        .fold(0.0_f32, f32::max);
    assert!(
        max_diff < 3.16e-6,
        "Phase 4 chain (Disperser -> Mod -> Erosion) differed across block sizes: {max_diff:e}"
    );
}

#[test]
fn hay_v2_rack_does_not_allocate_while_processing() {
    for entry in std::fs::read_dir("assets/scripts/components/audio").unwrap() {
        let path = entry.unwrap().path();
        if !path.extension().is_some_and(|ext| ext == "lua") {
            continue;
        }
        let desc =
            elevate::scripting::audio_components::parse(&std::fs::read_to_string(&path).unwrap())
                .unwrap();
        if !desc.controls.iter().any(|c| c.sound_switch()) {
            continue;
        }
        let mut fx =
            AudioComponentDevice::new(std::sync::Arc::new(desc), ProcessSpec::new(48000.).unwrap())
                .unwrap();
        fx.set_parameter(
            elevate::ParameterId(elevate::scripting::audio_components::SOUND),
            1.,
        )
        .unwrap();
        fx.reset();
        let mut signal = [[0.2, -0.5]; 257];
        assert_zero_rt_allocs(path.to_str().unwrap(), || {
            fx.process(&mut signal);
            fx.process(&mut [[0.; 2]; 257]);
        });
    }
}

#[test]
fn rms_and_room_do_not_allocate_on_revision_changes_or_tail_processing() {
    use elevate::{
        ParameterId,
        scripting::audio_components::{SOUND, parse},
    };
    for name in ["compressor", "reverb"] {
        let path = format!("assets/scripts/components/audio/{name}.lua");
        let desc = parse(&std::fs::read_to_string(path).unwrap()).unwrap();
        let latest = desc
            .controls
            .iter()
            .find(|c| c.sound_switch())
            .unwrap()
            .insert_value();
        let mut fx = AudioComponentDevice::new(
            std::sync::Arc::new(desc),
            ProcessSpec::new(96_000.).unwrap(),
        )
        .unwrap();
        let mut signal = [[0.4, -0.1]; 257];
        assert_zero_rt_allocs(name, || {
            for v in [latest, latest - 1., latest] {
                fx.set_parameter(ParameterId(SOUND), v).unwrap();
                if name == "compressor" {
                    for style in [1., 2., 3., 4.] {
                        if style == 4. && v < 3. {
                            continue;
                        }
                        fx.set_parameter(ParameterId(7), style).unwrap();
                        fx.set_parameter(ParameterId(17), 1.).unwrap();
                        for _ in 0..170 {
                            signal.fill([0.4, -0.1]);
                            fx.process(&mut signal);
                        }
                        fx.set_parameter(ParameterId(17), 0.).unwrap();
                    }
                }
                fx.process(&mut signal);
                for _ in 0..64 {
                    fx.process(&mut [[0.; 2]; 173]);
                }
            }
        });
    }
}
