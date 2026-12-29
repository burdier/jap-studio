//! Stable control IDs shared by the factory descriptor and patched devices.
use super::{ParameterId, ParameterSpec};

pub const THRESHOLD: ParameterId = ParameterId(0);
pub const RATIO: ParameterId = ParameterId(1);
pub const ATTACK: ParameterId = ParameterId(2);
pub const RELEASE: ParameterId = ParameterId(3);
pub const KNEE: ParameterId = ParameterId(4);
pub const MAKEUP: ParameterId = ParameterId(5);
pub const MIX: ParameterId = ParameterId(6);
pub const MODE: ParameterId = ParameterId(7);
pub const SC_GAIN: ParameterId = ParameterId(8);
pub const SC_HP: ParameterId = ParameterId(9);
pub const LOOKAHEAD: ParameterId = ParameterId(10);
pub const HOLD: ParameterId = ParameterId(11);
pub const RANGE: ParameterId = ParameterId(12);
pub const AUTO_RELEASE: ParameterId = ParameterId(13);
pub const SC_LP: ParameterId = ParameterId(14);
pub const SC_LISTEN: ParameterId = ParameterId(15);
pub const LINK: ParameterId = ParameterId(16);
pub const AUTO_MAKEUP: ParameterId = ParameterId(17);
pub const DRIVE: ParameterId = ParameterId(18);

const fn spec(
    id: ParameterId,
    key: &'static str,
    name: &'static str,
    unit: &'static str,
    min: f32,
    max: f32,
    default: f32,
) -> ParameterSpec {
    ParameterSpec {
        id,
        key,
        name,
        unit,
        min,
        max,
        default,
    }
}

pub(super) const PARAMETERS: [ParameterSpec; 19] = [
    spec(THRESHOLD, "threshold", "Threshold", "dB", -60.0, 0.0, -18.0),
    spec(RATIO, "ratio", "Ratio", ":1", 1.0, 20.0, 2.0),
    spec(ATTACK, "attack", "Attack", "ms", 0.01, 1000.0, 2.0),
    spec(RELEASE, "release", "Release", "ms", 1.0, 3000.0, 50.0),
    spec(KNEE, "knee", "Knee", "dB", 0.0, 18.0, 6.0),
    spec(MAKEUP, "makeup", "Output", "dB", -18.0, 24.0, 0.0),
    spec(MIX, "mix", "Dry/Wet", "%", 0.0, 100.0, 100.0),
    spec(MODE, "mode", "Style", "type", 0.0, 4.0, 0.0),
    spec(SC_GAIN, "sc_gain", "SC Gain", "dB", -24.0, 24.0, 0.0),
    spec(SC_HP, "sc_hp", "SC EQ HP", "Hz", 20.0, 12000.0, 20.0),
    spec(LOOKAHEAD, "lookahead", "Lookahead", "ms", 0.0, 20.0, 0.0),
    spec(HOLD, "hold", "Hold", "ms", 0.0, 500.0, 0.0),
    spec(RANGE, "range", "Range", "dB", 0.0, 60.0, 60.0),
    spec(
        AUTO_RELEASE,
        "auto_release",
        "Auto Rel",
        "type",
        0.0,
        1.0,
        0.0,
    ),
    spec(SC_LP, "sc_lp", "SC EQ LP", "Hz", 80.0, 20000.0, 20000.0),
    spec(SC_LISTEN, "sc_listen", "SC Listen", "type", 0.0, 1.0, 0.0),
    spec(LINK, "link", "Stereo Link", "%", 0.0, 100.0, 100.0),
    spec(
        AUTO_MAKEUP,
        "auto_makeup",
        "Auto Gain",
        "type",
        0.0,
        1.0,
        0.0,
    ),
    spec(DRIVE, "drive", "Drive", "%", 0.0, 100.0, 0.0),
];
