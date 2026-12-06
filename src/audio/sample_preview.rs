//! Frame-accurate audition of library audio files, independent of project clock and tracks.
use super::{
    AudioFile,
    device::AudioConfig,
    export::resample,
    output::{StreamSetup, choose_output_config, write_stereo},
};
use cpal::{
    FromSample, SampleFormat, SizedSample,
    traits::{DeviceTrait, StreamTrait},
};
use elevate::StereoFrame;
use std::{
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU8, AtomicUsize, Ordering::Relaxed},
    },
    time::Duration,
};

pub(crate) struct PreparedSamplePreview {
    device: cpal::Device,
    setup: StreamSetup,
    frames: Vec<StereoFrame>,
    looping: bool,
}

pub(crate) struct SamplePreview {
    // Close the stream before dropping the last reference to the PCM buffer.
    _stream: cpal::Stream,
    _frames: Arc<Vec<StereoFrame>>,
    state: Arc<PreviewState>,
}

struct PreviewState {
    looping: AtomicBool,
    paused: AtomicBool,
    playback: AtomicU8,
    position: AtomicUsize,
    seek_frame: AtomicUsize,
    level: AtomicU8,
    failed: AtomicBool,
}

const NO_SEEK: usize = usize::MAX;
const PLAYING: u8 = 0;
const REWIND: u8 = 1;
const FINISHED: u8 = 2;

impl PreparedSamplePreview {
    pub fn load(path: &Path, audio: &AudioConfig) -> Result<(Self, Option<(u8, i32)>), String> {
        let file = AudioFile::decode(path)?;
        let root = super::fundamental::stable_root(&file.frames, file.sample_rate);
        Ok((
            Self::from_frames(file.frames, file.sample_rate, audio, false)?,
            root,
        ))
    }

    pub fn load_synced(
        path: &Path,
        audio: &AudioConfig,
        target_bpm: f64,
    ) -> Result<(Self, Option<(u8, i32)>, f32), String> {
        let file = AudioFile::decode(path)?;
        let root = super::fundamental::stable_root(&file.frames, file.sample_rate);
        let source_bpm =
            super::sample_warp::estimate_loop_bpm(file.frames.len(), file.sample_rate, target_bpm);
        let frames = if target_bpm > 20.0
            && source_bpm > 20.0
            && (f64::from(source_bpm) - target_bpm).abs() > 0.25
        {
            let factor = (f64::from(source_bpm) / target_bpm).clamp(0.5, 2.0);
            super::sample_warp::warp(
                &file.frames,
                file.sample_rate,
                elevate::musical::sample_edit::WarpMode::Complex,
                factor,
            )?
        } else {
            file.frames
        };
        Ok((
            Self::from_frames(frames, file.sample_rate, audio, true)?,
            root,
            source_bpm,
        ))
    }

    pub fn phrase(
        path: &Path,
        mut clip: elevate::musical::clip::MidiClip,
        mut track: elevate::musical::track::Track,
        bpm: f64,
        root: u8,
        cents: i32,
        audio: &AudioConfig,
    ) -> Result<Self, String> {
        use super::{
            piano::{PreparedArrangementVoice, VoiceSource},
            sampler::{SampleAsset, SamplerSnapshot},
        };
        use elevate::{
            devices::sampler::{ROOT, SamplerParams, TUNE},
            musical::{arrangement_midi::PreparedMidiArrangement, model::InstrumentId},
        };
        let device = audio.device(false)?;
        let setup = choose_output_config(&device, audio)?;
        let rate = setup.config.sample_rate;
        let id = InstrumentId(1);
        track.instrument = Some(id);
        clip.start_beat = 0.0;
        clip.hilo_target = None;
        clip.drum_target = None;
        clip.props.muted = false;
        if clip.playback_pattern().notes().is_empty() {
            return Err("MIDI clip segment is empty".into());
        }
        let plan =
            PreparedMidiArrangement::compile_track(&[clip.clone()], &track, clip.track, rate, bpm)?;
        let mut params = SamplerParams::default();
        params.set(ROOT, f32::from(root));
        params.set(TUNE, -(cents as f32) / 100.0);
        let asset = SampleAsset::load(path)?;
        let mut voice = PreparedArrangementVoice::prepare(
            id,
            VoiceSource::Sampler(SamplerSnapshot { asset, params }),
            rate,
        )?;
        let total = (plan.end_frame() + u64::from(rate) / 4).min(u64::from(rate) * 30);
        let mut frames = vec![[0.0; 2]; total as usize];
        for (i, block) in frames.chunks_mut(256).enumerate() {
            voice.render_timed(&plan, i as u64 * 256, block, None);
        }
        // Avoid an abrupt cut if a long phrase hits the preview duration limit.
        for (i, frame) in frames
            .iter_mut()
            .rev()
            .take((rate / 100) as usize)
            .enumerate()
        {
            let gain = i as f32 / (rate / 100) as f32;
            frame[0] *= gain;
            frame[1] *= gain;
        }
        Ok(Self {
            device,
            setup,
            frames,
            looping: false,
        })
    }
    pub fn from_frames(
        frames: Vec<StereoFrame>,
        source_rate: u32,
        audio: &AudioConfig,
        looping: bool,
    ) -> Result<Self, String> {
        if frames.is_empty() {
            return Err("Empty selection".into());
        }
        let device = audio.device(false)?;
        let setup = choose_output_config(&device, audio)?;
        let rate = setup.config.sample_rate;
        let frames = if rate == source_rate {
            frames
        } else {
            resample(&frames, source_rate, rate)?
        };
        Ok(Self {
            device,
            setup,
            frames,
            looping,
        })
    }

    pub fn start(self, level: u8) -> Result<SamplePreview, String> {
        let frames = Arc::new(self.frames);
        let state = Arc::new(PreviewState {
            looping: AtomicBool::new(self.looping),
            paused: AtomicBool::new(false),
            playback: AtomicU8::new(PLAYING),
            position: AtomicUsize::new(0),
            seek_frame: AtomicUsize::new(NO_SEEK),
            level: AtomicU8::new(level.min(100)),
            failed: AtomicBool::new(false),
        });
        let stream = match self.setup.format {
            SampleFormat::F32 => {
                build_stream::<f32>(&self.device, &self.setup, frames.clone(), state.clone())
            }
            SampleFormat::I16 => {
                build_stream::<i16>(&self.device, &self.setup, frames.clone(), state.clone())
            }
            SampleFormat::I32 => {
                build_stream::<i32>(&self.device, &self.setup, frames.clone(), state.clone())
            }
            SampleFormat::U16 => {
                build_stream::<u16>(&self.device, &self.setup, frames.clone(), state.clone())
            }
            _ => return Err("Unsupported output format".into()),
        }?;
        stream.play().map_err(|error| error.to_string())?;
        Ok(SamplePreview {
            _stream: stream,
            _frames: frames,
            state,
        })
    }
}

impl SamplePreview {
    pub fn paused(&self) -> bool {
        self.state.paused.load(Relaxed)
    }
    pub fn set_paused(&self, value: bool) {
        self.state.paused.store(value, Relaxed)
    }
    pub fn set_looping(&self, value: bool) {
        self.state.looping.store(value, Relaxed)
    }
    pub fn rewind(&self) {
        self.state.playback.store(REWIND, Relaxed);
    }
    pub fn seek(&self, fraction: f64) {
        let Some(target) = seek_target_frame(self._frames.len(), fraction) else {
            return;
        };
        self.state.seek_frame.store(target, Relaxed);
        self.state.position.store(target, Relaxed);
    }
    pub fn position(&self) -> f64 {
        self.state.position.load(Relaxed) as f64 / self._frames.len().max(1) as f64
    }
    pub fn set_level(&self, level: u8) {
        self.state.level.store(level.min(100), Relaxed);
    }

    pub fn finished(&self) -> Result<bool, String> {
        if self.state.failed.load(Relaxed) {
            return Err("Preview output failed".into());
        }
        Ok(self.state.playback.load(Relaxed) == FINISHED)
    }
}

fn build_stream<T: SizedSample + FromSample<f32>>(
    device: &cpal::Device,
    setup: &StreamSetup,
    frames: Arc<Vec<StereoFrame>>,
    state: Arc<PreviewState>,
) -> Result<cpal::Stream, String> {
    let channels = usize::from(setup.config.channels);
    let first = usize::from(setup.first_channel);
    let rate = f64::from(setup.config.sample_rate);
    let failed = state.clone();
    let mut at = 0;
    let mut playback_end = None;
    let mut block = [[0.0; 2]; 256];
    device
        .build_output_stream(
            setup.config.clone(),
            move |output: &mut [T], info: &cpal::OutputCallbackInfo| {
                let timing = info.timestamp();
                if state
                    .playback
                    .compare_exchange(REWIND, PLAYING, Relaxed, Relaxed)
                    .is_ok()
                {
                    at = 0;
                    playback_end = None;
                    state.seek_frame.store(NO_SEEK, Relaxed);
                    state.position.store(0, Relaxed);
                }
                let seek = state.seek_frame.swap(NO_SEEK, Relaxed);
                if seek != NO_SEEK {
                    at = seek.min(frames.len().saturating_sub(1));
                    playback_end = None;
                    state.position.store(at, Relaxed);
                    let _ = state
                        .playback
                        .compare_exchange(FINISHED, PLAYING, Relaxed, Relaxed);
                }
                let looping = state.looping.load(Relaxed);
                if state.paused.load(Relaxed) {
                    output.fill(T::from_sample(0.));
                    return;
                }
                if looping && at == frames.len() && state.playback.load(Relaxed) != FINISHED {
                    at = 0;
                    playback_end = None;
                }
                let remaining = frames.len() - at;
                if !looping && playback_end.is_none() && remaining <= output.len() / channels {
                    let last_block = timing.playback.max(timing.callback);
                    let duration = Duration::from_secs_f64(remaining as f64 / rate);
                    playback_end = Some(last_block.checked_add(duration).unwrap_or(last_block));
                }
                let level = f32::from(state.level.load(Relaxed)) / 100.0;
                for output in output.chunks_mut(block.len() * channels) {
                    let count = output.len() / channels;
                    for frame in &mut block[..count] {
                        *frame = if let Some(source) = frames.get(at) {
                            at += 1;
                            if looping && at == frames.len() {
                                at = 0
                            }
                            [source[0] * level, source[1] * level]
                        } else {
                            [0.; 2]
                        };
                    }
                    write_stereo(output, &block[..count], channels, first);
                }
                state.position.store(at, Relaxed);
                if playback_end.is_some_and(|end| timing.callback >= end) {
                    // The end of this block does not invalidate a rewind requested while rendering.
                    let _ = state
                        .playback
                        .compare_exchange(PLAYING, FINISHED, Relaxed, Relaxed);
                }
            },
            move |error| {
                eprintln!("Preview output error: {error}");
                failed.failed.store(true, Relaxed);
            },
            None,
        )
        .map_err(|error| error.to_string())
}

fn seek_target_frame(len: usize, fraction: f64) -> Option<usize> {
    if len == 0 || !fraction.is_finite() {
        return None;
    }
    let clamped = fraction.clamp(0.0, 0.999);
    let target = (clamped * len as f64).round() as usize;
    Some(target.min(len - 1))
}

#[cfg(test)]
mod tests {
    use super::seek_target_frame;
    use crate::audio::sample_warp::estimate_loop_bpm;

    #[test]
    fn seek_target_frame_clamps_to_valid_bounds() {
        assert_eq!(seek_target_frame(0, 0.5), None);
        assert_eq!(seek_target_frame(100, f64::NAN), None);
        assert_eq!(seek_target_frame(100, -0.4), Some(0));
        assert_eq!(seek_target_frame(100, 0.5), Some(50));
        assert_eq!(seek_target_frame(100, 1.5), Some(99));
    }

    #[test]
    fn loop_bpm_estimation_detects_standard_bars_for_tempo_sync() {
        // 2.0 seconds at 48 kHz = 1 bar of 4 beats at 120 BPM.
        let estimated = estimate_loop_bpm(96_000, 48_000, 128.0);
        assert!((estimated - 120.0).abs() <= 0.5, "got {estimated}");
    }
}
