//! Normalized patch lanes use the native project format. Audition commands
//! share the live-control queue but never appear in patches or automation.
use super::{SynthEngineKind, SynthParamSpec, SynthParams, param};
pub const CAPO: u16 = param::SHAPE;
pub const NYLON: u16 = param::BODY;
pub const FUNK: u16 = param::MOTION;
pub const PLAY: u16 = 60000;
pub const PLUCK: u16 = 60001;
pub const STRUM: u16 = 60002;
pub const MUTE: u16 = 60003;
pub const OPEN: [u8; 6] = [64, 59, 55, 50, 45, 40];

pub fn capo(p: &SynthParams) -> u8 {
    (p.shape * 12.).round().clamp(0., 12.) as u8
}

pub const LANES: &[SynthParamSpec] = &[
    SynthParamSpec {
        id: CAPO,
        label: "Capo",
        group: "Hay Guitar",
    },
    SynthParamSpec {
        id: NYLON,
        label: "Nylon",
        group: "Hay Guitar",
    },
    SynthParamSpec {
        id: FUNK,
        label: "Afrobeat funk",
        group: "Hay Guitar",
    },
    SynthParamSpec {
        id: param::GAIN,
        label: "Gain",
        group: "Hay Guitar",
    },
];

pub fn preset() -> SynthParams {
    let mut p = SynthParams::init_clean();
    p.engine = SynthEngineKind::Guitar;
    p.preset_name = "Acústica".into();
    p.shape = 5. / 12.;
    p.body = 0.;
    p.motion = 0.;
    p.gain = 0.82;
    p
}
