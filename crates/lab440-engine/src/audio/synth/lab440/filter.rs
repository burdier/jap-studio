//! Filter control voltages, topology transitions and the single-voice path.
use super::{ClassicCoefficients, Filter, LabPatch, halfband, ladder, ota};
use crate::devices::lab440::FilterParams;

// The two circuits share the equations, never their capacitor voltages,
// oversampling histories, smoothed cutoff or topology crossfades.
#[derive(Clone, Copy, Default)]
pub(super) struct Vcf {
    second: bool,
    note: f64,
    rate: f64,
    pub(super) pair: halfband::Pair,
    hq: bool,
    ota: ota::Bandpass,
    bandpass_active: bool,
    pub(super) filter: [Filter; 2],
    pub(super) ladder: ladder::Ladder,
    ladder_active: bool,
    filter_active: bool,
    pub(super) prev_output: f64,
    transition: f64,
    pub(super) transition_left: f64,
    ladder_cv_rate: f64,
    pub(super) cutoff: f64,
    pub(super) classic: ClassicCoefficients,
    tracking: Option<(f32, f64)>,
}

#[inline]
pub(super) fn settings(p: &LabPatch, second: bool) -> FilterParams {
    if second {
        return p.filter_b;
    }
    FilterParams {
        ladder: p.ladder,
        bandpass: p.bandpass,
        cutoff: p.cutoff,
        resonance: p.resonance,
        drive: p.drive,
        sweep: p.sweep,
        ftau: p.ftau,
        track: p.track,
        filter_cap: p.filter_cap,
        temperature: p.temperature,
        hq: p.hq,
    }
}

impl Vcf {
    pub(super) fn new(note: f64, rate: f64, patch: &LabPatch, second: bool) -> Self {
        let c = settings(patch, second);
        Self {
            note,
            rate,
            second,
            hq: c.hq,
            ladder_active: c.ladder,
            bandpass_active: c.bandpass,
            filter_active: second || patch.filter_connected || !patch.graph.is_legacy(),
            ladder_cv_rate: 1. - 0.98_f64.powf(44100. / rate),
            ..Self::default()
        }
    }
    pub(super) fn vcf(
        &mut self,
        patch: &LabPatch,
        mut x: f64,
        t: f64,
        cv: f32,
        depth: f64,
        res_cv: f64,
    ) -> f64 {
        let (connected, switched, resonance) = self.prepare_filter(patch, t, cv, depth, res_cv);
        let c = settings(patch, self.second);
        let physical = c.ladder || c.bandpass;
        let doubled = c.hq && connected;
        let rate = if doubled { self.rate * 2. } else { self.rate };
        if connected && c.bandpass {
            x = self.pair.process(x, doubled, |x| {
                self.ota.tick(x, self.cutoff, resonance, rate, &c)
            });
        } else if connected && c.ladder {
            let bias = ladder::Bias::new(
                self.cutoff,
                resonance,
                rate,
                c.drive as f64,
                c.filter_cap as f64,
                c.temperature as f64,
            );
            x = self
                .pair
                .process(x, doubled, |x| self.ladder.process(x, bias));
        } else if !physical {
            self.classic.update(self.cutoff, rate, c.drive);
            let g = self.classic.g;
            let den1 = 1. + g * (g + 2.);
            let den2 = 1. + g * (g + 1. / (0.5 + 2. * resonance));
            x = self.pair.process(x, doubled, |mut x| {
                if connected {
                    let mid = self.filter[0].lowpass(x, g, den1);
                    x = self.filter[1].lowpass(mid, g, den2);
                }
                self.classic.saturate(x)
            });
        }
        self.finish_filter(x, switched)
    }

    #[inline]
    // Shared by the scalar and four-voice paths. Switching belongs to
    // the circuit, so changing SIMD group membership never resets a VCF.
    pub(super) fn prepare_filter(
        &mut self,
        patch: &LabPatch,
        t: f64,
        cv: f32,
        depth: f64,
        res_cv: f64,
    ) -> (bool, bool, f64) {
        let c = settings(patch, self.second);
        let physical = c.ladder || c.bandpass;
        let connected = self.second || !patch.graph.is_legacy() || patch.filter_connected;
        let sweep = if depth != 0. && c.sweep > 0. {
            depth * c.sweep as f64 * (-t / c.ftau.max(0.01) as f64).exp()
        } else {
            0.
        };
        // A second RC discharge adds a brief voltage at the exponential
        // current converter. The main envelope can keep its slower decay.
        let boost = if !self.second && physical && depth != 0. && patch.snap > 0. {
            (depth * patch.snap as f64 * (-t / patch.snap_tau.max(0.001) as f64).exp()).exp2()
        } else {
            1.
        };
        let tracking = match self.tracking {
            Some((track, ratio)) if track == c.track => ratio,
            _ => {
                let ratio = (c.track as f64 * (self.note - 48.) / 12.).exp2();
                self.tracking = Some((c.track, ratio));
                ratio
            }
        };
        let target = boost * (c.cutoff * cv) as f64 * tracking * (1. + sweep).max(0.001);
        let cv_rate = if physical { self.ladder_cv_rate } else { 0.02 };
        self.cutoff = if self.cutoff == 0. {
            target
        } else {
            self.cutoff + cv_rate * (target - self.cutoff)
        };
        let switched = self.hq != c.hq
            || self.bandpass_active != c.bandpass
            || self.ladder_active != c.ladder
            || self.filter_active != connected;
        if switched {
            self.hq = c.hq;
            self.pair = halfband::Pair::default();
            self.filter_active = connected;
            self.ota = ota::Bandpass::default();
            self.bandpass_active = c.bandpass;
            self.ladder = ladder::Ladder::default();
            self.filter = [Filter::default(); 2];
            self.ladder_active = c.ladder;
        }
        // Independent resonance CV. A signed voltage allows a sharp onset
        // or its inverse, without changing the steady-state feedback.
        let hit = if !self.second && physical && depth != 0. && patch.res_hit != 0. {
            depth * patch.res_hit as f64 * (-t / patch.res_time.max(0.003) as f64).exp()
        } else {
            0.
        };
        let resonance = (c.resonance as f64 + hit + res_cv).clamp(0., 1.);
        (connected, switched, resonance)
    }

    #[inline]
    pub(super) fn finish_filter(&mut self, mut x: f64, switched: bool) -> f64 {
        // Cancel the discontinuity when patching a held note. Fade only
        // the measured step, never the intended transient of a new note.
        if switched {
            self.transition = self.prev_output - x;
            self.transition_left = 1.;
        }
        if self.transition_left > 0. {
            x += self.transition * self.transition_left;
            self.transition_left = (self.transition_left - 1. / (self.rate * 0.003)).max(0.);
        }
        self.prev_output = x;
        x
    }
}
