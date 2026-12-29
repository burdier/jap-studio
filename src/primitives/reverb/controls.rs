use crate::{ParameterId, ParameterSpec};

pub const FREEZE: ParameterId = ParameterId(0);
pub const PREDELAY_MS: ParameterId = ParameterId(1);
pub const DECAY_S: ParameterId = ParameterId(2);
pub const SIZE_PCT: ParameterId = ParameterId(3);
pub const DIFFUSION_PCT: ParameterId = ParameterId(4);
pub const LOW_CUT_HZ: ParameterId = ParameterId(5);
pub const HIGH_CUT_HZ: ParameterId = ParameterId(6);
pub const DAMP_PCT: ParameterId = ParameterId(7);
pub const MIX_PCT: ParameterId = ParameterId(8);
pub const SYNC: ParameterId = ParameterId(9);
pub const PRE_DIV: ParameterId = ParameterId(10);
pub const DECAY_DIV: ParameterId = ParameterId(11);
pub const EARLY_PCT: ParameterId = ParameterId(12);

/// BPM-synced Pre-Delay divisions (`Off` .. `1/8`).
pub const REVERB_PRE_DIVISIONS: [(&str, f64); 5] = [
    ("Off", 0.0),
    ("1/64", 0.0625),
    ("1/32", 0.125),
    ("1/16", 0.25),
    ("1/8", 0.5),
];

/// BPM-synced Decay divisions (`1/4` .. `8 bars`).
pub const REVERB_DECAY_DIVISIONS: [(&str, f64); 6] = [
    ("1/4", 1.0),
    ("1/2", 2.0),
    ("1 bar", 4.0),
    ("2 bars", 8.0),
    ("4 bars", 16.0),
    ("8 bars", 32.0),
];

pub fn predelay_sync_ms(index: u8, bpm: f64) -> f32 {
    let beats = REVERB_PRE_DIVISIONS
        .get(usize::from(index))
        .map_or(0.125, |&(_, b)| b);
    let safe_bpm = bpm.clamp(20.0, 360.0);
    (beats * 60_000.0 / safe_bpm) as f32
}

pub fn decay_sync_s(index: u8, bpm: f64) -> f32 {
    let beats = REVERB_DECAY_DIVISIONS
        .get(usize::from(index))
        .map_or(4.0, |&(_, b)| b);
    let safe_bpm = bpm.clamp(20.0, 360.0);
    (beats * 60.0 / safe_bpm) as f32
}

pub fn predelay_div_label(index: u8) -> &'static str {
    REVERB_PRE_DIVISIONS
        .get(usize::from(index))
        .map_or("1/32", |&(l, _)| l)
}

pub fn decay_div_label(index: u8) -> &'static str {
    REVERB_DECAY_DIVISIONS
        .get(usize::from(index))
        .map_or("1 bar", |&(l, _)| l)
}

pub(super) const PARAMETERS: &[ParameterSpec] = &[
    ParameterSpec {
        id: FREEZE,
        key: "freeze",
        name: "Freeze",
        unit: "type",
        min: 0.0,
        max: 1.0,
        default: 0.0,
    },
    ParameterSpec {
        id: PREDELAY_MS,
        key: "predelay",
        name: "Pre-Delay",
        unit: "ms",
        min: 0.0,
        max: 250.0,
        default: 18.0,
    },
    ParameterSpec {
        id: DECAY_S,
        key: "decay",
        name: "Decay",
        unit: "s",
        min: 0.2,
        max: 20.0,
        default: 2.4,
    },
    ParameterSpec {
        id: SIZE_PCT,
        key: "size",
        name: "Size",
        unit: "%",
        min: 10.0,
        max: 100.0,
        default: 65.0,
    },
    ParameterSpec {
        id: DIFFUSION_PCT,
        key: "diffusion",
        name: "Diffusion",
        unit: "%",
        min: 0.0,
        max: 100.0,
        default: 75.0,
    },
    ParameterSpec {
        id: LOW_CUT_HZ,
        key: "low_cut",
        name: "Low Cut",
        unit: "Hz",
        min: 20.0,
        max: 1000.0,
        default: 120.0,
    },
    ParameterSpec {
        id: HIGH_CUT_HZ,
        key: "high_cut",
        name: "High Cut",
        unit: "Hz",
        min: 1000.0,
        max: 20000.0,
        default: 10000.0,
    },
    ParameterSpec {
        id: DAMP_PCT,
        key: "damp",
        name: "Damping",
        unit: "%",
        min: 0.0,
        max: 100.0,
        default: 40.0,
    },
    ParameterSpec {
        id: MIX_PCT,
        key: "mix",
        name: "Dry/Wet",
        unit: "%",
        min: 0.0,
        max: 100.0,
        default: 32.0,
    },
    ParameterSpec {
        id: SYNC,
        key: "sync",
        name: "Tempo",
        unit: "type",
        min: 0.0,
        max: 1.0,
        default: 0.0,
    },
    ParameterSpec {
        id: PRE_DIV,
        key: "pre_div",
        name: "Pre-Delay Sync",
        unit: "type",
        min: 0.0,
        max: 4.0,
        default: 2.0,
    },
    ParameterSpec {
        id: DECAY_DIV,
        key: "decay_div",
        name: "Decay Sync",
        unit: "type",
        min: 0.0,
        max: 5.0,
        default: 2.0,
    },
    ParameterSpec {
        id: EARLY_PCT,
        key: "early",
        name: "Early",
        unit: "%",
        min: 0.0,
        max: 100.0,
        default: 35.0,
    },
];
