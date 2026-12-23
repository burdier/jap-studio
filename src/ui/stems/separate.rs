//! SCNet separation on a worker. The model, inference state and FFT scratch
//! live for one job only. No audio goes online or through the playback thread.
mod spectrum;

use sha2::{Digest, Sha256};
use std::{borrow::Cow, fs::File, io::Read, path::PathBuf};
use tract_onnx::{prelude::*, tract_core::plan::eval};

use spectrum::{BINS, FRAMES, SEGMENT, Spectrum};

type Stereo = [f32; 2];
type Stems = [Vec<Stereo>; 4];
const RATE: u32 = 44_100;
const MODEL_BYTES: usize = 12_900_277;
const SHA256: &str = "98228931494151762a1c4ab1ec7899a894b1f81fd4a509921a9d2f9bacc50845";
pub(super) const CANCELLED: &str = "Stem separation cancelled";

fn model_path() -> Result<PathBuf, String> {
    if let Some(path) = std::env::var_os("JAP_SCNET_MODEL") {
        return Ok(path.into());
    }
    dirs::data_local_dir()
        .map(|dir| dir.join("jap-studio/models/scnet.int8.onnx"))
        .ok_or_else(|| "Set JAP_SCNET_MODEL to the SCNet INT8 model file".into())
}

#[cfg(test)]
fn check_model() -> Result<(), String> {
    checked_model(&model_path()?).map(drop)
}

fn checked_model(path: &std::path::Path) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    File::open(path)
        .and_then(|file| file.take(MODEL_BYTES as u64 + 1).read_to_end(&mut bytes))
        .map_err(|e| format!("Install SCNet INT8 at {} ({e})", path.display()))?;
    if bytes.len() != MODEL_BYTES || format!("{:x}", Sha256::digest(&bytes)) != SHA256 {
        return Err("SCNet model verification failed. Reinstall the INT8 weights.".into());
    }
    Ok(bytes)
}

/// The centered mono level matches SCNet training. Preserve stereo material
/// with an almost empty mid channel by falling back to the channels' RMS.
fn level(input: &[Stereo]) -> (f32, f32) {
    let mid = |s: &Stereo| (s[0] as f64 + s[1] as f64) * 0.5;
    let mean = input.iter().map(mid).sum::<f64>() / input.len() as f64;
    let (mut mono, mut stereo) = (0.0, 0.0);
    for s in input {
        mono += (mid(s) - mean).powi(2);
        stereo += ((s[0] as f64 - mean).powi(2) + (s[1] as f64 - mean).powi(2)) * 0.5;
    }
    let power = if mono < stereo * 1e-4 { stereo } else { mono };
    (
        mean as f32,
        (power / (input.len() - 1).max(1) as f64).sqrt() as f32,
    )
}

fn convert(input: &[Stereo], from: u32, to: u32) -> Result<Vec<Stereo>, String> {
    crate::audio::export::resample(input, from, to)
        .map_err(|err| format!("SCNet sample rate conversion failed ({err})"))
}

/// Stem order from the model is drums, bass, other, vocals. A false return
/// from progress interrupts the job between ONNX operators, even on one clip.
pub(super) fn separate(
    input: &[Stereo],
    sample_rate: u32,
    mut progress: impl FnMut(f32) -> bool,
) -> Result<Stems, String> {
    if !(8_000..=384_000).contains(&sample_rate) || input.len() < 2 {
        return Err("Select a non-empty audio clip at 8 to 384 kHz".into());
    }
    if !progress(0.0) {
        return Err(CANCELLED.into());
    }
    if input.iter().flatten().any(|v| !v.is_finite()) {
        return Err("Audio contains invalid samples".into());
    }
    let data = if sample_rate == RATE {
        Cow::Borrowed(input)
    } else {
        Cow::Owned(convert(input, sample_rate, RATE)?)
    };
    if data.len() < 2 {
        return Err("Audio clip is too short for stem separation".into());
    }
    let (mean, gain) = level(&data);
    if !gain.is_finite() || gain < 1e-8 {
        return Err("Select a clip containing audible audio".into());
    }
    let bytes = checked_model(&model_path()?)?;
    let model = tract_onnx::onnx()
        .model_for_read(&mut bytes.as_slice())
        .and_then(|model| model.into_optimized())
        .and_then(|model| model.into_runnable())
        .map_err(|e| format!("Could not initialize SCNet ({e:#})"))?;
    drop(bytes);
    let ops = model.order_without_consts().len().max(1);
    let mut fft = Spectrum::new();
    let mut stems: Stems = std::array::from_fn(|_| vec![[0.; 2]; data.len()]);
    let chunks = chunk_count(data.len());
    for index in 0..chunks {
        let start = index * STEP;
        let part = &data[start..(start + SEGMENT).min(data.len())];
        let mut report = |fraction: f32| progress((index as f32 + fraction) / chunks as f32);
        if !report(0.01) {
            return Err(CANCELLED.into());
        }
        let x = fft.analyze(part, mean, gain).map_err(|e| e.to_string())?;
        let mut step = 0;
        let mut cancelled = false;
        let result = model.spawn().and_then(|mut state| {
            state.run_plan_with_eval(tvec![x.into()], |ctx, state, node, inputs| {
                step += 1;
                if step % 8 == 0 && !report(0.02 + 0.92 * step as f32 / ops as f32) {
                    cancelled = true;
                    return Err(TractError::msg(CANCELLED));
                }
                eval(ctx, state, node, inputs)
            })
        });
        if cancelled {
            return Err(CANCELLED.into());
        }
        let output = result.map_err(|e| format!("SCNet inference failed ({e:#})"))?;
        if output.len() != 1 || output[0].shape() != [1, 16, BINS, FRAMES] {
            return Err("Unexpected SCNet output shape".into());
        }
        let planes = output[0]
            .try_as_plain_ram()
            .and_then(|v| v.as_slice::<f32>())
            .map_err(|e| format!("Invalid SCNet output ({e})"))?;
        for (stem, planes) in stems.iter_mut().zip(planes.chunks_exact(4 * BINS * FRAMES)) {
            let target = &mut stem[start..start + part.len()];
            let decoded = fft.synthesize(planes, part.len())?;
            blend(target, decoded, gain, index > 0);
        }
    }
    drop(model);
    drop(data);
    for stem in &mut stems {
        if sample_rate != RATE {
            *stem = convert(stem, RATE, sample_rate)?;
            stem.resize(input.len(), [0.; 2]);
        }
        if stem.iter().flatten().any(|v| !v.is_finite()) {
            return Err("SCNet produced invalid audio".into());
        }
    }
    if !progress(1.0) {
        return Err(CANCELLED.into());
    }
    Ok(stems)
}

// Two passes per sample on long clips. A complementary ramp in the shared
// region removes block seams, while clip starts and ends remain at unity.
const STEP: usize = SEGMENT / 2;
fn chunk_count(length: usize) -> usize {
    1 + length.saturating_sub(SEGMENT).div_ceil(STEP)
}

fn blend(dst: &mut [Stereo], src: &[Stereo], gain: f32, overlap: bool) {
    for (i, (out, frame)) in dst.iter_mut().zip(src).enumerate() {
        let w = if overlap && i < STEP {
            i as f32 / (STEP - 1) as f32
        } else {
            1.0
        };
        for c in 0..2 {
            out[c] += (gain * frame[c] - out[c]) * w;
        }
    }
}

#[cfg(test)]
mod tests;
