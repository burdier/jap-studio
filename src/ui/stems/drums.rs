//! Build a real Hay Chop instrument offline, then add its editable MIDI in one
//! Arrangement operation. The original recording and drum stem remain independent.
mod bank;
mod slices;

use crate::{
    audio::{AudioFile, sampler::SfizzEngine},
    instruments::sampler::{SampleAsset, Sampler},
    ui::{DawApp, clip_actions::write_new_wav_f32},
};
use elevate::{
    devices::sampler::SamplerParams,
    musical::{
        clip::MidiClip,
        model::{InstrumentId, Pattern},
        track::{Track, TrackKind},
    },
};
use gpui::Context;
use std::sync::Arc;

pub(super) struct DrumMap {
    id: InstrumentId,
    params: SamplerParams,
    asset: Arc<SampleAsset>,
    engine: SfizzEngine,
    pattern: Pattern,
}

/// The source belongs to the freshly created directory for this separation.
/// A fixed file name lets project collection and reload use ordinary sampler paths.
pub(super) fn prepare(file: &AudioFile, bpm: f64) -> Result<DrumMap, String> {
    let folder = file
        .source_path
        .as_deref()
        .and_then(|p| p.parent())
        .ok_or("The drum stem needs a project file")?;
    let path = folder.join("drm-pads.wav");
    let id = InstrumentId::fresh();
    let bank = bank::build(&file.frames, file.sample_rate, bpm, id)?;
    write_new_wav_f32(&path, file.sample_rate, &bank.frames)?;
    let result = SampleAsset::load(&path).and_then(|asset| {
        let engine = Sampler::prepare(asset.clone(), bank.params.clone())?;
        Ok(DrumMap {
            id,
            asset,
            params: bank.params,
            engine,
            pattern: bank.pattern,
        })
    });
    if result.is_err() {
        // Only this job's successful create_new can reach this cleanup.
        let _ = std::fs::remove_file(path);
    }
    result
}

impl DawApp {
    pub(super) fn install_stem_chop(
        &mut self,
        map: DrumMap,
        start_beat: f64,
        name: String,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        if !start_beat.is_finite() || start_beat < 0. {
            return Err("Invalid drum stem position".into());
        }
        let index = self.tracks.len();
        let mut track = Track::new(name.clone(), TrackKind::Synth);
        // Leave the full drum stem audible and the generated part ready for A/B.
        track.muted = true;
        let selected = vec![track.id];
        let mut tracks = self.tracks.clone();
        tracks.push(track);
        let mut levels = self.track_levels.clone();
        levels.push(78);
        let mut pans = self.track_pans.clone();
        pans.push(50);
        let sources = (0..index).map(Some).chain([None]).collect();
        self.commit_track_plan(tracks, sources, levels, pans, selected, true, true, None);
        self.install_chop_track(index, map.id, map.asset, map.params, map.engine);
        self.timeline.clear_pointer_selection();
        self.timeline
            .insert_midi_clip(MidiClip::new(name, index, start_beat, map.pattern));
        self.select_track(index, false, false);
        cx.notify();
        Ok(())
    }
}
