//! Look between samples in the detector only. The audio never passes through
//! these reconstruction filters. Their delay fits inside 1.5 ms even at 8 kHz.
use super::{MAX_LOOKAHEAD, StereoFrame};

pub(super) const MAX_TAPS: usize = 96;

pub(super) struct Interpolator {
    long: Sinc<MAX_TAPS, 8>,
    short: Sinc<24, 4>,
}

impl Interpolator {
    pub(super) fn new(sample_rate: f32) -> Self {
        // Keep a quarter of the shortest lookahead for the gain ramp at
        // low sample rates. At 44.1 kHz and up the long FIR uses all 96 taps.
        let latency = (sample_rate * 0.001125).floor() as usize;
        Self {
            long: Sinc::new(latency),
            short: Sinc::new(latency),
        }
    }

    pub(super) fn latency(&self) -> usize {
        self.long.latency
    }

    #[inline]
    pub(super) fn peak(&self, delay: &[StereoFrame; MAX_LOOKAHEAD], pos: usize) -> f32 {
        // Shorter reconstruction kernels can peak higher on sharp edges.
        // Keep both estimates in the same hold window, not in the signal.
        self.long.peak(delay, pos).max(self.short.peak(delay, pos))
    }
}

struct Sinc<const TAPS: usize, const PHASES: usize> {
    coeffs: [[f32; PHASES]; TAPS],
    latency: usize,
}

impl<const TAPS: usize, const PHASES: usize> Sinc<TAPS, PHASES> {
    fn new(latency: usize) -> Self {
        let latency = latency.clamp(8, TAPS / 2);
        let mut coeffs = [[0.; PHASES]; TAPS];
        // Phase zero is the stored sample. Contiguous phases let the
        // compiler pack each channel in vector registers.
        coeffs[latency - 1][0] = 1.;
        for phase in 1..PHASES {
            let center = (latency - 1) as f64 + phase as f64 / PHASES as f64;
            let mut sum = 0.;
            for (tap, row) in coeffs[..2 * latency].iter_mut().enumerate() {
                let x = std::f64::consts::PI * (tap as f64 - center);
                let window = 0.5 + 0.5 * (x / latency as f64).cos();
                let c = window * x.sin() / x;
                row[phase] = c as f32;
                sum += c;
            }
            for row in &mut coeffs {
                row[phase] /= sum as f32;
            }
        }
        Self { coeffs, latency }
    }

    #[inline]
    fn peak(&self, delay: &[StereoFrame; MAX_LOOKAHEAD], pos: usize) -> f32 {
        let mut left = [0f32; PHASES];
        let mut right = [0f32; PHASES];
        let taps = 2 * self.latency;
        let start = pos + 1 + MAX_LOOKAHEAD - taps;
        for (tap, row) in self.coeffs[..taps].iter().enumerate() {
            let [l, r] = delay[(start + tap) % MAX_LOOKAHEAD];
            for phase in 0..PHASES {
                left[phase] += l * row[phase];
                right[phase] += r * row[phase];
            }
        }
        left.into_iter()
            .chain(right)
            .fold(0f32, |peak, x| peak.max(x.abs()))
    }
}
