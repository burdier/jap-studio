//! Headless sfizz sampler. Instrument preparation runs outside the audio callback.
mod asset;
mod chop;
mod engine;
mod native;
mod sfz;

pub(crate) use asset::SampleAsset;
pub(crate) use chop::{append_snap_map, bounds as chop_bounds};
use elevate::devices::sampler::SamplerParams;
pub(crate) use engine::SfizzEngine;
use std::sync::Arc;

#[derive(Clone)]
pub(crate) struct SamplerSnapshot {
    pub asset: Arc<SampleAsset>,
    pub params: SamplerParams,
}
