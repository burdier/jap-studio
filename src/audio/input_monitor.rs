//! Real-time input monitoring (Ableton-style `Off | Auto | In`):
//! captures from the configured input interface, passes through a lock-free ring buffer (`rtrb`)
//! with adaptive drift control, processes the track's live FX rack, and routes to output
//! with anti-clipping protection (`soft_ceiling`) and zero RT allocations.
use super::{
    effects::Rack,
    fx_gain::{FxGain, PreparedFxGain},
    stereo_pan::StereoPan,
};
mod streams;
use rtrb::Consumer;
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicU32, Ordering},
};

const RING_CAPACITY_FRAMES: usize = 8192;

/// Ableton Live-style monitoring mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MonitorMode {
    /// Input muted.
    Off,
    /// Always monitor live input through track FX (during both Play and Stop).
    In,
    /// Monitor live input while stopped or recording; muted during normal playback.
    Auto,
}

impl MonitorMode {
    pub fn next(self) -> Self {
        match self {
            Self::Off => Self::In,
            Self::In => Self::Auto,
            Self::Auto => Self::Off,
        }
    }

    pub fn badge(self) -> &'static str {
        match self {
            Self::Off => "MON",
            Self::In => "IN",
            Self::Auto => "AUTO",
        }
    }
}

/// Breakdown of live monitoring latency (I/O buffer + ring buffer + FX rack PDC).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct MonitorLatency {
    pub sample_rate: u32,
    pub io_buffer_frames: u32,
    pub ring_frames: u32,
    pub fx_pdc_frames: u32,
}

impl MonitorLatency {
    pub fn total_frames(self) -> u32 {
        self.io_buffer_frames
            .saturating_add(self.ring_frames)
            .saturating_add(self.fx_pdc_frames)
    }

    pub fn total_ms(self) -> f32 {
        self.frames_to_ms(self.total_frames())
    }

    pub fn io_ms(self) -> f32 {
        self.frames_to_ms(self.io_buffer_frames)
    }

    pub fn ring_ms(self) -> f32 {
        self.frames_to_ms(self.ring_frames)
    }

    pub fn fx_pdc_ms(self) -> f32 {
        self.frames_to_ms(self.fx_pdc_frames)
    }

    fn frames_to_ms(self, frames: u32) -> f32 {
        if self.sample_rate == 0 {
            0.0
        } else {
            frames as f32 * 1000.0 / self.sample_rate as f32
        }
    }
}

pub(crate) struct MonitorShared {
    active: AtomicBool,
    stereo: AtomicBool,
    gain: AtomicU32,
    pan: StereoPan,
    fx: FxGain,
    in_peak: AtomicU32,
    out_peak: AtomicU32,
    queued_frames: AtomicU32,
    fx_latency_frames: AtomicU32,
    failed: AtomicBool,
    lost: AtomicU32,
    skipped: AtomicU32,
    missing: AtomicU32,
    invalid: AtomicU32,
    input_block: AtomicU32,
    output_block: AtomicU32,
}

impl MonitorShared {
    pub fn new(stereo: bool) -> Self {
        Self {
            active: AtomicBool::new(true),
            stereo: AtomicBool::new(stereo),
            gain: AtomicU32::new(1.0_f32.to_bits()),
            pan: StereoPan::new(0.0),
            fx: FxGain::new(1.0),
            in_peak: AtomicU32::new(0),
            out_peak: AtomicU32::new(0),
            queued_frames: AtomicU32::new(0),
            fx_latency_frames: AtomicU32::new(0),
            failed: AtomicBool::new(false),
            lost: AtomicU32::new(0),
            skipped: AtomicU32::new(0),
            missing: AtomicU32::new(0),
            invalid: AtomicU32::new(0),
            input_block: AtomicU32::new(0),
            output_block: AtomicU32::new(0),
        }
    }
}

/// RT output state of the input monitor, reusable in hardware-free unit tests.
pub(crate) struct MonitorProcessor {
    consumer: Consumer<[f32; 2]>,
    fx: PreparedFxGain,
    gate: f32,
    smooth_gain: f32,
    last_frame: [f32; 2],
    recovery_start: [f32; 2],
    remaining: usize,
    started: bool,
    rate: u32,
}

impl MonitorProcessor {
    pub fn new(consumer: Consumer<[f32; 2]>, shared: &MonitorShared, rate: u32) -> Self {
        Self {
            consumer,
            fx: shared.fx.prepare(),
            gate: 0.0,
            smooth_gain: f32::from_bits(shared.gain.load(Ordering::Relaxed)),
            last_frame: [0.0; 2],
            recovery_start: [0.; 2],
            remaining: 0,
            started: false,
            rate: rate.max(8_000),
        }
    }

    /// Drains the ring buffer with drift control, processes FX + volume + pan, and outputs
    /// `frames` ready to write to the audio device (no allocations or blocking).
    pub fn render(&mut self, shared: &MonitorShared, frames: &mut [[f32; 2]]) {
        let len = frames.len();
        if len == 0 {
            return;
        }
        // Budget drift in *hardware* periods, not 512-frame processing slices.
        let block = len
            .max(shared.input_block.load(Ordering::Relaxed) as usize)
            .max(shared.output_block.load(Ordering::Relaxed) as usize)
            .min(RING_CAPACITY_FRAMES);
        let max_queued = (block * 4).max(2048).min(RING_CAPACITY_FRAMES - 1);
        let target_queued = (block * 2).max(512).min(RING_CAPACITY_FRAMES / 2);
        let active =
            shared.active.load(Ordering::Acquire) && !shared.failed.load(Ordering::Acquire);
        let fade = (self.rate as usize / 1000).max(1);
        let available = self.consumer.slots();
        if available > max_queued && available > block {
            let drop_count = available - target_queued;
            if active {
                shared
                    .skipped
                    .fetch_add(drop_count as u32, Ordering::Relaxed);
            }
            self.recovery_start = self.last_frame;
            self.remaining = fade;
            for _ in 0..drop_count {
                if self.consumer.pop().is_err() {
                    break;
                }
            }
        }
        let queued = self.consumer.slots().min(u32::MAX as usize) as u32;
        shared.queued_frames.store(queued, Ordering::Relaxed);

        let mut missing = 0;
        for frame in frames.iter_mut() {
            let next = self.consumer.pop().ok();
            if active && let Some(mut sample) = next {
                self.started = true;
                if self.remaining != 0 {
                    let mix = 1. - (self.remaining - 1) as f32 / fade as f32;
                    for (v, start) in sample.iter_mut().zip(self.recovery_start) {
                        *v = start + (*v - start) * mix;
                    }
                    self.remaining -= 1;
                }
                self.last_frame = sample;
            } else {
                if active && self.started {
                    missing += 1;
                }
                for x in &mut self.last_frame {
                    *x = if x.abs() < 1e-12 { 0. } else { *x * 0.92 };
                }
                self.recovery_start = self.last_frame;
                self.remaining = fade;
            }
            *frame = self.last_frame;
        }
        if missing > 0 {
            shared.missing.fetch_add(missing, Ordering::Relaxed);
        }

        // Process the entire live FX chain of the monitored track.
        self.fx
            .process_timed_automated(&shared.fx, frames, None, None);

        let target_active = if active { 1.0_f32 } else { 0.0_f32 };
        let target_gain = f32::from_bits(shared.gain.load(Ordering::Relaxed)).clamp(0.0, 2.0);
        let ramp_step = 1.0 / (self.rate as f32 * 0.004).max(1.0); // ~4 ms anti-click

        for frame in frames.iter_mut() {
            self.gate += (target_active - self.gate).clamp(-ramp_step, ramp_step);
            self.smooth_gain += (target_gain - self.smooth_gain).clamp(-ramp_step, ramp_step);
            let scale = self.gate * self.smooth_gain;
            frame[0] *= scale;
            frame[1] *= scale;
        }
        shared.pan.apply(frames);

        let mut block_peak = 0.0_f32;
        for frame in frames.iter() {
            block_peak = block_peak.max(frame[0].abs().max(frame[1].abs()));
        }
        let prev = f32::from_bits(shared.out_peak.load(Ordering::Relaxed));
        let smoothed = block_peak.max(prev * 0.78);
        shared.out_peak.store(smoothed.to_bits(), Ordering::Relaxed);
    }
}

pub(crate) struct InputMonitor {
    _input_stream: cpal::Stream,
    _output_stream: cpal::Stream,
    shared: Arc<MonitorShared>,
    pub output_rate: u32,
    pub io_buffer_frames: u32,
    pub input_device_name: String,
    pub has_pair: bool,
}

impl InputMonitor {
    pub fn set_active(&self, active: bool) {
        self.shared.active.store(active, Ordering::Release);
    }

    pub fn set_stereo(&self, stereo: bool) {
        self.shared.stereo.store(stereo, Ordering::Release);
    }

    pub fn set_mix(&self, gain: f32, pan: f32) {
        self.shared
            .gain
            .store(gain.clamp(0.0, 2.0).to_bits(), Ordering::Relaxed);
        self.shared.pan.set(pan);
    }

    pub fn set_fx(&self, rack: Option<Arc<Rack>>, fx_gain: f32) {
        let fx_pdc = rack
            .as_ref()
            .map_or(0, |r| r.latency_samples().min(u64::from(u32::MAX)) as u32);
        self.shared
            .fx_latency_frames
            .store(fx_pdc, Ordering::Relaxed);
        self.shared.fx.set(fx_gain);
        self.shared.fx.set_rack(rack, self.output_rate);
    }

    pub fn latency(&self) -> MonitorLatency {
        MonitorLatency {
            sample_rate: self.output_rate,
            io_buffer_frames: self.io_buffer_frames,
            ring_frames: self.shared.queued_frames.load(Ordering::Relaxed),
            fx_pdc_frames: self.shared.fx_latency_frames.load(Ordering::Relaxed),
        }
    }

    pub fn losses(&self) -> [u32; 4] {
        let shared = &self.shared;
        [
            &shared.lost,
            &shared.skipped,
            &shared.missing,
            &shared.invalid,
        ]
        .map(|x| x.load(Ordering::Relaxed))
    }

    pub fn input_peak(&self) -> f32 {
        f32::from_bits(self.shared.in_peak.load(Ordering::Relaxed))
    }

    pub fn output_peak(&self) -> f32 {
        f32::from_bits(self.shared.out_peak.load(Ordering::Relaxed))
    }

    pub fn failed(&self) -> bool {
        self.shared.failed.load(Ordering::Relaxed)
    }
}

#[cfg(test)]
mod tests;
