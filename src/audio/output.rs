//! Shared stream negotiation and channel routing. Always query devices outside the callback.
use super::device::AudioConfig;
use cpal::{BufferSize, SampleFormat, SupportedBufferSize, traits::DeviceTrait};

pub(super) fn supported_format(format: SampleFormat) -> bool {
    matches!(
        format,
        SampleFormat::F32 | SampleFormat::I16 | SampleFormat::I32 | SampleFormat::U16
    )
}
// PipeWire can expose max=0 before its clock metadata arrives.
fn unknown_size(size: &SupportedBufferSize) -> bool {
    matches!(
        size,
        SupportedBufferSize::Unknown | SupportedBufferSize::Range { max: 0, .. }
    )
}

/// The picker and the actual stream must agree, including drivers that
/// accept a request but don't advertise a range (e.g. some shared devices).
pub(super) fn supports_stream(
    range: &cpal::SupportedStreamConfigRange,
    needed: u16,
    rate: Option<u32>,
    frames: Option<u32>,
) -> bool {
    (needed..=256).contains(&range.channels())
        && supported_format(range.sample_format())
        && rate.is_none_or(|hz| (range.min_sample_rate()..=range.max_sample_rate()).contains(&hz))
        && frames.is_none_or(|size| {
            (1..=8192).contains(&size)
                && if unknown_size(range.buffer_size()) {
                    size >= 32
                } else {
                    matches!(range.buffer_size(), SupportedBufferSize::Range { min, max } if (*min..=*max).contains(&size))
                }
        })
}

pub(crate) struct StreamSetup {
    pub config: cpal::StreamConfig,
    pub format: SampleFormat,
    pub first_channel: u16,
    pub unverified_size: bool,
}

pub(super) fn choose_output_config(
    device: &cpal::Device,
    options: &AudioConfig,
) -> Result<StreamSetup, String> {
    choose_config(device, options, false, 2)
}
pub(super) fn choose_input_config(
    device: &cpal::Device,
    options: &AudioConfig,
) -> Result<StreamSetup, String> {
    choose_config(device, options, true, 1)
}
/// A mono-only device can still record mono, but never pick a mono format
/// when a requested stereo pair is available at the configured rate.
pub(super) fn capture_config(
    device: &cpal::Device,
    options: &AudioConfig,
    stereo: bool,
) -> Result<StreamSetup, String> {
    if stereo {
        match choose_config(device, options, true, 2) {
            Ok(pair) => return Ok(pair),
            Err(error) if options.system_audio() => return Err(error),
            _ => {}
        }
    }
    choose_input_config(device, options)
}
fn choose_config(
    device: &cpal::Device,
    options: &AudioConfig,
    input: bool,
    width: u16,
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
    if !(8000..=768000).contains(&rate) {
        return Err(format!("Unsupported live sample rate: {rate} Hz"));
    }
    let first = if input {
        options.input_channel
    } else {
        options.output_pair
    };
    let needed = first.checked_add(width).ok_or("Channels out of range")?;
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
        .filter(|range| supports_stream(range, needed, Some(rate), options.buffer_frames))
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
        unverified_size: options.buffer_frames.is_some() && unknown_size(range.buffer_size()),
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

use super::safety::{Cutout, Detector, Fault, MONITORS, Source};

/// One history per live stream. All channels are cleared when a fault is
/// found, including audio written before a later chunk in the same callback.
pub(super) struct Monitor<'a> {
    gate: &'a Cutout,
    source: Source,
    rate: u32,
    detector: Detector,
    epoch: u32,
    fade_left: u32,
}
impl Monitor<'static> {
    pub fn new(source: Source, rate: u32) -> Self {
        Self::with_gate(&MONITORS, source, rate)
    }
}
impl<'a> Monitor<'a> {
    fn with_gate(gate: &'a Cutout, source: Source, rate: u32) -> Self {
        Self {
            gate,
            source,
            rate,
            detector: Detector::new(rate),
            epoch: gate.state(),
            fade_left: 0,
        }
    }
    pub fn begin(&mut self) {
        let state = self.gate.state();
        if self.epoch != state {
            self.epoch = state;
            self.detector = Detector::new(self.rate);
            self.fade_left = self.fade_length();
        }
    }

    fn fade_length(&self) -> u32 {
        (self.rate / 25).max(1)
    }

    pub fn write<T: cpal::SizedSample + cpal::FromSample<f32>>(
        &mut self,
        output: &mut [T],
        frames: &[[f32; 2]],
        channels: usize,
        first: usize,
    ) {
        output.fill(T::from_sample(0.));
        if Cutout::muted(self.epoch) || self.gate.state() != self.epoch {
            return;
        }
        if channels < 2
            || first >= channels - 1
            || frames.len() != output.len() / channels
            || output.len() % channels != 0
        {
            self.gate.trip(self.source, Fault::Format);
            return;
        }
        if let Some(reason) = self.detector.inspect(frames) {
            self.gate.trip(self.source, reason);
            return;
        }
        let length = self.fade_length() as f32;
        for (dest, &[left, right]) in output.chunks_exact_mut(channels).zip(frames) {
            let (l, r) = (soft_ceiling(left), soft_ceiling(right));
            let (l, r) = if self.fade_left > 0 {
                let scale = 1. - self.fade_left as f32 / length;
                self.fade_left -= 1;
                (l * scale, r * scale)
            } else {
                (l, r)
            };
            dest[first] = T::from_sample(l);
            dest[first + 1] = T::from_sample(r);
        }
    }

    pub fn finish<T: cpal::SizedSample + cpal::FromSample<f32>>(&self, output: &mut [T]) {
        if Cutout::muted(self.epoch) || self.gate.state() != self.epoch {
            output.fill(T::from_sample(0.));
        }
    }
}

// Catch invalid sums before the metronome's normal clipping stage.
#[inline]
pub(super) fn click_sum(sample: f32, click: f32) -> f32 {
    let sum = sample + click;
    if !sum.is_finite() || sum.abs() >= 8. {
        MONITORS.trip(
            Source::Playback,
            if sum.is_finite() {
                Fault::Peak
            } else {
                Fault::Invalid
            },
        );
        0.
    } else {
        sum.clamp(-1., 1.)
    }
}

#[cfg(test)]
pub(super) fn write_stereo<T: cpal::SizedSample + cpal::FromSample<f32>>(
    output: &mut [T],
    frames: &[[f32; 2]],
    channels: usize,
    first: usize,
) {
    let gate = Cutout::new();
    let mut monitor = Monitor::with_gate(&gate, Source::Playback, 48000);
    monitor.begin();
    monitor.write(output, frames, channels, first);
    monitor.finish(output);
}

#[cfg(test)]
#[path = "safety/tests.rs"]
mod tests;
