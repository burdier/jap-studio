use crate::{ParameterId, ParameterSpec};

pub const MODE: ParameterId = ParameterId(0);
pub const TIME_L: ParameterId = ParameterId(1);
pub const TIME_R: ParameterId = ParameterId(2);
pub const FEEDBACK: ParameterId = ParameterId(3);
pub const HP_HZ: ParameterId = ParameterId(4);
pub const LP_HZ: ParameterId = ParameterId(5);
pub const DRIVE: ParameterId = ParameterId(6);
pub const WOBBLE: ParameterId = ParameterId(7);
pub const MIX: ParameterId = ParameterId(8);
pub const SYNC: ParameterId = ParameterId(9);
pub const DIV_L: ParameterId = ParameterId(10);
pub const DIV_R: ParameterId = ParameterId(11);

pub const MODE_STEREO: u8 = 0;
pub const MODE_PING_PONG: u8 = 1;
pub const MODE_MID_SIDE: u8 = 2;

/// Ableton Echo-style musical divisions (`1/16` .. `1/1`).
pub const ECHO_DIVISIONS: [(&str, f64); 9] = [
    ("1/16", 0.25),
    ("1/8T", 1.0 / 3.0),
    ("1/8", 0.5),
    ("1/8.", 0.75),
    ("1/4T", 2.0 / 3.0),
    ("1/4", 1.0),
    ("1/4.", 1.5),
    ("1/2", 2.0),
    ("1/1", 4.0),
];

pub fn division_ms(index: u8, bpm: f64) -> f32 {
    let beats = ECHO_DIVISIONS
        .get(usize::from(index))
        .map_or(0.75, |&(_, b)| b);
    let safe_bpm = bpm.clamp(20.0, 360.0);
    (beats * 60_000.0 / safe_bpm) as f32
}

pub fn division_label(index: u8) -> &'static str {
    ECHO_DIVISIONS
        .get(usize::from(index))
        .map_or("1/8.", |&(l, _)| l)
}

pub(super) const PARAMETERS: &[ParameterSpec] = &[
    ParameterSpec {
        id: MODE,
        key: "mode",
        name: "Mode",
        unit: "type",
        min: 0.0,
        max: 2.0,
        default: 0.0,
    },
    ParameterSpec {
        id: TIME_L,
        key: "time_l",
        name: "Time L",
        unit: "ms",
        min: 1.0,
        max: 2000.0,
        default: 375.0,
    },
    ParameterSpec {
        id: TIME_R,
        key: "time_r",
        name: "Time R",
        unit: "ms",
        min: 1.0,
        max: 2000.0,
        default: 375.0,
    },
    ParameterSpec {
        id: FEEDBACK,
        key: "feedback",
        name: "Feedback",
        unit: "%",
        min: 0.0,
        max: 95.0,
        default: 42.0,
    },
    ParameterSpec {
        id: HP_HZ,
        key: "hp",
        name: "HP Filter",
        unit: "Hz",
        min: 20.0,
        max: 4000.0,
        default: 120.0,
    },
    ParameterSpec {
        id: LP_HZ,
        key: "lp",
        name: "LP Filter",
        unit: "Hz",
        min: 500.0,
        max: 20000.0,
        default: 6500.0,
    },
    ParameterSpec {
        id: DRIVE,
        key: "drive",
        name: "Drive",
        unit: "%",
        min: 0.0,
        max: 100.0,
        default: 15.0,
    },
    ParameterSpec {
        id: WOBBLE,
        key: "wobble",
        name: "Wobble",
        unit: "%",
        min: 0.0,
        max: 100.0,
        default: 12.0,
    },
    ParameterSpec {
        id: MIX,
        key: "mix",
        name: "Dry/Wet",
        unit: "%",
        min: 0.0,
        max: 100.0,
        default: 30.0,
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
        id: DIV_L,
        key: "div_l",
        name: "Division L",
        unit: "type",
        min: 0.0,
        max: 8.0,
        default: 3.0,
    },
    ParameterSpec {
        id: DIV_R,
        key: "div_r",
        name: "Division R",
        unit: "type",
        min: 0.0,
        max: 8.0,
        default: 3.0,
    },
];
