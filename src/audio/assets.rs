//! Offline file loading and waveform peak generation. Never call from the audio callback.
use elevate::{
    StereoFrame,
    musical::clip::{ClipId, ClipProps},
    musical::track::TrackId,
    project::ProjectAudioClip,
};
use std::{
    fs::File,
    path::{Path, PathBuf},
    sync::Arc,
};
use symphonia::core::{
    formats::{TrackType, probe::Hint},
    io::MediaSourceStream,
};

pub(crate) const PEAK_FRAMES: usize = 64;

pub(crate) struct AudioFile {
    pub name: String,
    /// Path to the original resource; `None` only for audio generated in memory.
    pub source_path: Option<PathBuf>,
    pub sample_rate: u32,
    pub frames: Vec<StereoFrame>,
    pub peaks: Vec<[f32; 2]>,
    pub max_peak: f32,
}

impl AudioFile {
    pub fn duration(&self) -> f64 {
        self.frames.len() as f64 / f64::from(self.sample_rate)
    }

    pub fn decode(path: &Path) -> Result<Self, String> {
        Self::decode_bounded(path, None)
    }

    pub(crate) fn decode_bounded(path: &Path, max_seconds: Option<u32>) -> Result<Self, String> {
        let source = File::open(path).map_err(|error| error.to_string())?;
        let mut hint = Hint::new();
        if let Some(extension) = path.extension().and_then(|value| value.to_str()) {
            hint.with_extension(extension);
        }
        let mut format = symphonia::default::get_probe()
            .probe(
                &hint,
                MediaSourceStream::new(Box::new(source), Default::default()),
                Default::default(),
                Default::default(),
            )
            .map_err(|error| error.to_string())?;
        let track = format
            .default_track(TrackType::Audio)
            .ok_or("File contains no audio")?;
        let parameters = track
            .codec_params
            .as_ref()
            .and_then(|parameters| parameters.audio())
            .ok_or("Missing audio parameters")?;
        let track_id = track.id;
        let mut decoder = symphonia::default::get_codecs()
            .make_audio_decoder(parameters, &Default::default())
            .map_err(|error| error.to_string())?;
        let mut frames = Vec::new();
        let mut samples = Vec::<f32>::new();
        let mut sample_rate = 0;
        let mut layout = None;
        while let Some(packet) = format.next_packet().map_err(|error| error.to_string())? {
            if packet.track_id != track_id {
                continue;
            }
            let decoded = decoder.decode(&packet).map_err(|error| error.to_string())?;
            let channels = decoded.spec().channels().count();
            if !(1..=2).contains(&channels) {
                return Err("Only mono or stereo files are supported".into());
            }
            let rate = decoded.spec().rate();
            if layout.replace(channels).is_some_and(|n| n != channels)
                || !decoded.samples_interleaved().is_multiple_of(channels)
            {
                return Err("File channel layout changed or contains a partial frame".into());
            }
            if !(1000..=768_000).contains(&rate) || (sample_rate != 0 && rate != sample_rate) {
                return Err("File sample rate changes or is invalid".into());
            }
            sample_rate = rate;
            if let Some(limit) = max_seconds {
                let max_frames = (rate as usize).min(192_000).saturating_mul(limit as usize);
                if frames
                    .len()
                    .saturating_add(decoded.samples_interleaved() / channels)
                    > max_frames
                {
                    return Err(format!(
                        "Choose a shorter loop (up to {limit} s at 192 kHz or below)."
                    ));
                }
            }
            let count = decoded.samples_interleaved();
            samples
                .try_reserve(count.saturating_sub(samples.len()))
                .map_err(|_| "Cannot reserve audio decode buffer")?;
            frames
                .try_reserve(count / channels)
                .map_err(|_| "Not enough memory for audio frames")?;
            samples.resize(count, 0.0);
            decoded.copy_to_slice_interleaved(&mut samples);
            for sample in samples.chunks_exact(channels) {
                let left = sample[0];
                let right = if channels == 1 { left } else { sample[1] };
                if !left.is_finite() || !right.is_finite() {
                    return Err("File contains non-finite samples".into());
                }
                if !super::safety::valid_bus_sample(left) || !super::safety::valid_bus_sample(right)
                {
                    return Err("Extreme level in audio file. Check the source.".into());
                }
                frames.push([left, right]);
            }
        }
        if frames.is_empty() {
            return Err("File contains no samples".into());
        }
        Ok(Self::from_frames(
            path.file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            Some(std::fs::canonicalize(path).map_err(|e| e.to_string())?),
            sample_rate,
            frames,
        ))
    }
    pub(crate) fn from_frames(
        name: String,
        source_path: Option<PathBuf>,
        sample_rate: u32,
        frames: Vec<StereoFrame>,
    ) -> Self {
        let peaks: Vec<[f32; 2]> = frames
            .chunks(PEAK_FRAMES)
            .map(|block| {
                block
                    .iter()
                    .flatten()
                    .fold([0.0_f32, 0.0_f32], |[low, high], &value| {
                        [low.min(value), high.max(value)]
                    })
            })
            .collect();
        let max_peak = peaks.iter().fold(0.05_f32, |acc, &[low, high]| {
            acc.max(low.abs()).max(high.abs())
        });
        Self {
            name,
            source_path,
            sample_rate,
            frames,
            peaks,
            max_peak,
        }
    }
}

#[derive(Clone)]
pub(crate) struct AudioClip {
    pub id: ClipId,
    /// Instance name, independent of the shared audio file.
    pub name: String,
    pub file: Arc<AudioFile>,
    pub processing: super::sample_edit::Processing,
    /// Location chosen for this clip after collecting assets.
    pub source_path_override: Option<PathBuf>,
    pub track: usize,
    pub start_beat: f64,
    pub props: ClipProps,
    /// Non-destructive trim: seconds skipped from the start of the file.
    pub trim_start: f64,
    /// Non-destructive trim: visible seconds; `None` = until the end of the file.
    pub trim_len: Option<f64>,
}

impl AudioClip {
    pub fn crossfade_root(&self) -> ClipId {
        self.processing.edit.crossfade_root.unwrap_or(self.id)
    }

    pub fn project_metadata(&self, track: TrackId) -> Result<ProjectAudioClip, String> {
        let path = self
            .source_path_override
            .as_ref()
            .or(self.file.source_path.as_ref())
            .ok_or("Audio clip has no source file")?;
        let source = path
            .to_str()
            .ok_or("Audio path is not valid UTF-8")?
            .to_owned();
        Ok(ProjectAudioClip {
            id: self.id,
            track,
            source,
            edit: self.processing.edit.clone(),
            name: self.name.clone(),
            start_beat: self.start_beat,
            trim_start: self.trim_start,
            trim_len: self.trim_len,
            props: self.props,
        })
    }

    /// Editable copy; the render snapshot uses `Clone` and preserves clip identity.
    pub fn duplicate(&self) -> Self {
        let mut copy = self.clone();
        copy.id = ClipId::fresh();
        copy.processing.edit.crossfade = None;
        copy.processing.edit.crossfade_root = None;
        copy
    }
    pub fn cycle_seconds(&self) -> f64 {
        (self.file.duration() - self.trim_start).max(0.0)
    }
    pub fn length_seconds(&self) -> f64 {
        let available = self.cycle_seconds();
        if self.props.looped {
            self.trim_len.unwrap_or(available).max(0.0)
        } else {
            self.trim_len.map_or(available, |len| len.min(available))
        }
    }
    pub fn length_beats(&self, bpm: f64) -> f64 {
        self.length_seconds() * bpm / 60.0
    }
    pub fn end_beat(&self, bpm: f64) -> f64 {
        self.start_beat + self.length_beats(bpm)
    }
}
