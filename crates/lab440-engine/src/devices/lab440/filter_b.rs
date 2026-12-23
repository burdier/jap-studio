//! VCF B controls are appended after Variation. Earlier patches omit these
//! IDs and have no wires to B, so opening one cannot add a second filter.
use super::{COUNT, decode, encode, offset, variation};

pub const B_FILTER_MODEL: u16 = variation::MODE + 1;
pub const B_CUTOFF: u16 = B_FILTER_MODEL + 1;
pub const B_RESONANCE: u16 = B_CUTOFF + 1;
pub const B_DRIVE: u16 = B_RESONANCE + 1;
pub const B_SWEEP: u16 = B_DRIVE + 1;
pub const B_FTAU: u16 = B_SWEEP + 1;
pub const B_TRACK: u16 = B_FTAU + 1;
pub const B_FILTER_CAP: u16 = B_TRACK + 1;
pub const B_TEMPERATURE: u16 = B_FILTER_CAP + 1;
pub const B_HQ: u16 = B_TEMPERATURE + 1;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FilterParams {
    pub ladder: bool,
    pub bandpass: bool,
    pub cutoff: f32,
    pub resonance: f32,
    pub drive: f32,
    pub sweep: f32,
    pub ftau: f32,
    pub track: f32,
    pub filter_cap: f32,
    pub temperature: f32,
    pub hq: bool,
}

impl Default for FilterParams {
    fn default() -> Self {
        Self::INIT
    }
}

impl FilterParams {
    pub(super) const INIT: Self = Self {
        ladder: false,
        bandpass: false,
        cutoff: 500.,
        resonance: 0.28,
        drive: 0.14,
        sweep: 0.,
        ftau: 0.1,
        track: 0.,
        filter_cap: 10.,
        temperature: 25.,
        hq: true,
    };

    pub(super) fn store(&self, values: &mut [f32; COUNT]) {
        values[offset(B_FILTER_MODEL)..=offset(B_HQ)].copy_from_slice(&[
            if self.bandpass {
                0.5
            } else {
                f32::from(self.ladder)
            },
            encode(self.cutoff, 30., 20000.),
            self.resonance,
            self.drive,
            self.sweep / 16.,
            encode(self.ftau, 0.01, 3.),
            self.track,
            (self.filter_cap - 5.) / 10.,
            (self.temperature - 5.) / 50.,
            f32::from(self.hq),
        ]);
    }

    pub(super) fn load(values: &[f32; COUNT]) -> Self {
        let n = |id| values[offset(id)];
        Self {
            ladder: n(B_FILTER_MODEL) >= 0.75,
            bandpass: (0.25..0.75).contains(&n(B_FILTER_MODEL)),
            cutoff: decode(n(B_CUTOFF), 30., 20000.),
            resonance: n(B_RESONANCE),
            drive: n(B_DRIVE),
            sweep: n(B_SWEEP) * 16.,
            ftau: decode(n(B_FTAU), 0.01, 3.),
            track: n(B_TRACK),
            filter_cap: 5. + 10. * n(B_FILTER_CAP),
            temperature: 5. + 50. * n(B_TEMPERATURE),
            hq: n(B_HQ) >= 0.5,
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::devices::{
        lab440::*,
        synth::{SynthParams, param_label},
    };

    #[test]
    fn lab440_legacy_presets_leave_b_unpatched_with_its_own_defaults() {
        let mut legacy = SynthParams::default();
        let original = preset(49);
        for (id, value) in original.all_param_pairs() {
            if id < B_FILTER_MODEL {
                legacy.set_param(id, value);
            }
        }
        let patch = LabPatch::from_params(&legacy);
        assert_eq!(legacy.lab, original.lab);
        assert!(patch.graph.is_legacy());
        assert!(patch.ladder && !patch.filter_b.ladder && !patch.filter_b.bandpass);
        assert!((patch.filter_b.cutoff - 500.).abs() < 0.01);
        assert!(patch.filter_b.hq);
    }

    #[test]
    fn lab440_filter_b_automation_uses_a_ranges_and_independent_storage() {
        let mut params = preset(0);
        let mut other = params.clone();
        for (i, (a, b)) in [
            (CUTOFF, B_CUTOFF),
            (RESONANCE, B_RESONANCE),
            (DRIVE, B_DRIVE),
            (SWEEP, B_SWEEP),
            (FTAU, B_FTAU),
            (TRACK, B_TRACK),
            (FILTER_CAP, B_FILTER_CAP),
            (TEMPERATURE, B_TEMPERATURE),
        ]
        .into_iter()
        .enumerate()
        {
            let v = (i + 1) as f32 / 10.;
            params.set_param_normalized(b, v);
            other.set_param_normalized(a, v);
            assert_eq!(params.get_param(b), v);
            assert!(param_label(b).is_some());
        }
        params.set_param(B_FILTER_MODEL, 0.5);
        params.set_param(B_HQ, 0.);
        let a = LabPatch::from_params(&other);
        let patch = LabPatch::from_params(&params);
        let b = patch.filter_b;
        assert_eq!(patch.cutoff, LabPatch::from_params(&preset(0)).cutoff);
        assert!(b.bandpass && !b.ladder && !b.hq);
        assert_eq!(
            [
                a.cutoff,
                a.resonance,
                a.drive,
                a.sweep,
                a.ftau,
                a.track,
                a.filter_cap,
                a.temperature
            ],
            [
                b.cutoff,
                b.resonance,
                b.drive,
                b.sweep,
                b.ftau,
                b.track,
                b.filter_cap,
                b.temperature
            ]
        );
        let encoded = patch.normalized();
        for id in B_FILTER_MODEL..=B_HQ {
            assert!((encoded[offset(id)] - params.get_param(id)).abs() < 1e-6);
        }
    }
}
