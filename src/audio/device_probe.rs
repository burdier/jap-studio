//! Input/output probe: standalone temporary stream, no files or monitoring.
use super::{
    device::AudioConfig,
    output::{StreamSetup, capture_config, choose_output_config},
};
use cpal::{
    FromSample, Sample, SampleFormat, SizedSample,
    traits::{DeviceTrait, StreamTrait},
};
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicU32, Ordering},
};
#[derive(Default)]
struct ProbeState {
    epoch: u32,
    armed: AtomicBool,
    cancelled: AtomicBool,
    peak: AtomicU32,
    frames: AtomicU32,
    failed: AtomicBool,
    finished: AtomicBool,
}
pub(crate) struct DeviceProbe {
    _stream: cpal::Stream,
    state: Arc<ProbeState>,
    pub input: bool,
    pub rate: u32,
}
impl DeviceProbe {
    pub fn start(config: &AudioConfig, input: bool, epoch: u32) -> Result<Self, String> {
        let device = config.device(input)?;
        let setup = if input {
            capture_config(&device, config, true)?
        } else {
            choose_output_config(&device, config)?
        };
        let state = Arc::new(ProbeState {
            epoch,
            ..Default::default()
        });
        let rate = setup.config.sample_rate;
        let stream = match setup.format {
            SampleFormat::F32 => build::<f32>(&device, setup, input, state.clone()),
            SampleFormat::I16 => build::<i16>(&device, setup, input, state.clone()),
            SampleFormat::I32 => build::<i32>(&device, setup, input, state.clone()),
            SampleFormat::U16 => build::<u16>(&device, setup, input, state.clone()),
            _ => Err("Unsupported format for device probe".into()),
        }?;
        stream.play().map_err(|e| e.to_string())?;
        Ok(Self {
            _stream: stream,
            state,
            input,
            rate,
        })
    }
    /// The stream starts silent. Only a still-visible dialog can authorize the tone.
    pub fn arm(&self) {
        self.state.armed.store(true, Ordering::Release);
    }
    pub fn cancelled(&self) -> bool {
        self.state.cancelled.load(Ordering::Acquire)
    }

    pub fn level(&self) -> f32 {
        f32::from_bits(self.state.peak.load(Ordering::Relaxed)).clamp(0., 1.)
    }
    pub fn frames(&self) -> u32 {
        self.state.frames.load(Ordering::Relaxed)
    }
    pub fn failed(&self) -> bool {
        self.state.failed.load(Ordering::Relaxed)
    }
    pub fn finished(&self) -> bool {
        self.state.finished.load(Ordering::Acquire)
    }
}
fn input_peak<T: Sample>(data: &[T], channels: usize, first: usize) -> Option<f32>
where
    f32: FromSample<T>,
{
    if channels == 0 || first >= channels || !data.len().is_multiple_of(channels) {
        return None;
    }
    let mut peak = 0.0_f32;
    for frame in data.chunks_exact(channels) {
        for &x in frame[first..].iter().take(2) {
            let value = f32::from_sample(x);
            if !value.is_finite() || value.abs() >= 8. {
                return None;
            }
            peak = peak.max(value.abs());
        }
    }
    Some(peak)
}

fn probe_allowed(gate: &super::safety::Cutout, epoch: u32) -> bool {
    !super::safety::Cutout::muted(epoch) && gate.state() == epoch
}

fn build<T>(
    device: &cpal::Device,
    setup: StreamSetup,
    input: bool,
    state: Arc<ProbeState>,
) -> Result<cpal::Stream, String>
where
    T: SizedSample + FromSample<f32>,
    f32: FromSample<T>,
{
    let channels = usize::from(setup.config.channels);
    let first = usize::from(setup.first_channel);
    let error_state = state.clone();
    if input {
        device.build_input_stream(
            setup.config,
            move |data: &[T], _: &cpal::InputCallbackInfo| {
                let Some(peak) = input_peak(data, channels, first) else {
                    state.failed.store(true, Ordering::Release);
                    state.peak.store(0, Ordering::Relaxed);
                    return;
                };
                state.peak.store(peak.to_bits(), Ordering::Relaxed);
                state
                    .frames
                    .store((data.len() / channels) as u32, Ordering::Relaxed);
            },
            move |error| {
                if !super::priority::recovered(error.kind()) {
                    error_state.failed.store(true, Ordering::Relaxed);
                }
            },
            None,
        )
    } else {
        let rate = f64::from(setup.config.sample_rate);
        let epoch = state.epoch;
        let mut position = 0_u64;
        let length = (rate * 2.) as u64;
        device.build_output_stream(
            setup.config,
            move |data: &mut [T], _: &cpal::OutputCallbackInfo| {
                data.fill(T::from_sample(0.));
                if !state.armed.load(Ordering::Acquire) || state.finished.load(Ordering::Acquire) {
                    return;
                }
                if !probe_allowed(&super::safety::MONITORS, epoch)
                    || state.failed.load(Ordering::Acquire)
                {
                    state.cancelled.store(true, Ordering::Release);
                    state.finished.store(true, Ordering::Release);
                    return;
                }
                for frame in data.chunks_exact_mut(channels) {
                    if position >= length {
                        break;
                    }
                    let ramp = (position.min(length - position) as f64 / 128.).min(1.);
                    let value = ((position as f64 * 440. * std::f64::consts::TAU / rate).sin()
                        * 0.063
                        * ramp) as f32;
                    frame[first] = T::from_sample(value);
                    frame[first + 1] = T::from_sample(value);
                    position += 1;
                }
                state
                    .frames
                    .store((data.len() / channels) as u32, Ordering::Relaxed);
                if !probe_allowed(&super::safety::MONITORS, epoch) {
                    data.fill(T::from_sample(0.));
                    state.cancelled.store(true, Ordering::Release);
                    state.finished.store(true, Ordering::Release);
                    return;
                }
                state.finished.store(position >= length, Ordering::Relaxed);
            },
            move |error| {
                if !super::priority::recovered(error.kind()) {
                    error_state.failed.store(true, Ordering::Relaxed);
                }
            },
            None,
        )
    }
    .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn input_probe_observes_right_channel_and_rejects_damaged_pairs() {
        assert_eq!(input_peak(&[0.99f32, 0., -0.75, 0.9], 4, 1), Some(0.75));
        assert_eq!(input_peak(&[0.1f32], 1, 0), Some(0.1));
        assert_eq!(input_peak(&[0.1f32, f32::NAN], 2, 0), None);
        assert_eq!(input_peak(&[0.1f32], 2, 0), None);
    }
    #[test]
    fn test_tone_never_resumes_after_cut_and_rearm() {
        let gate = crate::audio::safety::Cutout::new();
        let epoch = gate.state();
        gate.mute();
        assert!(!probe_allowed(&gate, gate.state()));
        gate.rearm(gate.incident().unwrap());
        assert!(!probe_allowed(&gate, epoch));
        assert!(probe_allowed(&gate, gate.state()));
    }
}
