//! Shared stream negotiation and channel routing. Always query devices outside the callback.
use super::device::AudioConfig;
use cpal::{BufferSize, SampleFormat, SupportedBufferSize, traits::DeviceTrait};

pub(super) fn supported_format(format: SampleFormat) -> bool {
    matches!(
        format,
        SampleFormat::F32 | SampleFormat::I16 | SampleFormat::I32 | SampleFormat::U16
    )
}
pub(crate) struct StreamSetup {
    pub config: cpal::StreamConfig,
    pub format: SampleFormat,
    pub first_channel: u16,
}

pub(super) fn choose_output_config(
    device: &cpal::Device,
    options: &AudioConfig,
) -> Result<StreamSetup, String> {
    choose_config(device, options, false)
}
pub(super) fn choose_input_config(
    device: &cpal::Device,
    options: &AudioConfig,
) -> Result<StreamSetup, String> {
    choose_config(device, options, true)
}
fn choose_config(
    device: &cpal::Device,
    options: &AudioConfig,
    input: bool,
) -> Result<StreamSetup, String> {
    let rate = match options.sample_rate {
        Some(rate) => rate,
        None => if input {
            device.default_input_config()
        } else {
            device.default_output_config()
        }
        .map_err(|e| e.to_string())?
        .sample_rate(),
    };
    let first = if input {
        options.input_channel
    } else {
        options.output_pair
    };
    let needed = first
        .checked_add(if input { 1 } else { 2 })
        .ok_or("Channels out of range")?;
    let ranges: Vec<cpal::SupportedStreamConfigRange> = if input {
        device
            .supported_input_configs()
            .map_err(|e| e.to_string())?
            .collect()
    } else {
        device
            .supported_output_configs()
            .map_err(|e| e.to_string())?
            .collect()
    };
    let mut choices: Vec<_> = ranges
        .into_iter()
        .filter(|r| {
            r.channels() >= needed
                && r.channels() <= 256
                && supported_format(r.sample_format())
                && rate >= r.min_sample_rate()
                && rate <= r.max_sample_rate()
                && options.buffer_frames.is_none_or(|size| {
                    size > 0
                        && match r.buffer_size() {
                            SupportedBufferSize::Range { min, max } => size >= *min && size <= *max,
                            SupportedBufferSize::Unknown => false,
                        }
                })
        })
        .collect();
    choices.sort_by_key(|r| (r.channels(), r.sample_format() != SampleFormat::F32));
    let range = choices.first().ok_or_else(|| format!("The {} does not support {} Hz, channel {}, and the chosen buffer size. Try Auto or check its capabilities.", if input { "input" } else { "output" }, rate, needed))?;
    let supported = range.clone().with_sample_rate(rate);
    let format = supported.sample_format();
    let mut config = supported.config();
    config.buffer_size = options
        .buffer_frames
        .map_or(BufferSize::Default, BufferSize::Fixed);
    Ok(StreamSetup {
        config,
        format,
        first_channel: first,
    })
}

/// Transparent soft ceiling above -0.5 dBFS: prevents hard digital clipping
/// without altering the signal below ±0.94.
#[inline]
fn soft_ceiling(sample: f32) -> f32 {
    if !sample.is_finite() {
        return 0.0;
    }
    const KNEE: f32 = 0.94;
    let abs = sample.abs();
    if abs <= KNEE {
        sample
    } else {
        let excess = (abs - KNEE) / (1.0 - KNEE);
        sample.signum() * (KNEE + (1.0 - KNEE) * excess.tanh())
    }
}

/// Routes the stereo master to the chosen output pair; mutes all other outputs.
/// Allocation-free; conversion and routing are bounded by the received block.
pub(super) fn write_stereo<T: cpal::SizedSample + cpal::FromSample<f32>>(
    output: &mut [T],
    frames: &[[f32; 2]],
    channels: usize,
    first: usize,
) {
    write_guarded(output, frames, channels, first, &super::safety::MONITORS);
}

fn write_guarded<T: cpal::SizedSample + cpal::FromSample<f32>>(
    output: &mut [T],
    frames: &[[f32; 2]],
    channels: usize,
    first: usize,
    guard: &super::safety::Cutout,
) {
    output.fill(T::from_sample(0.0));
    if channels < 2 || first >= channels - 1 || guard.block(frames) {
        return;
    }
    for (destination, frame) in output.chunks_exact_mut(channels).zip(frames) {
        destination[first] = T::from_sample(soft_ceiling(frame[0]));
        destination[first + 1] = T::from_sample(soft_ceiling(frame[1]));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_samples_never_reach_either_monitor_channel() {
        let guard = super::super::safety::Cutout::new();
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, f32::MAX, -1e22] {
            let mut out = [f32::NAN; 20];
            write_guarded(&mut out, &[[0.2, -0.4], [bad, 0.25]], 4, 2, &guard);
            assert_eq!(out, [0.; 20]);
            let mut pcm = [0u16; 8];
            write_guarded(&mut pcm, &[[0.2, -0.4]], 4, 0, &guard);
            assert_eq!(pcm, [32768; 8]);
            guard.rearm(guard.incident().unwrap());
        }
    }

    #[test]
    fn output_preserves_normal_levels_and_zeroes_unrouted_channels() {
        let frames = [[-0.94, 0.94], [0.025, -0.63]];
        let mut out = [1.0f32; 4];
        write_stereo(&mut out, &frames, 2, 0);
        assert_eq!(out, [-0.94, 0.94, 0.025, -0.63]);
        let mut pcm = [0u16; 8];
        write_stereo(&mut pcm, &frames, 4, 1);
        for frame in pcm.chunks_exact(4) {
            assert_eq!((frame[0], frame[3]), (32768, 32768));
        }
    }
}
