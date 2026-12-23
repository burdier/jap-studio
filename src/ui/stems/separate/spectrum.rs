//! The SCNet INT8 export takes complex spectra, not PCM. Its rectangular,
//! centered STFT uses a unitary transform and L re, L im, R re, R im planes.
use super::Stereo;
use realfft::{ComplexToReal, RealFftPlanner, RealToComplex, num_complex::Complex32};
use std::sync::Arc;
use tract_onnx::prelude::{Tensor, TractError, TractResult};

pub(super) const SEGMENT: usize = 11 * 44_100;
const FFT: usize = 4096;
const HOP: usize = 1024;
pub(super) const FRAMES: usize = 476;
pub(super) const BINS: usize = FFT / 2 + 1;
const PLANE: usize = BINS * FRAMES;
const PADDED: usize = (FRAMES - 1) * HOP;
const SCALE: f32 = 1. / 64.; // 1 / sqrt(FFT)

pub(super) struct Spectrum {
    forward: Arc<dyn RealToComplex<f32>>,
    inverse: Arc<dyn ComplexToReal<f32>>,
    wave: Vec<f32>,
    bins: Vec<Complex32>,
    scratch: Vec<Complex32>,
    segment: Vec<Stereo>,
    weight: Vec<f32>,
}

impl Spectrum {
    pub(super) fn new() -> Self {
        let mut planner = RealFftPlanner::new();
        let forward = planner.plan_fft_forward(FFT);
        let inverse = planner.plan_fft_inverse(FFT);
        let len = forward.get_scratch_len().max(inverse.get_scratch_len());
        let mut weight = vec![0.; SEGMENT];
        for frame in 0..FRAMES {
            let (lo, hi) = bounds(frame, SEGMENT);
            for w in &mut weight[lo..hi] {
                *w += 1.;
            }
        }
        for w in &mut weight {
            *w = SCALE / *w;
        }
        Self {
            wave: forward.make_input_vec(),
            bins: forward.make_output_vec(),
            scratch: vec![Complex32::default(); len],
            segment: vec![[0.; 2]; PADDED + FFT],
            forward,
            inverse,
            weight,
        }
    }

    pub(super) fn analyze(
        &mut self,
        input: &[Stereo],
        mean: f32,
        gain: f32,
    ) -> TractResult<Tensor> {
        // Pad the partial segment first, then extend by reflection for the
        // centered analysis window. The short tail up to PADDED is zero.
        let pad = FFT / 2;
        self.segment.fill([0.; 2]);
        for (out, s) in self.segment[pad..].iter_mut().zip(input) {
            *out = s.map(|v| (v - mean) / gain);
        }
        if input.len() > SEGMENT / 2 {
            for i in input.len()..SEGMENT {
                self.segment[pad + i] = self.segment[pad + 2 * input.len() - 2 - i];
            }
        }
        for i in 0..pad {
            self.segment[pad - 1 - i] = self.segment[pad + 1 + i];
            self.segment[pad + PADDED + i] = self.segment[pad + PADDED - 2 - i];
        }
        let mut tensor = Tensor::zero::<f32>(&[1, 4, BINS, FRAMES])?;
        let mut ram = tensor.try_as_plain_ram_mut()?;
        let output = ram.as_slice_mut::<f32>()?;
        for c in 0..2 {
            for t in 0..FRAMES {
                for (x, sample) in self.wave.iter_mut().zip(&self.segment[t * HOP..]) {
                    *x = sample[c];
                }
                self.forward
                    .process_with_scratch(&mut self.wave, &mut self.bins, &mut self.scratch)
                    .map_err(TractError::msg)?;
                let base = 2 * c * PLANE + t;
                for (k, bin) in self.bins.iter().enumerate() {
                    let i = base + k * FRAMES;
                    output[i] = bin.re * SCALE;
                    output[i + PLANE] = bin.im * SCALE;
                }
            }
        }
        Ok(tensor)
    }

    pub(super) fn synthesize(&mut self, spectra: &[f32], len: usize) -> Result<&[Stereo], String> {
        let output = &mut self.segment[..len];
        output.fill([0.; 2]);
        for c in 0..2 {
            for t in 0..FRAMES {
                let (lo, hi) = bounds(t, len);
                if lo >= hi {
                    break;
                }
                let base = 2 * c * PLANE + t;
                for (k, bin) in self.bins.iter_mut().enumerate() {
                    let i = base + k * FRAMES;
                    *bin = Complex32::new(spectra[i], spectra[i + PLANE]);
                }
                // Real-valued iSTFT discards the imaginary DC and Nyquist.
                self.bins[0].im = 0.;
                self.bins[BINS - 1].im = 0.;
                self.inverse
                    .process_with_scratch(&mut self.bins, &mut self.wave, &mut self.scratch)
                    .map_err(|e| e.to_string())?;
                let offset = lo + FFT / 2 - t * HOP;
                for (frame, v) in output[lo..hi].iter_mut().zip(&self.wave[offset..]) {
                    frame[c] += v;
                }
            }
        }
        for (frame, w) in output.iter_mut().zip(&self.weight) {
            frame[0] *= w;
            frame[1] *= w;
        }
        Ok(output)
    }
}

fn bounds(frame: usize, len: usize) -> (usize, usize) {
    let center = frame * HOP;
    (center.saturating_sub(FFT / 2), (center + FFT / 2).min(len))
}
