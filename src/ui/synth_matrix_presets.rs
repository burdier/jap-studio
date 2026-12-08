//! Curated famous sound & effect templates for the 12-slot Synth Mod Matrix.
use elevate::devices::synth::{
    DistMode, FilterKind, LfoShape, ModSlot, ModSource, ModTarget, WarpMode, param,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::ui) enum MatrixPresetCategory {
    #[default]
    All,
    Bass,
    LeadsPlucks,
    RhythmGate,
    FxTexture,
    Expressive,
}

impl MatrixPresetCategory {
    pub const ALL: [Self; 6] = [
        Self::All,
        Self::Bass,
        Self::LeadsPlucks,
        Self::RhythmGate,
        Self::FxTexture,
        Self::Expressive,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Bass => "Bass & Acid",
            Self::LeadsPlucks => "Leads & Plucks",
            Self::RhythmGate => "Rhythm & Gate",
            Self::FxTexture => "FX & Texture",
            Self::Expressive => "Expressive",
        }
    }
}

#[derive(Clone, Copy)]
pub(in crate::ui) struct MatrixPreset {
    pub id: &'static str,
    pub name: &'static str,
    pub category: MatrixPresetCategory,
    pub badge: &'static str,
    pub description: &'static str,
    pub slots: &'static [ModSlot],
    /// Optional modulator / filter / FX shaping applied when `Routes Only` is off.
    /// Never overwrites oscillator wavetables (`OSC_A_TABLE` / `OSC_B_TABLE`), engine, or gain.
    pub mod_shape: &'static [(u16, f32)],
}

const fn m(source: ModSource, target: ModTarget, amount: f32) -> ModSlot {
    ModSlot {
        source,
        target,
        amount,
    }
}

pub(in crate::ui) const MATRIX_PRESETS: &[MatrixPreset] = &[
    MatrixPreset {
        id: "dubstep-wobble",
        name: "Dubstep Wobble 1/8",
        category: MatrixPresetCategory::Bass,
        badge: "Dubstep",
        description: "Synced 1/8 Tri LFO1 sweeps Filter Cutoff, WT Frame & Dist Drive · Vel/Mod → Rate",
        slots: &[
            m(ModSource::Lfo1, ModTarget::FilterCutoff, 0.58),
            m(ModSource::Lfo1, ModTarget::OscAPos, 0.42),
            m(ModSource::Lfo1, ModTarget::DistDrive, 0.34),
            m(ModSource::Lfo1, ModTarget::FilterRes, 0.18),
            m(ModSource::Velocity, ModTarget::Lfo1Rate, 0.14),
            m(ModSource::ModWheel, ModTarget::Lfo1Rate, 0.28),
        ],
        mod_shape: &[
            (param::LFO1_SHAPE, LfoShape::Tri as u8 as f32),
            (param::LFO1_SYNC, 1.0),
            (param::LFO1_RETRIGGER, 1.0),
            (param::LFO1_RATE, 0.714),
            (param::TONE, 0.34),
            (param::FILTER_KIND, FilterKind::Lp24 as u8 as f32),
            (param::FILTER_RES, 0.42),
            (param::FILTER_DRIVE, 0.40),
            (param::DIST_MODE, DistMode::Soft as u8 as f32),
            (param::DIST_DRIVE, 0.45),
            (param::DIST_MIX, 0.40),
        ],
    },
    MatrixPreset {
        id: "skrillex-growl",
        name: "FM Monster Growl",
        category: MatrixPresetCategory::Bass,
        badge: "Growl",
        description: "Saw ↓ LFO1 drives Fold Warp, BP12 formant Cutoff & Drive for aggressive bass growls",
        slots: &[
            m(ModSource::Lfo1, ModTarget::OscAWarp, 0.62),
            m(ModSource::Lfo1, ModTarget::FilterCutoff, 0.50),
            m(ModSource::Lfo1, ModTarget::OscAPos, 0.45),
            m(ModSource::Lfo1, ModTarget::FilterDrive, 0.36),
            m(ModSource::Env2, ModTarget::FilterRes, 0.28),
            m(ModSource::Velocity, ModTarget::DistDrive, 0.24),
        ],
        mod_shape: &[
            (param::LFO1_SHAPE, LfoShape::SawDown as u8 as f32),
            (param::LFO1_SYNC, 1.0),
            (param::LFO1_RETRIGGER, 1.0),
            (param::LFO1_RATE, 0.571),
            (param::OSC_A_WARP_MODE, WarpMode::Fold as u8 as f32),
            (param::OSC_A_WARP, 0.28),
            (param::TONE, 0.36),
            (param::FILTER_KIND, FilterKind::Bp12 as u8 as f32),
            (param::FILTER_RES, 0.50),
            (param::FILTER_DRIVE, 0.42),
            (param::DIST_MODE, DistMode::Fold as u8 as f32),
            (param::DIST_DRIVE, 0.52),
            (param::DIST_MIX, 0.46),
        ],
    },
    MatrixPreset {
        id: "acid-303",
        name: "Acid 303 Squelch",
        category: MatrixPresetCategory::Bass,
        badge: "303",
        description: "Snappy ENV2 LP24 squelch + Glide + Hard Dist accent responding strongly to Velocity",
        slots: &[
            m(ModSource::Env2, ModTarget::FilterCutoff, 0.64),
            m(ModSource::Env2, ModTarget::OscAWarp, 0.22),
            m(ModSource::Velocity, ModTarget::FilterCutoff, 0.24),
            m(ModSource::Velocity, ModTarget::DistDrive, 0.30),
            m(ModSource::ModWheel, ModTarget::FilterRes, 0.26),
        ],
        mod_shape: &[
            (param::ENV2_ATTACK, 0.0),
            (param::ENV2_DECAY, 0.24),
            (param::ENV2_SUSTAIN, 0.06),
            (param::ENV2_RELEASE, 0.14),
            (param::TONE, 0.24),
            (param::FILTER_KIND, FilterKind::Lp24 as u8 as f32),
            (param::FILTER_RES, 0.66),
            (param::FILTER_DRIVE, 0.52),
            (param::GLIDE, 0.36),
            (param::DIST_MODE, DistMode::Hard as u8 as f32),
            (param::DIST_DRIVE, 0.42),
            (param::DIST_MIX, 0.36),
        ],
    },
    MatrixPreset {
        id: "808-punch",
        name: "808 Punch & Drop",
        category: MatrixPresetCategory::Bass,
        badge: "808",
        description: "ENV3 transient kicks Pitch +12 st down into thick Sub glide & Velocity saturation",
        slots: &[
            m(ModSource::Env3, ModTarget::OscAPitch, 0.52),
            m(ModSource::Env3, ModTarget::FilterCutoff, 0.26),
            m(ModSource::Env3, ModTarget::DistDrive, 0.28),
            m(ModSource::Velocity, ModTarget::DistDrive, 0.26),
            m(ModSource::Velocity, ModTarget::OutGain, 0.18),
        ],
        mod_shape: &[
            (param::ENV3_DECAY, 0.14),
            (param::TONE, 0.32),
            (param::FILTER_KIND, FilterKind::Lp12 as u8 as f32),
            (param::FILTER_RES, 0.18),
            (param::GLIDE, 0.32),
            (param::SUB_LEVEL, 0.72),
            (param::SUB_OCTAVE, 0.0),
            (param::DIST_MODE, DistMode::Soft as u8 as f32),
            (param::DIST_DRIVE, 0.46),
            (param::DIST_MIX, 0.40),
            (param::ENV1_ATTACK, 0.0),
            (param::ENV1_DECAY, 0.55),
            (param::ENV1_SUSTAIN, 0.30),
            (param::ENV1_RELEASE, 0.34),
        ],
    },
    MatrixPreset {
        id: "reese-neuro",
        name: "Reese Neuro Drift",
        category: MatrixPresetCategory::Bass,
        badge: "Neuro",
        description: "Dual-LFO phase & detune motion across LP24 + wide Pan + Motion warp",
        slots: &[
            m(ModSource::Lfo1, ModTarget::FilterCutoff, 0.36),
            m(ModSource::Lfo1, ModTarget::OscADetune, 0.28),
            m(ModSource::Lfo2, ModTarget::OscAPos, 0.40),
            m(ModSource::Lfo2, ModTarget::Pan, 0.32),
            m(ModSource::Motion, ModTarget::OscAWarp, 0.38),
        ],
        mod_shape: &[
            (param::LFO1_SHAPE, LfoShape::Sine as u8 as f32),
            (param::LFO1_SYNC, 0.0),
            (param::LFO1_RATE, 0.30),
            (param::LFO2_SHAPE, LfoShape::Tri as u8 as f32),
            (param::LFO2_SYNC, 0.0),
            (param::LFO2_RATE, 0.42),
            (param::TONE, 0.42),
            (param::FILTER_KIND, FilterKind::Lp24 as u8 as f32),
            (param::FILTER_RES, 0.34),
            (param::FILTER_DRIVE, 0.44),
            (param::GLIDE, 0.44),
            (param::DIST_MODE, DistMode::Soft as u8 as f32),
            (param::DIST_DRIVE, 0.45),
            (param::DIST_MIX, 0.40),
        ],
    },
    MatrixPreset {
        id: "deadmau5-pluck",
        name: "Progressive Pluck",
        category: MatrixPresetCategory::LeadsPlucks,
        badge: "Pluck",
        description: "Iconic Deadmau5-style ENV2 LP24 filter pluck with Velocity sparkle & Chorus width",
        slots: &[
            m(ModSource::Env2, ModTarget::FilterCutoff, 0.65),
            m(ModSource::Env2, ModTarget::OscAPos, 0.22),
            m(ModSource::Velocity, ModTarget::FilterCutoff, 0.22),
            m(ModSource::Velocity, ModTarget::OutGain, 0.18),
            m(ModSource::Keytrack, ModTarget::FilterCutoff, 0.18),
        ],
        mod_shape: &[
            (param::ENV2_ATTACK, 0.0),
            (param::ENV2_DECAY, 0.34),
            (param::ENV2_SUSTAIN, 0.08),
            (param::ENV2_RELEASE, 0.24),
            (param::ENV1_ATTACK, 0.0),
            (param::ENV1_DECAY, 0.42),
            (param::ENV1_SUSTAIN, 0.12),
            (param::ENV1_RELEASE, 0.32),
            (param::TONE, 0.22),
            (param::FILTER_KIND, FilterKind::Lp24 as u8 as f32),
            (param::FILTER_RES, 0.22),
            (param::CHORUS_MIX, 0.34),
        ],
    },
    MatrixPreset {
        id: "supersaw-anthem",
        name: "Supersaw Anthem",
        category: MatrixPresetCategory::LeadsPlucks,
        badge: "Lead",
        description: "Lush ENV2 filter bloom + classic subtle LFO1 vibrato + Space Distance → Chorus",
        slots: &[
            m(ModSource::Env2, ModTarget::FilterCutoff, 0.36),
            m(ModSource::Env2, ModTarget::OscADetune, 0.14),
            m(ModSource::Lfo1, ModTarget::OscAPitch, 0.015),
            m(ModSource::ModWheel, ModTarget::Lfo1Rate, 0.24),
            m(ModSource::ModWheel, ModTarget::FilterCutoff, 0.28),
            m(ModSource::Distance, ModTarget::ChorusMix, 0.42),
        ],
        mod_shape: &[
            (param::ENV2_ATTACK, 0.04),
            (param::ENV2_DECAY, 0.32),
            (param::ENV2_SUSTAIN, 0.72),
            (param::ENV2_RELEASE, 0.38),
            (param::LFO1_SHAPE, LfoShape::Sine as u8 as f32),
            (param::LFO1_SYNC, 0.0),
            (param::LFO1_RATE, 0.62),
            (param::TONE, 0.56),
            (param::FILTER_KIND, FilterKind::Lp12 as u8 as f32),
            (param::FILTER_RES, 0.16),
            (param::CHORUS_MIX, 0.36),
            (param::OSC_A_UNISON, 7.0),
            (param::OSC_A_DETUNE, 0.42),
            (param::OSC_A_SPREAD, 0.90),
        ],
    },
    MatrixPreset {
        id: "juno-chorus",
        name: "Juno-60 Analog",
        category: MatrixPresetCategory::LeadsPlucks,
        badge: "Vintage",
        description: "Warm DCO pitch drift (LFO + per-voice Random), silky LP24 envelope & Juno Chorus",
        slots: &[
            m(ModSource::Lfo1, ModTarget::OscAPitch, 0.012),
            m(ModSource::Lfo1, ModTarget::OscAPos, 0.18),
            m(ModSource::Env2, ModTarget::FilterCutoff, 0.42),
            m(ModSource::Random, ModTarget::OscAPitch, 0.008),
            m(ModSource::Random, ModTarget::Pan, 0.18),
            m(ModSource::Keytrack, ModTarget::FilterCutoff, 0.20),
        ],
        mod_shape: &[
            (param::LFO1_SHAPE, LfoShape::Tri as u8 as f32),
            (param::LFO1_SYNC, 0.0),
            (param::LFO1_RATE, 0.18),
            (param::ENV2_ATTACK, 0.02),
            (param::ENV2_DECAY, 0.48),
            (param::ENV2_SUSTAIN, 0.45),
            (param::ENV2_RELEASE, 0.46),
            (param::ENV1_ATTACK, 0.02),
            (param::ENV1_DECAY, 0.45),
            (param::ENV1_SUSTAIN, 0.72),
            (param::ENV1_RELEASE, 0.45),
            (param::TONE, 0.46),
            (param::FILTER_KIND, FilterKind::Lp24 as u8 as f32),
            (param::FILTER_RES, 0.26),
            (param::CHORUS_MIX, 0.62),
            (param::CHORUS_RATE, 0.35),
        ],
    },
    MatrixPreset {
        id: "talkbox-wah",
        name: "Funk Talkbox Wah",
        category: MatrixPresetCategory::LeadsPlucks,
        badge: "Wah",
        description: "Expressive BP12 resonant vowel quack driven by ENV2 & picking Velocity",
        slots: &[
            m(ModSource::Env2, ModTarget::FilterCutoff, 0.52),
            m(ModSource::Env2, ModTarget::FilterRes, 0.22),
            m(ModSource::Env2, ModTarget::OscAWarp, 0.35),
            m(ModSource::Velocity, ModTarget::FilterCutoff, 0.28),
        ],
        mod_shape: &[
            (param::ENV2_ATTACK, 0.04),
            (param::ENV2_DECAY, 0.28),
            (param::ENV2_SUSTAIN, 0.15),
            (param::ENV2_RELEASE, 0.16),
            (param::TONE, 0.28),
            (param::FILTER_KIND, FilterKind::Bp12 as u8 as f32),
            (param::FILTER_RES, 0.56),
            (param::FILTER_DRIVE, 0.34),
            (param::DIST_MODE, DistMode::Soft as u8 as f32),
            (param::DIST_DRIVE, 0.28),
            (param::DIST_MIX, 0.25),
        ],
    },
    MatrixPreset {
        id: "edm-sidechain",
        name: "Sidechain Pump 1/4",
        category: MatrixPresetCategory::RhythmGate,
        badge: "Pump",
        description: "Classic 4-on-the-floor Saw ↑ 1/4 beat ducking on OutGain, OSC Level & Filter",
        slots: &[
            m(ModSource::Lfo1, ModTarget::OutGain, 0.85),
            m(ModSource::Lfo1, ModTarget::OscALevel, 0.52),
            m(ModSource::Lfo1, ModTarget::FilterCutoff, 0.42),
            m(ModSource::Lfo1, ModTarget::SubLevel, 0.22),
        ],
        mod_shape: &[
            (param::LFO1_SHAPE, LfoShape::SawUp as u8 as f32),
            (param::LFO1_SYNC, 1.0),
            (param::LFO1_RETRIGGER, 1.0),
            (param::LFO1_RATE, 0.571),
            (param::TONE, 0.50),
            (param::FILTER_KIND, FilterKind::Lp12 as u8 as f32),
            (param::FILTER_RES, 0.18),
            (param::CHORUS_MIX, 0.28),
        ],
    },
    MatrixPreset {
        id: "trance-gate-16",
        name: "Trance Gate 1/16",
        category: MatrixPresetCategory::RhythmGate,
        badge: "Gate",
        description: "Crisp Square 1/16 chopper gating amplitude & Cutoff while LFO2 pans in stereo",
        slots: &[
            m(ModSource::Lfo1, ModTarget::OscALevel, 0.85),
            m(ModSource::Lfo1, ModTarget::OscBLevel, 0.65),
            m(ModSource::Lfo1, ModTarget::OutGain, 0.65),
            m(ModSource::Lfo1, ModTarget::FilterCutoff, 0.52),
            m(ModSource::Lfo2, ModTarget::OscAPos, 0.36),
            m(ModSource::Lfo2, ModTarget::Pan, 0.45),
        ],
        mod_shape: &[
            (param::LFO1_SHAPE, LfoShape::Square as u8 as f32),
            (param::LFO1_SYNC, 1.0),
            (param::LFO1_RETRIGGER, 1.0),
            (param::LFO1_RATE, 0.857),
            (param::LFO2_SHAPE, LfoShape::Sine as u8 as f32),
            (param::LFO2_SYNC, 1.0),
            (param::LFO2_RATE, 0.286),
            (param::TONE, 0.36),
            (param::FILTER_KIND, FilterKind::Lp24 as u8 as f32),
            (param::FILTER_RES, 0.28),
            (param::CHORUS_MIX, 0.38),
        ],
    },
    MatrixPreset {
        id: "rhodes-autopan",
        name: "Rhodes Auto-Pan 1/8",
        category: MatrixPresetCategory::RhythmGate,
        badge: "Pan",
        description: "Wide synced 1/8 stereo suitcase bounce + gentle 1/4 tremolo & velocity bark",
        slots: &[
            m(ModSource::Lfo1, ModTarget::Pan, 0.78),
            m(ModSource::Lfo2, ModTarget::OutGain, 0.28),
            m(ModSource::Lfo2, ModTarget::FilterCutoff, 0.16),
            m(ModSource::Velocity, ModTarget::FilterCutoff, 0.28),
        ],
        mod_shape: &[
            (param::LFO1_SHAPE, LfoShape::Sine as u8 as f32),
            (param::LFO1_SYNC, 1.0),
            (param::LFO1_RETRIGGER, 0.0),
            (param::LFO1_RATE, 0.714),
            (param::LFO2_SHAPE, LfoShape::Sine as u8 as f32),
            (param::LFO2_SYNC, 1.0),
            (param::LFO2_RETRIGGER, 0.0),
            (param::LFO2_RATE, 0.571),
            (param::TONE, 0.60),
            (param::FILTER_KIND, FilterKind::Lp12 as u8 as f32),
            (param::FILTER_RES, 0.14),
            (param::CHORUS_MIX, 0.24),
        ],
    },
    MatrixPreset {
        id: "vhs-lofi-tape",
        name: "VHS Lo-Fi Tape",
        category: MatrixPresetCategory::FxTexture,
        badge: "Lo-Fi",
        description: "Nostalgic Boards of Canada wow & S&H flutter pitch warp, random detune & vinyl air",
        slots: &[
            m(ModSource::Lfo1, ModTarget::OscAPitch, 0.025),
            m(ModSource::Lfo1, ModTarget::FilterCutoff, -0.12),
            m(ModSource::Lfo2, ModTarget::OscAPitch, 0.015),
            m(ModSource::Lfo2, ModTarget::Pan, 0.22),
            m(ModSource::Random, ModTarget::OscADetune, 0.18),
        ],
        mod_shape: &[
            (param::LFO1_SHAPE, LfoShape::Sine as u8 as f32),
            (param::LFO1_SYNC, 0.0),
            (param::LFO1_RATE, 0.24),
            (param::LFO2_SHAPE, LfoShape::Random as u8 as f32),
            (param::LFO2_SYNC, 0.0),
            (param::LFO2_RATE, 0.62),
            (param::TONE, 0.52),
            (param::FILTER_KIND, FilterKind::Lp12 as u8 as f32),
            (param::FILTER_RES, 0.24),
            (param::NOISE_LEVEL, 0.22),
            (param::NOISE_COLOR, 0.45),
            (param::CHORUS_MIX, 0.42),
            (param::DIST_MODE, DistMode::Soft as u8 as f32),
            (param::DIST_DRIVE, 0.24),
            (param::DIST_MIX, 0.30),
        ],
    },
    MatrixPreset {
        id: "laser-zap",
        name: "Sci-Fi Laser Zap",
        category: MatrixPresetCategory::FxTexture,
        badge: "SFX",
        description: "Extreme ENV3 +22 st pitch dive & resonant LP24 sweep for retro arcade/psy zaps",
        slots: &[
            m(ModSource::Env3, ModTarget::OscAPitch, 0.92),
            m(ModSource::Env3, ModTarget::FilterCutoff, 0.62),
            m(ModSource::Env3, ModTarget::OscAWarp, 0.45),
            m(ModSource::Env2, ModTarget::FilterRes, 0.32),
        ],
        mod_shape: &[
            (param::ENV3_DECAY, 0.24),
            (param::ENV2_ATTACK, 0.0),
            (param::ENV2_DECAY, 0.28),
            (param::ENV2_SUSTAIN, 0.0),
            (param::ENV2_RELEASE, 0.18),
            (param::ENV1_ATTACK, 0.0),
            (param::ENV1_DECAY, 0.32),
            (param::ENV1_SUSTAIN, 0.05),
            (param::ENV1_RELEASE, 0.20),
            (param::TONE, 0.26),
            (param::FILTER_KIND, FilterKind::Lp24 as u8 as f32),
            (param::FILTER_RES, 0.58),
            (param::FILTER_DRIVE, 0.44),
            (param::DIST_MODE, DistMode::Soft as u8 as f32),
            (param::DIST_DRIVE, 0.32),
            (param::DIST_MIX, 0.30),
        ],
    },
    MatrixPreset {
        id: "tension-riser",
        name: "Tension Riser Sweep",
        category: MatrixPresetCategory::FxTexture,
        badge: "Riser",
        description: "Hold a key for an epic +12 st pitch lift, opening filter, noise & accelerating LFO",
        slots: &[
            m(ModSource::Env2, ModTarget::OscAPitch, 0.50),
            m(ModSource::Env2, ModTarget::FilterCutoff, 0.65),
            m(ModSource::Env2, ModTarget::Lfo1Rate, 0.52),
            m(ModSource::Env2, ModTarget::NoiseLevel, 0.42),
            m(ModSource::Env2, ModTarget::Distance, 0.35),
            m(ModSource::Lfo1, ModTarget::OscAWarp, 0.40),
            m(ModSource::Lfo1, ModTarget::Pan, 0.55),
        ],
        mod_shape: &[
            (param::ENV2_ATTACK, 0.85),
            (param::ENV2_DECAY, 0.50),
            (param::ENV2_SUSTAIN, 1.0),
            (param::ENV2_RELEASE, 0.35),
            (param::ENV1_ATTACK, 0.18),
            (param::ENV1_DECAY, 0.40),
            (param::ENV1_SUSTAIN, 0.95),
            (param::ENV1_RELEASE, 0.40),
            (param::LFO1_SHAPE, LfoShape::Sine as u8 as f32),
            (param::LFO1_SYNC, 0.0),
            (param::LFO1_RATE, 0.28),
            (param::TONE, 0.25),
            (param::FILTER_KIND, FilterKind::Bp12 as u8 as f32),
            (param::FILTER_RES, 0.54),
            (param::NOISE_LEVEL, 0.14),
            (param::CHORUS_MIX, 0.40),
        ],
    },
    MatrixPreset {
        id: "xy-space-morph",
        name: "XY Space Morph",
        category: MatrixPresetCategory::Expressive,
        badge: "Stage XY",
        description: "Maps Stage XY Macros (Distance, Tone, Shape, Motion) for real-time performance",
        slots: &[
            m(ModSource::Distance, ModTarget::NoiseLevel, 0.42),
            m(ModSource::Distance, ModTarget::ChorusMix, 0.50),
            m(ModSource::Distance, ModTarget::OscADetune, 0.30),
            m(ModSource::Tone, ModTarget::OscAWarp, 0.45),
            m(ModSource::Tone, ModTarget::FilterDrive, 0.22),
            m(ModSource::Shape, ModTarget::OscBPos, 0.45),
            m(ModSource::Lfo1, ModTarget::Pan, 0.35),
        ],
        mod_shape: &[
            (param::LFO1_SHAPE, LfoShape::Tri as u8 as f32),
            (param::LFO1_SYNC, 0.0),
            (param::LFO1_RATE, 0.22),
        ],
    },
    MatrixPreset {
        id: "expressive-touch",
        name: "Expressive Aftertouch",
        category: MatrixPresetCategory::Expressive,
        badge: "MPE / Vel",
        description: "Responsive Velocity timbre & drive, ModWheel scream/vibrato & organic Random stereo",
        slots: &[
            m(ModSource::Velocity, ModTarget::OscAPos, 0.50),
            m(ModSource::Velocity, ModTarget::FilterCutoff, 0.46),
            m(ModSource::Velocity, ModTarget::DistDrive, 0.26),
            m(ModSource::ModWheel, ModTarget::FilterRes, 0.32),
            m(ModSource::ModWheel, ModTarget::OscAWarp, 0.40),
            m(ModSource::ModWheel, ModTarget::Lfo1Rate, 0.30),
            m(ModSource::Keytrack, ModTarget::FilterCutoff, 0.28),
            m(ModSource::Lfo1, ModTarget::OscAPitch, 0.014),
            m(ModSource::Random, ModTarget::Pan, 0.28),
        ],
        mod_shape: &[
            (param::LFO1_SHAPE, LfoShape::Sine as u8 as f32),
            (param::LFO1_SYNC, 0.0),
            (param::LFO1_RATE, 0.58),
            (param::DIST_MODE, DistMode::Soft as u8 as f32),
            (param::DIST_MIX, 0.28),
        ],
    },
];

#[cfg(test)]
mod tests {
    use super::*;
    use elevate::devices::synth::{MATRIX_SLOTS, SynthParams};
    use std::collections::HashSet;

    #[test]
    fn matrix_presets_have_unique_ids_valid_slots_and_safe_shaping() {
        let mut seen = HashSet::new();
        for preset in MATRIX_PRESETS {
            assert!(seen.insert(preset.id), "duplicate id {}", preset.id);
            assert!(!preset.slots.is_empty());
            assert!(preset.slots.len() <= MATRIX_SLOTS);
            for slot in preset.slots {
                assert_ne!(slot.source, ModSource::None, "{}", preset.id);
                assert_ne!(slot.target, ModTarget::None, "{}", preset.id);
                assert!(
                    (-1.0..=1.0).contains(&slot.amount) && slot.amount.abs() >= 0.005,
                    "{}",
                    preset.id
                );
            }
            for &(pid, val) in preset.mod_shape {
                assert!(
                    !matches!(
                        pid,
                        param::OSC_A_TABLE | param::OSC_B_TABLE | param::ENGINE | param::GAIN
                    ),
                    "{} must preserve oscillator waveforms and gain",
                    preset.id
                );
                let mut params = SynthParams::init_clean();
                params.set_param(pid, val);
                let read = params.get_param(pid);
                assert!(read.is_finite(), "{}", preset.id);
            }
        }
    }
}
