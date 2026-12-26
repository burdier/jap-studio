//! Band-limit each transposed voice before reading it at the faster rate.
//! Build once during preparation. Grain creation and interpolation do not allocate.
use super::StereoFrame;
use std::sync::OnceLock;

const TAPS: usize = 40;
const PHASES: usize = 32;
pub(super) const GUARD: usize = TAPS / 2;
type Row = [f32; TAPS];
pub(super) struct Bank(Vec<Row>);

impl Bank {
    pub(super) fn shared() -> &'static Self {
        static BANK: OnceLock<Bank> = OnceLock::new();
        BANK.get_or_init(|| {
            let mut rows = Vec::with_capacity(24 * (PHASES + 1));
            for step in 1..=24 {
                // Round up fractional shifts so neither interpolated phase aliases.
                let cutoff = 0.90 * 2f64.powf(-f64::from(step) / 12.);
                for phase in 0..=PHASES {
                    let f = phase as f64 / PHASES as f64;
                    let mut row = std::array::from_fn(|i| {
                        let t = i as f64 - (GUARD - 1) as f64 - f;
                        let x = std::f64::consts::PI * t;
                        let sinc = if t == 0. {
                            cutoff
                        } else {
                            (cutoff * x).sin() / x
                        };
                        let theta = x / GUARD as f64;
                        let win = 0.42 + 0.5 * theta.cos() + 0.08 * (2. * theta).cos();
                        (sinc * win) as f32
                    });
                    let dc = row.iter().sum::<f32>();
                    row.iter_mut().for_each(|v| *v /= dc);
                    rows.push(row);
                }
            }
            Self(rows)
        })
    }

    #[inline]
    pub(super) fn read(
        &self,
        history: &[StereoFrame],
        n: usize,
        frac: f32,
        step: u8,
    ) -> StereoFrame {
        let phase = frac * PHASES as f32;
        let i = (phase as usize).min(PHASES - 1);
        let blend = phase - i as f32;
        let row = (step as usize - 1) * (PHASES + 1) + i;
        let a = &self.0[row];
        let b = &self.0[row + 1];
        let start = (n - (GUARD - 1)) % history.len();
        let first = TAPS.min(history.len() - start);
        let mut out = [0.; 2];
        let mut sum = |i: usize, x: StereoFrame| {
            let coeff = a[i] + blend * (b[i] - a[i]);
            out[0] += x[0] * coeff;
            out[1] += x[1] * coeff;
        };
        for (i, &x) in history[start..start + first].iter().enumerate() {
            sum(i, x);
        }
        for (i, &x) in history[..TAPS - first].iter().enumerate() {
            sum(first + i, x);
        }
        out
    }
}
