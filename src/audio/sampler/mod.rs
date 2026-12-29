//! Headless sfizz sampler. Instrument preparation runs outside the audio callback.
mod asset;
mod chop;
mod engine;
mod native;
mod sfz;

pub(crate) use asset::SampleAsset;
pub(crate) use chop::{append_snap_map, bounds as chop_bounds, transient_cuts};
use elevate::devices::sampler::SamplerParams;
pub(crate) use engine::SfizzEngine;
#[cfg(test)]
pub(crate) use engine::tests::sine_asset;
use std::sync::Arc;

#[derive(Clone)]
pub(crate) struct SamplerSnapshot {
    pub asset: Arc<SampleAsset>,
    pub params: SamplerParams,
    /// Shared only across the live outputs of a single sampler instance.
    pub live_hits: Option<Arc<std::sync::atomic::AtomicU64>>,
}
