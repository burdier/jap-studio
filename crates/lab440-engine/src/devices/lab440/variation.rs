//! The original macro stays in the program so automation and old patches keep
//! their sound. Switching back to Vintage remembers the last independent mix.
use super::{COUNT, LabPatch, offset};

pub const PITCH_SPREAD: u16 = super::lfo::EDGE + 1;
pub const PITCH_DRIFT: u16 = PITCH_SPREAD + 1;
pub const PHASE: u16 = PITCH_DRIFT + 1;
pub const FILTER_SPREAD: u16 = PHASE + 1;
pub const FILTER_DRIFT: u16 = FILTER_SPREAD + 1;
pub const TIMING: u16 = FILTER_DRIFT + 1;
pub const LEVEL: u16 = TIMING + 1;
pub const MODE: u16 = LEVEL + 1;
pub const LEN: usize = (MODE - PITCH_SPREAD) as usize;
pub const CONTROLS: [(u16, &str); LEN] = [
    (PITCH_SPREAD, "Pitch spread"),
    (PITCH_DRIFT, "Pitch drift"),
    (PHASE, "Start phase"),
    (FILTER_SPREAD, "VCF spread"),
    (FILTER_DRIFT, "VCF drift"),
    (TIMING, "Env time"),
    (LEVEL, "Level"),
];

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Variation {
    pub values: [f32; LEN],
    // 0 = legacy, 0.5 = linked with a stored mix, 1 = independent.
    pub mode: f32,
}

impl LabPatch {
    pub fn independent(&self) -> bool {
        self.variation.mode >= 0.75
    }

    pub fn variation_amount(&self, id: u16) -> f32 {
        if self.independent() {
            self.variation.values[(id - PITCH_SPREAD) as usize]
        } else if id == FILTER_DRIFT {
            0.
        } else {
            self.vintage
        }
    }
}

pub fn switch(lab: &mut [f32; COUNT], independent: bool) {
    if independent && lab[offset(MODE)] < 0.25 {
        let vintage = lab[offset(super::VINTAGE)];
        lab[offset(PITCH_SPREAD)..=offset(LEVEL)].fill(vintage);
        lab[offset(FILTER_DRIFT)] = 0.;
    }
    if independent {
        lab[offset(MODE)] = 1.;
    } else if lab[offset(MODE)] >= 0.75 {
        lab[offset(MODE)] = 0.5;
    }
}

pub fn stable_sub(lab: &mut [f32; COUNT]) {
    switch(lab, true);
    lab[offset(PITCH_SPREAD)..=offset(PHASE)].fill(0.);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::devices::lab440 as l;
    #[test]
    fn lab440_vintage_switch_keeps_both_settings() {
        let mut p = l::preset(l::MEDIANOCHE);
        let old = LabPatch::from_params(&p);
        switch(&mut p.lab, true);
        for (id, _) in CONTROLS {
            assert_eq!(
                LabPatch::from_params(&p).variation_amount(id),
                old.variation_amount(id)
            );
        }
        p.set_param(FILTER_DRIFT, 0.8);
        stable_sub(&mut p.lab);
        let sub = LabPatch::from_params(&p);
        assert_eq!(sub.variation_amount(PITCH_DRIFT), 0.);
        assert_eq!(sub.variation_amount(FILTER_SPREAD), old.vintage);
        assert_eq!(sub.variation_amount(FILTER_DRIFT), 0.8);
        switch(&mut p.lab, false);
        let linked = LabPatch::from_params(&p);
        assert_eq!(linked.variation_amount(PITCH_DRIFT), old.vintage);
        assert_eq!(linked.variation_amount(FILTER_DRIFT), 0.);
        switch(&mut p.lab, true);
        assert_eq!(LabPatch::from_params(&p), sub);
    }
}
