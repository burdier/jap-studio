use super::*;
use crate::audio::effects::{ComponentEffect, Plan, Rack};
use elevate::musical::fx::FxId;
use rtrb::RingBuffer;

#[test]
fn monitor_processor_routes_live_input_through_track_fx_and_applies_active_gate() {
    let (mut tx, rx) = RingBuffer::<[f32; 2]>::new(4096);
    let shared = MonitorShared::new(false);

    // Connect Hay Echo (10 ms, 100% wet) to the monitor's live rack.
    let desc = Arc::new(
        elevate::scripting::audio_components::parse(include_str!(
            "../../../assets/scripts/components/audio/echo.lua"
        ))
        .unwrap(),
    );
    let echo = ComponentEffect::prepare(desc, 48_000).unwrap();
    echo.set(1, 10.0).unwrap();
    echo.set(2, 10.0).unwrap();
    echo.set(7, 0.0).unwrap(); // no wobble
    echo.set(8, 100.0).unwrap(); // 100% wet
    let rack = Rack::new(Plan::Component(FxId(501), echo, None), 0);
    shared.fx.set_rack(Some(rack), 48_000);
    shared.gain.store(0.5_f32.to_bits(), Ordering::Relaxed);

    let mut proc = MonitorProcessor::new(rx, &shared, 48_000);

    // Let the delay-time ramp and anti-click gate settle (~120 ms).
    let mut warmup = [[0.0_f32; 2]; 256];
    for _ in 0..24 {
        for _ in 0..256 {
            let _ = tx.push([0.0, 0.0]);
        }
        proc.render(&shared, &mut warmup);
    }

    // Inject impulse + silence into the ring buffer
    tx.push([1.0, 1.0]).unwrap();
    for _ in 1..1024 {
        tx.push([0.0, 0.0]).unwrap();
    }
    let mut out = [[0.0_f32; 2]; 1024];
    for chunk in out.chunks_mut(256) {
        proc.render(&shared, chunk);
    }

    // Processed echo should appear around ~480 samples, attenuated by the fader (0.5).
    let echo_peak = out[475..490]
        .iter()
        .map(|f| f[0].abs())
        .fold(0.0_f32, f32::max);
    assert!(
        echo_peak > 0.12 && echo_peak < 0.65,
        "expected live echo through monitor rack, got {echo_peak}"
    );

    // When active is disabled (e.g. track muted or Auto mode during Play), it fades smoothly to silence.
    shared.active.store(false, Ordering::Release);
    for _ in 0..512 {
        tx.push([0.8, 0.8]).unwrap();
    }
    let mut muted_out = [[0.0_f32; 2]; 512];
    proc.render(&shared, &mut muted_out[..256]);
    proc.render(&shared, &mut muted_out[256..]);
    assert!(
        muted_out[511][0].abs() < 1e-3,
        "disabled monitor should fade to silence, got {:?}",
        muted_out[511]
    );
}

#[test]
fn monitor_latency_reports_buffer_ring_and_fx_pdc_in_ms() {
    let lat = MonitorLatency {
        sample_rate: 48_000,
        io_buffer_frames: 256,
        ring_frames: 128,
        fx_pdc_frames: 96,
    };
    assert_eq!(lat.total_frames(), 480);
    assert!((lat.total_ms() - 10.0).abs() < 1e-4);
    assert!((lat.fx_pdc_ms() - 2.0).abs() < 1e-4);

    let (mut tx, rx) = RingBuffer::<[f32; 2]>::new(1024);
    let shared = MonitorShared::new(false);
    for _ in 0..320 {
        tx.push([0.1, 0.1]).unwrap();
    }
    let mut proc = MonitorProcessor::new(rx, &shared, 48_000);
    let mut out = [[0.0_f32; 2]; 128];
    proc.render(&shared, &mut out);
    assert_eq!(shared.queued_frames.load(Ordering::Relaxed), 320);
}

#[test]
fn full_4096_frame_period_is_not_a_clock_drift() {
    let (mut tx, rx) = RingBuffer::new(8192);
    let shared = MonitorShared::new(true);
    shared.input_block.store(4096, Ordering::Relaxed);
    let mut p = MonitorProcessor::new(rx, &shared, 48000);
    for i in 0..4096 {
        tx.push([i as f32 / 4096.; 2]).unwrap();
    }
    let mut out = [[0.; 2]; 4096];
    for part in out.chunks_mut(512) {
        p.render(&shared, part);
    }
    assert_eq!(shared.skipped.load(Ordering::Relaxed), 0);
    assert_eq!(shared.missing.load(Ordering::Relaxed), 0);
    assert!(out[511][0] > 0.05 && out[511][0] < 0.15);
    assert!(out[4095][0] > 0.5);
}
#[test]
fn dropout_decays_to_zero_then_crossfades_back_without_counting_startup() {
    let (mut tx, rx) = RingBuffer::new(1024);
    let shared = MonitorShared::new(true);
    let mut p = MonitorProcessor::new(rx, &shared, 48000);
    let mut out = [[0.; 2]; 512];
    p.render(&shared, &mut out);
    assert_eq!(shared.missing.load(Ordering::Relaxed), 0);
    for _ in 0..512 {
        tx.push([0.75; 2]).unwrap();
    }
    p.render(&shared, &mut out);
    p.render(&shared, &mut out);
    assert_eq!(out[511], [0.; 2]);
    assert_eq!(shared.missing.load(Ordering::Relaxed), 512);
    for _ in 0..512 {
        tx.push([-0.8; 2]).unwrap();
    }
    p.render(&shared, &mut out);
    assert!(out[0][0].abs() < 0.03 && out[48][0] < -0.45);
    assert!(out.windows(2).all(|w| (w[0][0] - w[1][0]).abs() < 0.03));
}
#[test]
fn disabled_monitor_drains_input_without_feeding_hidden_echo() {
    let (mut tx, rx) = RingBuffer::new(1024);
    let shared = MonitorShared::new(true);
    shared.active.store(false, Ordering::Release);
    let mut p = MonitorProcessor::new(rx, &shared, 48000);
    for _ in 0..512 {
        tx.push([0.8; 2]).unwrap();
    }
    let mut out = [[0.; 2]; 512];
    p.render(&shared, &mut out);
    assert_eq!(p.last_frame, [0.; 2]);
    assert_eq!(p.consumer.slots(), 0);
    shared.active.store(true, Ordering::Release);
    p.render(&shared, &mut out);
    assert_eq!(out, [[0.; 2]; 512]);
}
#[test]
fn stalled_consumer_bounds_drift_and_reports_exact_skip() {
    let (mut tx, rx) = RingBuffer::new(8192);
    let shared = MonitorShared::new(true);
    for _ in 0..4096 {
        tx.push([0.42; 2]).unwrap();
    }
    let mut p = MonitorProcessor::new(rx, &shared, 48000);
    p.render(&shared, &mut [[0.; 2]; 256]);
    assert_eq!(shared.skipped.load(Ordering::Relaxed), 4096 - 512);
    assert_eq!(p.consumer.slots(), 256);
}
