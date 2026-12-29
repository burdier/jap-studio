//! Offline export: snapshot → mixed blocks → C codecs. Does not import GPUI/CPAL.
mod files;
mod job;
mod lame;
mod mastering;
pub(crate) use mastering::LoudnessSummary;
mod native;
mod plugins;
pub(crate) use plugins::Plugins;
mod render;
mod sndfile;
mod soxr;
mod stage;
#[cfg(test)]
mod tests;

use super::{TrackInput, drums::DrumInput};
use elevate::{
    devices::utility_slot::UtilityState,
    musical::{time::Meter, track::TrackId},
};
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU32},
        mpsc::Receiver,
    },
};

pub(crate) use job::start;

use super::playback::{Stem, StemBuffers};
#[derive(Clone)]
pub(crate) struct Snapshot {
    pub inputs: Vec<TrackInput>,
    pub drums: Option<DrumInput>,
    pub tracks: Vec<(TrackId, String)>,
    pub utility: UtilityState,
    pub master_fx_gain: f32,
    pub master_rack: Option<Arc<super::effects::Rack>>,
    pub bpm: f64,
    pub meter: Meter,
}
#[derive(Clone, Debug)]
pub(crate) struct Report {
    pub paths: Vec<PathBuf>,
    pub silent_outputs: Vec<String>,
    /// Output samples exceeding ±1 before conversion; float preserves headroom.
    pub overs: u64,
    /// EBU R128 loudness measurement of the exported output (integrated LUFS, True Peak, LRA, and adjustments).
    pub loudness: LoudnessSummary,
}

pub(crate) struct ExportJob {
    pub result: Receiver<Result<Report, String>>,
    pub progress: Arc<AtomicU32>,
    pub cancel: Arc<AtomicBool>,
}

impl Drop for ExportJob {
    fn drop(&mut self) {
        self.cancel
            .store(true, std::sync::atomic::Ordering::Relaxed);
    }
}

pub(crate) use soxr::resample;
