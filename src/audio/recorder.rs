//! Real-time audio recording via CPAL + lock-free ring buffer (`rtrb`)
//! + streaming IEEE 32-bit float WAV writer thread. No GPUI or I/O in the RT callback.
mod writer;
use super::{device::AudioConfig, output::choose_input_config};
use cpal::{
    Sample, SampleFormat, SizedSample,
    traits::{DeviceTrait, StreamTrait},
};
use rtrb::{Producer, RingBuffer};
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering},
    },
    thread::{self, JoinHandle},
};
use writer::run_wav_writer;

const RING_CAPACITY_FRAMES: usize = 131_072; // ~2.7 s @ 48 kHz

pub(crate) struct RecordedTake {
    pub path: PathBuf,
    pub sample_rate: u32,
    pub frames: u64,
    pub dropped_frames: u64,
    pub device_xruns: u32,
    pub stereo: bool,
}

// Index on the input clock, including frames that did not fit in the ring.
// An xrun reported by the driver has no known length and is counted separately.
type CapturedFrame = (u64, [f32; 2]);

#[derive(Default)]
struct RecorderShared {
    capturing: AtomicBool,
    stop_writer: AtomicBool,
    peak: AtomicU32,
    elapsed_frames: AtomicU64,
    dropped_frames: AtomicU64,
    device_xruns: AtomicU32,
    failed: AtomicBool,
}

impl RecorderShared {
    fn stream_error(&self, kind: cpal::ErrorKind) {
        if kind == cpal::ErrorKind::Xrun {
            if self.capturing.load(Ordering::Acquire) {
                self.device_xruns.fetch_add(1, Ordering::Relaxed);
            }
        } else if !super::priority::recovered(kind) {
            self.failed.store(true, Ordering::Release);
        }
    }
}

pub(crate) struct AudioRecorder {
    stream: Option<cpal::Stream>,
    writer: Option<JoinHandle<Result<u64, String>>>,
    shared: Arc<RecorderShared>,
    path: PathBuf,
    pub sample_rate: u32,
    pub stereo: bool,
    pub device_name: String,
}

impl AudioRecorder {
    /// Opens the configured input device and starts RT capture + WAV writer thread.
    /// If `start_capturing` is `false` (e.g., during count-in), the live meter runs
    /// immediately without writing audio until `set_capturing(true)` is called.
    pub fn start(
        config: &AudioConfig,
        output_path: PathBuf,
        stereo: bool,
        start_capturing: bool,
    ) -> Result<Self, String> {
        let device = config.device(true)?;
        let device_name = device
            .description()
            .map(|d| d.name().to_string())
            .unwrap_or_else(|_| "Default input".into());
        let setup = choose_input_config(&device, config)?;
        let sample_rate = setup.config.sample_rate;
        let channels = usize::from(setup.config.channels);
        let first = usize::from(setup.first_channel).min(channels.saturating_sub(1));
        let effective_stereo = stereo && first + 1 < channels;

        if let Some(parent) = output_path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("Could not create {}: {e}", parent.display()))?;
        }

        let (producer, consumer) = RingBuffer::<CapturedFrame>::new(RING_CAPACITY_FRAMES);
        let shared = Arc::new(RecorderShared {
            capturing: AtomicBool::new(start_capturing),
            ..Default::default()
        });

        let writer_path = output_path.clone();
        let writer_shared = shared.clone();
        let writer = thread::Builder::new()
            .name("hay-wav-recorder".into())
            .spawn(move || run_wav_writer(&writer_path, sample_rate, consumer, &writer_shared))
            .map_err(|e| format!("Could not start recording thread: {e}"))?;

        let stream = match setup.format {
            SampleFormat::F32 => build_input_stream::<f32>(
                &device,
                setup.config,
                channels,
                first,
                effective_stereo,
                producer,
                shared.clone(),
            ),
            SampleFormat::I16 => build_input_stream::<i16>(
                &device,
                setup.config,
                channels,
                first,
                effective_stereo,
                producer,
                shared.clone(),
            ),
            SampleFormat::I32 => build_input_stream::<i32>(
                &device,
                setup.config,
                channels,
                first,
                effective_stereo,
                producer,
                shared.clone(),
            ),
            SampleFormat::U16 => build_input_stream::<u16>(
                &device,
                setup.config,
                channels,
                first,
                effective_stereo,
                producer,
                shared.clone(),
            ),
            _ => Err("Unsupported audio input format".into()),
        };

        let stream = match stream {
            Ok(s) => s,
            Err(err) => {
                shared.stop_writer.store(true, Ordering::Release);
                let _ = writer.join();
                let _ = std::fs::remove_file(&output_path);
                return Err(err);
            }
        };

        if let Err(err) = stream.play() {
            drop(stream);
            shared.stop_writer.store(true, Ordering::Release);
            let _ = writer.join();
            let _ = std::fs::remove_file(&output_path);
            return Err(format!("Could not start audio input: {err}"));
        }

        Ok(Self {
            stream: Some(stream),
            writer: Some(writer),
            shared,
            path: output_path,
            sample_rate,
            stereo: effective_stereo,
            device_name,
        })
    }

    pub fn set_capturing(&self, active: bool) {
        self.shared.capturing.store(active, Ordering::Release);
    }

    pub fn peak(&self) -> f32 {
        f32::from_bits(self.shared.peak.load(Ordering::Relaxed))
    }

    pub fn captured_seconds(&self) -> f64 {
        self.shared.elapsed_frames.load(Ordering::Relaxed) as f64 / f64::from(self.sample_rate)
    }

    pub fn failed(&self) -> bool {
        // The writer can exit before Stop on a file or disk error. Poll from the
        // UI so recording stops promptly and finish() can report the actual error.
        self.shared.failed.load(Ordering::Relaxed)
            || self.writer.as_ref().is_some_and(JoinHandle::is_finished)
    }

    /// Stops the input stream, flushes the ring buffer to disk, and finalizes the WAV header.
    pub fn finish(mut self) -> Result<RecordedTake, String> {
        self.shared.capturing.store(false, Ordering::Release);
        drop(self.stream.take());
        self.shared.stop_writer.store(true, Ordering::Release);
        let frames = match self.writer.take() {
            Some(handle) => handle
                .join()
                .map_err(|_| "Recording writer thread was interrupted".to_string())??,
            None => 0,
        };
        let dropped_frames = self.shared.dropped_frames.load(Ordering::Relaxed);
        if frames == 0 {
            let _ = std::fs::remove_file(&self.path);
        }
        Ok(RecordedTake {
            path: self.path.clone(),
            sample_rate: self.sample_rate,
            frames,
            dropped_frames,
            device_xruns: self.shared.device_xruns.load(Ordering::Relaxed),
            stereo: self.stereo,
        })
    }
}

impl Drop for AudioRecorder {
    fn drop(&mut self) {
        self.shared.capturing.store(false, Ordering::Release);
        drop(self.stream.take());
        self.shared.stop_writer.store(true, Ordering::Release);
        if let Some(handle) = self.writer.take() {
            let _ = handle.join();
        }
    }
}

fn build_input_stream<T: SizedSample + Sample>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    channels: usize,
    first: usize,
    stereo: bool,
    mut producer: Producer<CapturedFrame>,
    shared: Arc<RecorderShared>,
) -> Result<cpal::Stream, String>
where
    f32: cpal::FromSample<T>,
{
    let err_shared = shared.clone();
    let mut index = 0u64;
    let mut priority = crate::audio::priority::Priority::stream();
    device
        .build_input_stream(
            config,
            move |data: &[T], _: &cpal::InputCallbackInfo| {
                priority.entered();
                let active = shared.capturing.load(Ordering::Acquire);
                let mut block_peak = 0.0_f32;
                let mut dropped = 0u64;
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
                    if active {
                        if producer.push((index, [l, r])).is_err() {
                            dropped += 1;
                        }
                        index += 1;
                    }
                }
                let prev = f32::from_bits(shared.peak.load(Ordering::Relaxed));
                let smoothed = block_peak.max(prev * 0.72);
                shared.peak.store(smoothed.to_bits(), Ordering::Relaxed);
                if active {
                    shared.elapsed_frames.store(index, Ordering::Release);
                }
                if dropped > 0 {
                    shared.dropped_frames.fetch_add(dropped, Ordering::Relaxed);
                }
            },
            move |err| err_shared.stream_error(err.kind()),
            None,
        )
        .map_err(|e| format!("Could not open audio input: {e}"))
}

#[cfg(test)]
mod tests;
