//! Hay Choir uses the native patch and automation format. The controls below
//! are continuous lanes already carried by projects and live parameter messages.
use super::{RoomKind, SynthEngineKind, SynthParamSpec, SynthParams, param};

pub const MAX_SINGERS: usize = 14;
pub const LINK: u16 = param::GLIDE;
pub const PROPAGATION: u16 = param::SUB_LEVEL;
pub const NASAL: u16 = param::OSC_B_LEVEL;
pub const SOLO: u16 = param::FILTER_DRIVE;
pub const MAX_LINK_MS: f32 = 180.;
pub fn singers(value: f32) -> usize {
    1 + ((MAX_SINGERS - 1) as f32 * value.clamp(0., 1.)).round() as usize
}

// X goes from back to front and Y from closed to open. These are design
// targets in Hz for a neutral voice, not measurements of a specific singer.
pub const VOWELS: [(&str, f32, f32, [f32; 5]); 7] = [
    ("U", 0.10, 0.12, [310., 790., 2250., 3350., 4050.]),
    ("O", 0.14, 0.54, [490., 910., 2410., 3330., 4100.]),
    ("A", 0.49, 0.88, [770., 1210., 2580., 3430., 4260.]),
    ("E", 0.85, 0.49, [490., 1960., 2590., 3450., 4270.]),
    ("I", 0.91, 0.12, [285., 2190., 3010., 3680., 4370.]),
    ("Ö", 0.49, 0.32, [415., 1500., 2080., 3240., 4090.]),
    ("Æ", 0.77, 0.78, [705., 1690., 2520., 3430., 4220.]),
];

pub fn formants(x: f32, y: f32) -> [f32; 5] {
    interpolate_vowels(x, y, |i| VOWELS[i].3)
}

pub(crate) fn interpolate_vowels<const N: usize>(
    x: f32,
    y: f32,
    values: impl Fn(usize) -> [f32; N],
) -> [f32; N] {
    let mut f = [0.; N];
    let mut total = 0.;
    for (i, (_, cx, cy, _)) in VOWELS.into_iter().enumerate() {
        let r2 = (x - cx).powi(2) + (y - cy).powi(2);
        let w = 1. / (0.008 + r2).powi(2);
        total += w;
        for (sum, a) in f.iter_mut().zip(values(i)) {
            *sum += w * a;
        }
    }
    f.map(|s| s / total)
}

const fn lane(id: u16, label: &'static str) -> SynthParamSpec {
    SynthParamSpec {
        id,
        label,
        group: "Hay Choir",
    }
}
pub const LANES: &[SynthParamSpec] = &[
    lane(param::SHAPE, "Vowel · Front"),
    lane(param::TONE, "Vowel · Open"),
    lane(param::OSC_A_LEVEL, "Singers"),
    lane(param::BODY, "Register blend"),
    lane(param::FILTER_RES, "Body size"),
    lane(param::NOISE_LEVEL, "Breath"),
    lane(PROPAGATION, "Vocal tract"),
    lane(NASAL, "Nasal"),
    lane(LINK, "Link gaps"),
    lane(SOLO, "Solo legato"),
    lane(param::MOTION, "Vibrato"),
    lane(param::LFO1_RATE, "Vibrato speed"),
    lane(param::OSC_A_DETUNE, "Tuning spread"),
    lane(param::TIME, "Timing spread"),
    lane(param::ENV1_ATTACK, "Attack"),
    lane(param::ENV1_RELEASE, "Release"),
    lane(param::OSC_A_SPREAD, "Width"),
    lane(param::DISTANCE, "Hall"),
    lane(param::TOUCH, "Velocity"),
    lane(param::GAIN, "Output"),
];

pub const NAMES: [&str; 5] = ["Capilla", "Velo", "Cámara", "Graves", "A solas"];
pub fn preset(index: usize) -> SynthParams {
    // Vowel, section size, upper voices, vibrato, air, attack, release, space.
    let (v, n, blend, vibrato, air, attack, release, hall) = match index {
        1 => (0, 14, 0.78, 0.30, 0.63, 0.40, 0.26, 0.70),
        2 => (3, 6, 0.48, 0.21, 0.12, 0.14, 0.11, 0.22),
        3 => (1, 10, 0.04, 0.37, 0.21, 0.22, 0.19, 0.41),
        4 => (2, 1, 0.57, 0.48, 0.31, 0.16, 0.13, 0.16),
        _ => (2, 12, 0.52, 0.42, 0.24, 0.24, 0.18, 0.49),
    };
    let mut p = SynthParams::init_clean();
    p.preset_name = NAMES.get(index).unwrap_or(&NAMES[0]).to_string();
    p.engine = SynthEngineKind::Choir;
    p.shape = VOWELS[v].1;
    p.tone = VOWELS[v].2;
    p.body = blend;
    p.motion = vibrato;
    p.time = 0.38;
    p.glide = 0.84;
    p.gain = 0.77;
    p.touch = 0.73;
    p.room = RoomKind::Hall;
    p.distance = hall;
    let voice = &mut p.voice;
    voice.sub_level = 0.;
    voice.osc_a_level = (n - 1) as f32 / (MAX_SINGERS - 1) as f32;
    voice.osc_a_detune = 0.36;
    voice.osc_a_spread = 0.76;
    voice.noise_level = air;
    voice.osc_b_level = [0.18, 0.09, 0.24, 0.14, 0.30]
        .get(index)
        .copied()
        .unwrap_or(0.18);
    voice.filter_drive = f32::from(index == 4);
    voice.filter_res = 0.50;
    voice.lfo1_rate = 0.52;
    voice.env1_override = true;
    voice.env1_attack = attack;
    voice.env1_sustain = 1.;
    voice.env1_release = release;
    voice.chorus_mix = 0.;
    voice.dist_mix = 0.;
    p
}

pub fn readout(id: u16, v: f32) -> String {
    match id {
        LINK if v <= 0. => "Off".into(),
        LINK => format!("{:.0} ms", MAX_LINK_MS * v),
        SOLO => (if v >= 0.5 { "Solo" } else { "Poly" }).into(),
        param::OSC_A_LEVEL => singers(v).to_string(),
        param::OSC_A_DETUNE => format!("±{:.1} ct", v * 22.),
        param::TIME => format!("{:.0} ms", v * 80.),
        param::LFO1_RATE => format!("{:.1} Hz", 3.5 + v * 4.),
        param::MOTION => format!("{:.0} ct", v * 40.),
        param::ENV1_ATTACK => format!("{:.0} ms", 1.5 + 2400. * v * v),
        param::ENV1_RELEASE => format!("{:.0} ms", 20. + 4000. * v * v),
        _ => format!("{:.0}%", 100. * v),
    }
}
