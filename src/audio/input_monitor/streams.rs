//! Negotiate the device pair outside the callback and bridge it through the ring.
use super::*;
use crate::audio::{
    device::AudioConfig,
    output::{capture_config, choose_output_config},
};
use cpal::{
    Sample, SampleFormat, SizedSample,
    traits::{DeviceTrait, StreamTrait},
};
use rtrb::{Producer, RingBuffer};

const RT_BLOCK_MAX: usize = 512;

impl InputMonitor {
    /// Opens CPAL input and output streams connected via a lock-free ring buffer.
    pub fn start(
        config: &AudioConfig,
        stereo: bool,
        initial_active: bool,
        initial_rack: Option<Arc<Rack>>,
        initial_fx_gain: f32,
        initial_gain: f32,
        initial_pan: f32,
    ) -> Result<Self, String> {
        if config.system_audio() {
            return Err("Cannot monitor the system output back into itself".into());
        }
        let in_device = config.device(true)?;
        let out_device = config.device(false)?;
        let input_device_name = in_device
            .description()
            .map(|d| d.name().to_string())
            .unwrap_or_else(|_| "Default input".into());

        let out_setup = choose_output_config(&out_device, config)?;
        let output_rate = out_setup.config.sample_rate;
        let mut capture = config.clone();
        capture.sample_rate = Some(output_rate);
        // Reserve a pair where possible so switching mono → stereo works live.
        let in_setup = capture_config(&in_device, &capture, true)
            .map_err(|err| format!("Monitoring needs a shared rate of {output_rate} Hz. {err}"))?;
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
        shared.active.store(initial_active, Ordering::Release);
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
            has_pair: in_first + 1 < in_channels,
        })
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
                shared
                    .input_block
                    .store((data.len() / channels) as u32, Ordering::Relaxed);
                let active =
                    shared.active.load(Ordering::Acquire) && !shared.failed.load(Ordering::Acquire);
                let (mut invalid, mut lost) = (0, 0);
                let mut block_peak = 0.0_f32;
                for frame in data.chunks_exact(channels) {
                    let raw_l: f32 = frame[first].to_sample();
                    let raw_r: f32 = if stereo {
                        frame[first + 1].to_sample()
                    } else {
                        raw_l
                    };
                    let pair = if raw_l.abs() < 8. && raw_r.abs() < 8. {
                        [raw_l, raw_r]
                    } else {
                        if active && invalid == 0 {
                            use crate::audio::safety::{Fault, MONITORS, Source};
                            let reason = if raw_l.is_finite() && raw_r.is_finite() {
                                Fault::Peak
                            } else {
                                Fault::Invalid
                            };
                            MONITORS.trip(Source::Input, reason);
                        }
                        invalid += 1;
                        [0.; 2]
                    };
                    block_peak = block_peak.max(pair[0].abs().max(pair[1].abs()));
                    if producer.push(if active { pair } else { [0.; 2] }).is_err() && active {
                        lost += 1;
                    }
                }
                if lost > 0 {
                    shared.lost.fetch_add(lost, Ordering::Relaxed);
                }
                if invalid > 0 {
                    shared.invalid.fetch_add(invalid, Ordering::Relaxed);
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
                shared
                    .output_block
                    .store(total_frames as u32, Ordering::Relaxed);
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
