//! Frame-accurate audition of library audio files, independent of project clock and tracks.
mod renderer;

use super::{
    AudioFile,
    device::AudioConfig,
    export::resample,
    output::{StreamSetup, choose_output_config},
};
use cpal::{
    SampleFormat,
    traits::{DeviceTrait, StreamTrait},
};
use elevate::StereoFrame;
use renderer::{
    COMMAND_CAPACITY, FINISHED, NextPreview, PLAYING, PreviewRenderer, PreviewState,
    RECYCLE_CAPACITY, build_stream,
};
use std::{
    path::Path,
    sync::{
        Arc,
        atomic::Ordering::{Acquire, Relaxed, Release},
    },
};

pub(crate) struct PreparedSamplePreview {
    device: cpal::Device,
    setup: StreamSetup,
    frames: Vec<StereoFrame>,
    looping: bool,
}

pub(crate) struct SamplePreview {
    // Close the stream before dropping recycled and current PCM buffers off the RT thread.
    _stream: cpal::Stream,
    _frames: Arc<Vec<StereoFrame>>,
    frame_len: usize,
    device_id: Option<cpal::DeviceId>,
    setup: StreamSetup,
    swap_tx: rtrb::Producer<NextPreview>,
    recycle_rx: rtrb::Consumer<Arc<Vec<StereoFrame>>>,
    requested_gen: u64,
    state: Arc<PreviewState>,
}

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
        clip: elevate::musical::clip::MidiClip,
        track: elevate::musical::track::Track,
        bpm: f64,
        root: u8,
        cents: i32,
        audio: &AudioConfig,
    ) -> Result<Self, String> {
        use super::sampler::{SampleAsset, SamplerSnapshot};
        use elevate::devices::sampler::{ROOT, SamplerParams, TUNE};
        let mut params = SamplerParams::default();
        params.set(ROOT, f32::from(root));
        params.set(TUNE, -(cents as f32) / 100.0);
        let asset = SampleAsset::load(path)?;
        Self::instrument_phrase(
            clip,
            track,
            bpm,
            super::piano::VoiceSource::Sampler(SamplerSnapshot {
                live_hits: None,
                asset,
                params,
            }),
            audio,
        )
    }

    pub fn instrument_phrase(
        mut clip: elevate::musical::clip::MidiClip,
        mut track: elevate::musical::track::Track,
        bpm: f64,
        source: super::piano::VoiceSource,
        audio: &AudioConfig,
    ) -> Result<Self, String> {
        use elevate::musical::{arrangement_midi::PreparedMidiArrangement, model::InstrumentId};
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
        let mut voice = super::piano::PreparedArrangementVoice::prepare(id, source, rate)?;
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
        let frame_len = frames.len();
        let initial_level = level.min(100);
        let state = PreviewState::new(self.looping, initial_level);
        let (swap_tx, swap_rx) = rtrb::RingBuffer::new(COMMAND_CAPACITY);
        let (recycle_tx, recycle_rx) = rtrb::RingBuffer::new(RECYCLE_CAPACITY);
        let renderer = PreviewRenderer::new(
            frames.clone(),
            self.setup.config.sample_rate,
            self.looping,
            initial_level,
            swap_rx,
            recycle_tx,
        );
        let device_id = self.device.id().ok();
        let stream = match self.setup.format {
            SampleFormat::F32 => {
                build_stream::<f32>(&self.device, &self.setup, renderer, state.clone())
            }
            SampleFormat::I16 => {
                build_stream::<i16>(&self.device, &self.setup, renderer, state.clone())
            }
            SampleFormat::I32 => {
                build_stream::<i32>(&self.device, &self.setup, renderer, state.clone())
            }
            SampleFormat::U16 => {
                build_stream::<u16>(&self.device, &self.setup, renderer, state.clone())
            }
            _ => return Err("Unsupported output format".into()),
        }?;
        stream.play().map_err(|error| error.to_string())?;
        Ok(SamplePreview {
            _stream: stream,
            _frames: frames,
            frame_len,
            device_id,
            setup: self.setup,
            swap_tx,
            recycle_rx,
            requested_gen: 1,
            state,
        })
    }
}

impl SamplePreview {
    pub fn paused(&self) -> bool {
        self.state.paused.load(Relaxed)
    }

    pub fn set_paused(&self, value: bool) {
        self.state.paused.store(value, Relaxed);
    }

    pub fn set_looping(&self, value: bool) {
        self.state.looping.store(value, Relaxed);
    }

    pub fn rewind(&self) {
        self.state.position.store(0, Relaxed);
        self.state.finished_gen.store(0, Release);
        self.state.playback.store(PLAYING, Relaxed);
        let seq = self.state.bump_seq();
        self.state.rewind_seq.store(seq, Release);
    }

    pub fn stop(&self) {
        self.state.paused.store(false, Relaxed);
        let seq = self.state.bump_seq();
        self.state.stop_seq.store(seq, Release);
    }

    pub fn seek(&self, fraction: f64) {
        let Some(target) = seek_target_frame(self.frame_len, fraction) else {
            return;
        };
        self.state.seek_frame.store(target, Relaxed);
        self.state.position.store(target, Relaxed);
        self.state.finished_gen.store(0, Release);
        self.state.playback.store(PLAYING, Relaxed);
        let seq = self.state.bump_seq();
        self.state.seek_seq.store(seq, Release);
    }

    pub fn elapsed_seconds(&self) -> f64 {
        self.state.position.load(Relaxed) as f64 / f64::from(self.setup.config.sample_rate)
    }

    pub fn position(&self) -> f64 {
        self.state.position.load(Relaxed) as f64 / self.frame_len.max(1) as f64
    }

    pub fn set_level(&self, level: u8) {
        self.state.level.store(level.min(100), Relaxed);
    }

    pub fn finished(&self) -> Result<bool, String> {
        if self.state.failed.load(Relaxed) {
            return Err("Preview output failed".into());
        }
        Ok(self.state.finished_gen.load(Acquire) == self.requested_gen
            && self.state.playback.load(Relaxed) == FINISHED)
    }

    /// Swaps to a newly prepared buffer on the live stream so transitions crossfade cleanly.
    pub fn try_replace(
        &mut self,
        prepared: PreparedSamplePreview,
        level: u8,
    ) -> Result<(), PreparedSamplePreview> {
        while self.recycle_rx.pop().is_ok() {}
        let same_device = matches!(
            (&self.device_id, prepared.device.id().ok()),
            (Some(current), Some(next)) if current == &next
        );
        if !same_device
            || !same_stream_setup(&self.setup, &prepared.setup)
            || self.swap_tx.is_full()
        {
            return Err(prepared);
        }
        let next_level = level.min(100);
        let frames = Arc::new(prepared.frames);
        self.frame_len = frames.len();
        self._frames = frames.clone();
        self.requested_gen = self.requested_gen.wrapping_add(1);
        self.state.requested_gen.store(self.requested_gen, Release);
        self.state.finished_gen.store(0, Release);
        self.state.paused.store(false, Relaxed);
        self.state.looping.store(prepared.looping, Relaxed);
        self.state.level.store(next_level, Relaxed);
        self.state.position.store(0, Relaxed);
        self.state.playback.store(PLAYING, Relaxed);
        let seq = self.state.bump_seq();
        let _ = self.swap_tx.push(NextPreview {
            frames,
            looping: prepared.looping,
            level: next_level,
            generation: self.requested_gen,
            seq,
        });
        Ok(())
    }
}

fn same_stream_setup(a: &StreamSetup, b: &StreamSetup) -> bool {
    a.config == b.config && a.format == b.format && a.first_channel == b.first_channel
}

fn seek_target_frame(len: usize, fraction: f64) -> Option<usize> {
    if len == 0 || !fraction.is_finite() {
        return None;
    }
    let clamped = fraction.clamp(0.0, 0.999);
    let target = (clamped * len as f64).round() as usize;
    Some(target.min(len - 1))
}
