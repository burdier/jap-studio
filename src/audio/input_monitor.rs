//! Real-time input monitoring (Ableton-style `Off | Auto | In`):
//! captures from the configured input interface, passes through a lock-free ring buffer (`rtrb`)
//! with adaptive drift control, processes the track's live FX rack, and routes to output
//! with anti-clipping protection (`soft_ceiling`) and zero RT allocations.
use super::{
    device::AudioConfig,
    effects::Rack,
    fx_gain::{FxGain, PreparedFxGain},
    output::{choose_input_config, choose_output_config},
    stereo_pan::StereoPan,
};
use cpal::{
    Sample, SampleFormat, SizedSample,
    traits::{DeviceTrait, StreamTrait},
};
use rtrb::{Consumer, Producer, RingBuffer};
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicU32, Ordering},
};

const RING_CAPACITY_FRAMES: usize = 8192;
const RT_BLOCK_MAX: usize = 512;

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
        // Adaptive clock-drift control between input and output:
        // prevents latency from growing above ~4 blocks (~15-20 ms @ 48 kHz).
        let max_queued = (len * 4).max(2048);
        let target_queued = (len * 2).max(512);
        let available = self.consumer.slots();
        if available > max_queued {
            let drop_count = available - target_queued;
            for _ in 0..drop_count {
                if self.consumer.pop().is_err() {
                    break;
                }
            }
        }
        let queued = self.consumer.slots().min(u32::MAX as usize) as u32;
        shared.queued_frames.store(queued, Ordering::Relaxed);

        for frame in frames.iter_mut() {
            if let Ok(sample) = self.consumer.pop() {
                self.last_frame = sample;
                *frame = sample;
            } else {
                // Smooth underrun decay toward silence (prevents digital clicks).
                self.last_frame[0] *= 0.92;
                self.last_frame[1] *= 0.92;
                *frame = self.last_frame;
            }
        }

        // Process the entire live FX chain of the monitored track.
        self.fx
            .process_timed_automated(&shared.fx, frames, None, None);

        let target_active = if shared.active.load(Ordering::Acquire) {
            1.0_f32
        } else {
            0.0_f32
        };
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
}

impl InputMonitor {
    /// Opens CPAL input and output streams connected via a lock-free ring buffer.
    pub fn start(
        config: &AudioConfig,
        stereo: bool,
        initial_rack: Option<Arc<Rack>>,
        initial_fx_gain: f32,
        initial_gain: f32,
        initial_pan: f32,
    ) -> Result<Self, String> {
        let in_device = config.device(true)?;
        let out_device = config.device(false)?;
        let input_device_name = in_device
            .description()
            .map(|d| d.name().to_string())
            .unwrap_or_else(|_| "Default input".into());

        let in_setup = choose_input_config(&in_device, config)?;
        let out_setup = choose_output_config(&out_device, config)?;
        let output_rate = out_setup.config.sample_rate;
        let fallback_buf = config.buffer_frames.unwrap_or(256);
        let in_buf = match in_setup.config.buffer_size {
            cpal::BufferSize::Fixed(n) => n,
            cpal::BufferSize::Default => fallback_buf,
        };
        let out_buf = match out_setup.config.buffer_size {
            cpal::BufferSize::Fixed(n) => n,
            cpal::BufferSize::Default => fallback_buf,
        };
        let io_buffer_frames = in_buf.saturating_add(out_buf);

        let shared = Arc::new(MonitorShared::new(stereo));
        let fx_pdc = initial_rack
            .as_ref()
            .map_or(0, |r| r.latency_samples().min(u64::from(u32::MAX)) as u32);
        shared.fx_latency_frames.store(fx_pdc, Ordering::Relaxed);
        shared.fx.set(initial_fx_gain);
        shared.fx.set_rack(initial_rack, output_rate);
        shared
            .gain
            .store(initial_gain.clamp(0.0, 2.0).to_bits(), Ordering::Relaxed);
        shared.pan.set(initial_pan);

        let (producer, consumer) = RingBuffer::<[f32; 2]>::new(RING_CAPACITY_FRAMES);
        let in_channels = usize::from(in_setup.config.channels);
        let in_first = usize::from(in_setup.first_channel).min(in_channels.saturating_sub(1));
        let out_channels = usize::from(out_setup.config.channels);
        let out_first = usize::from(out_setup.first_channel);

        let input_stream = match in_setup.format {
            SampleFormat::F32 => build_in_stream::<f32>(
                &in_device,
                in_setup.config,
                in_channels,
                in_first,
                producer,
                shared.clone(),
            ),
            SampleFormat::I16 => build_in_stream::<i16>(
                &in_device,
                in_setup.config,
                in_channels,
                in_first,
                producer,
                shared.clone(),
            ),
            SampleFormat::I32 => build_in_stream::<i32>(
                &in_device,
                in_setup.config,
                in_channels,
                in_first,
                producer,
                shared.clone(),
            ),
            SampleFormat::U16 => build_in_stream::<u16>(
                &in_device,
                in_setup.config,
                in_channels,
                in_first,
                producer,
                shared.clone(),
            ),
            _ => Err("Unsupported input format for monitoring".into()),
        }?;

        let processor = MonitorProcessor::new(consumer, &shared, output_rate);
        let output_stream = match out_setup.format {
            SampleFormat::F32 => build_out_stream::<f32>(
                &out_device,
                out_setup.config,
                out_channels,
                out_first,
                processor,
                shared.clone(),
            ),
            SampleFormat::I16 => build_out_stream::<i16>(
                &out_device,
                out_setup.config,
                out_channels,
                out_first,
                processor,
                shared.clone(),
            ),
            SampleFormat::I32 => build_out_stream::<i32>(
                &out_device,
                out_setup.config,
                out_channels,
                out_first,
                processor,
                shared.clone(),
            ),
            SampleFormat::U16 => build_out_stream::<u16>(
                &out_device,
                out_setup.config,
                out_channels,
                out_first,
                processor,
                shared.clone(),
            ),
            _ => Err("Unsupported output format for monitoring".into()),
        }?;

        input_stream
            .play()
            .map_err(|e| format!("Failed to start monitoring input: {e}"))?;
        output_stream
            .play()
            .map_err(|e| format!("Failed to start monitoring output: {e}"))?;

        Ok(Self {
            _input_stream: input_stream,
            _output_stream: output_stream,
            shared,
            output_rate,
            io_buffer_frames,
            input_device_name,
        })
    }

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

fn build_in_stream<T: SizedSample + Sample>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    channels: usize,
    first: usize,
    mut producer: Producer<[f32; 2]>,
    shared: Arc<MonitorShared>,
) -> Result<cpal::Stream, String>
where
    f32: cpal::FromSample<T>,
{
    let err_shared = shared.clone();
    let mut priority = crate::audio::priority::Priority::stream();
    device
        .build_input_stream(
            config,
            move |data: &[T], _: &cpal::InputCallbackInfo| {
                priority.entered();
                let stereo = shared.stereo.load(Ordering::Acquire) && first + 1 < channels;
                let mut block_peak = 0.0_f32;
                for frame in data.chunks_exact(channels) {
                    let raw_l: f32 = frame[first].to_sample();
                    let raw_r: f32 = if stereo {
                        frame[first + 1].to_sample()
                    } else {
                        raw_l
                    };
                    let l = if raw_l.is_finite() { raw_l } else { 0.0 };
                    let r = if raw_r.is_finite() { raw_r } else { 0.0 };
                    block_peak = block_peak.max(l.abs().max(r.abs()));
                    let _ = producer.push([l, r]);
                }
                let prev = f32::from_bits(shared.in_peak.load(Ordering::Relaxed));
                let smoothed = block_peak.max(prev * 0.72);
                shared.in_peak.store(smoothed.to_bits(), Ordering::Relaxed);
            },
            move |err| {
                if crate::audio::priority::recovered(err.kind()) {
                    return;
                }
                err_shared.failed.store(true, Ordering::Relaxed);
            },
            None,
        )
        .map_err(|e| format!("Failed to open monitoring input: {e}"))
}

fn build_out_stream<T: SizedSample + Sample + cpal::FromSample<f32>>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    channels: usize,
    first: usize,
    mut processor: MonitorProcessor,
    shared: Arc<MonitorShared>,
) -> Result<cpal::Stream, String> {
    let mut output_monitor =
        crate::audio::output::Monitor::new(crate::audio::safety::Source::Input, config.sample_rate);
    let err_shared = shared.clone();
    let mut priority = crate::audio::priority::Priority::stream();
    device
        .build_output_stream(
            config,
            move |output: &mut [T], _: &cpal::OutputCallbackInfo| {
                priority.entered();
                output_monitor.begin();
                let mut scratch = [[0.0_f32; 2]; RT_BLOCK_MAX];
                let total_frames = output.len() / channels;
                let mut offset = 0;
                while offset < total_frames {
                    let count = (total_frames - offset).min(RT_BLOCK_MAX);
                    let slice = &mut scratch[..count];
                    processor.render(&shared, slice);
                    let out_start = offset * channels;
                    let out_end = (offset + count) * channels;
                    output_monitor.write(&mut output[out_start..out_end], slice, channels, first);
                    offset += count;
                }
                output_monitor.finish(output);
            },
            move |err| {
                if crate::audio::priority::recovered(err.kind()) {
                    return;
                }
                err_shared.failed.store(true, Ordering::Relaxed);
            },
            None,
        )
        .map_err(|e| format!("Failed to open monitoring output: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::effects::{ComponentEffect, Plan, Rack};
    use elevate::musical::fx::FxId;

    #[test]
    fn monitor_processor_routes_live_input_through_track_fx_and_applies_active_gate() {
        let (mut tx, rx) = RingBuffer::<[f32; 2]>::new(4096);
        let shared = MonitorShared::new(false);

        // Connect Hay Echo (10 ms, 100% wet) to the monitor's live rack.
        let desc = Arc::new(
            elevate::scripting::audio_components::parse(include_str!(
                "../../assets/scripts/components/audio/echo.lua"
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
}
