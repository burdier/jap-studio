//! Factory presets for multiband, transient, modulation, rhythm, dispersion, texture, and utility FX.
use super::FxDevicePreset;

pub(super) const OTT_PRESETS: &[FxDevicePreset] = &[
    FxDevicePreset {
        name: "808 Light",
        params: &[
            (0, 25.0),
            (1, 100.0),
            (2, 0.0),
            (3, 0.0),
            (4, 0.0),
            (5, 0.0),
            (6, 0.0),
            (7, 100.0),
            (8, 40.0),
            (9, 0.0),
        ],
    },
    FxDevicePreset {
        name: "Air Sheen 25%",
        params: &[
            (0, 25.0),
            (1, 115.0),
            (4, 0.5),
            (5, 0.0),
            (6, 2.5),
            (7, 85.0),
            (8, 80.0),
        ],
    },
    FxDevicePreset {
        name: "Synth Lead 55%",
        params: &[
            (0, 55.0),
            (1, 90.0),
            (4, 1.5),
            (5, 1.0),
            (6, 3.0),
            (7, 100.0),
            (8, 100.0),
        ],
    },
    FxDevicePreset {
        name: "Bass Monster",
        params: &[
            (0, 68.0),
            (1, 75.0),
            (4, 3.5),
            (5, 1.5),
            (6, 2.0),
            (7, 100.0),
            (8, 100.0),
        ],
    },
];

pub(super) const TRANSIENT_PRESETS: &[FxDevicePreset] = &[
    FxDevicePreset {
        name: "Snare Crack",
        params: &[
            (0, 52.0),
            (1, -15.0),
            (2, 62.0),
            (3, 120.0),
            (6, 1.0),
            (5, 100.0),
        ],
    },
    FxDevicePreset {
        name: "Tight Kick",
        params: &[
            (0, 38.0),
            (1, -42.0),
            (2, 55.0),
            (3, 40.0),
            (6, 1.0),
            (5, 100.0),
        ],
    },
    FxDevicePreset {
        name: "Room Sustain",
        params: &[
            (0, -10.0),
            (1, 58.0),
            (2, 35.0),
            (3, 90.0),
            (6, 1.0),
            (5, 100.0),
        ],
    },
];

pub(super) const MOD_PRESETS: &[FxDevicePreset] = &[
    FxDevicePreset {
        name: "80s Chorus",
        params: &[
            (0, 0.0),
            (1, 0.0),
            (2, 0.65),
            (4, 62.0),
            (5, 18.0),
            (6, 140.0),
            (7, 35.0),
            (8, 48.0),
        ],
    },
    FxDevicePreset {
        name: "Jet Flanger",
        params: &[
            (0, 1.0),
            (1, 1.0),
            (3, 1.0),
            (4, 72.0),
            (5, 68.0),
            (6, 110.0),
            (7, 25.0),
            (8, 55.0),
        ],
    },
    FxDevicePreset {
        name: "Liquid Phaser",
        params: &[
            (0, 2.0),
            (1, 0.0),
            (2, 0.35),
            (4, 78.0),
            (5, 52.0),
            (6, 160.0),
            (7, 40.0),
            (8, 52.0),
        ],
    },
];

pub(super) const SHAPER_PRESETS: &[FxDevicePreset] = &[
    FxDevicePreset {
        name: "4x4 Pump",
        params: &[
            (0, 0.0),
            (1, 2.0),
            (2, 85.0),
            (3, 18.0),
            (4, 4.0),
            (6, 20.0),
            (7, 100.0),
        ],
    },
    FxDevicePreset {
        name: "Sub-Only Duck",
        params: &[
            (0, 1.0),
            (1, 2.0),
            (2, 92.0),
            (3, 10.0),
            (4, 3.0),
            (6, 160.0),
            (7, 100.0),
        ],
    },
    FxDevicePreset {
        name: "Trance 1/16",
        params: &[
            (0, 3.0),
            (1, 0.0),
            (2, 90.0),
            (3, 0.0),
            (4, 2.0),
            (6, 20.0),
            (7, 100.0),
        ],
    },
];

pub(super) const DISPERSER_PRESETS: &[FxDevicePreset] = &[
    FxDevicePreset {
        name: "Laser Kick",
        params: &[(0, 195.0), (1, 24.0), (2, 72.0), (3, 12.0), (4, 100.0)],
    },
    FxDevicePreset {
        name: "Sub Punch",
        params: &[(0, 115.0), (1, 14.0), (2, 55.0), (3, 0.0), (4, 100.0)],
    },
    FxDevicePreset {
        name: "Wide Zap",
        params: &[(0, 640.0), (1, 32.0), (2, 85.0), (3, 65.0), (4, 85.0)],
    },
];

pub(super) const EROSION_PRESETS: &[FxDevicePreset] = &[
    FxDevicePreset {
        name: "Vinyl Grit",
        params: &[(0, 2.0), (1, 2800.0), (2, 2.4), (3, 38.0), (4, 80.0)],
    },
    FxDevicePreset {
        name: "Crisp Hat Air",
        params: &[(0, 1.0), (1, 8200.0), (2, 1.8), (3, 28.0), (4, 75.0)],
    },
    FxDevicePreset {
        name: "FM Metallic",
        params: &[(0, 0.0), (1, 1650.0), (2, 0.7), (3, 52.0), (4, 85.0)],
    },
];

pub(super) const MULTIBAND_PRESETS: &[FxDevicePreset] = &[
    FxDevicePreset {
        name: "Warm Sub+Air",
        params: &[
            (0, 180.0),
            (1, 3200.0),
            (3, 0.0),
            (6, 3.0),
            (7, 0.0),
            (10, -1.5),
            (11, 0.0),
            (14, 2.5),
            (15, 100.0),
        ],
    },
    FxDevicePreset {
        name: "Radio Mid",
        params: &[
            (2, 2.0),
            (7, 3.0),
            (8, 1250.0),
            (9, 1.6),
            (10, 3.0),
            (15, 100.0),
        ],
    },
    FxDevicePreset {
        name: "Clean Reset",
        params: &[
            (2, 0.0),
            (3, 0.0),
            (6, 0.0),
            (7, 0.0),
            (10, 0.0),
            (11, 0.0),
            (14, 0.0),
            (15, 100.0),
        ],
    },
];

pub(super) const UTILITY_PRESETS: &[FxDevicePreset] = &[
    FxDevicePreset {
        name: "Club Sub Mono",
        params: &[(0, 0.0), (1, 115.0), (2, 1.0), (3, 125.0), (6, 1.0)],
    },
    FxDevicePreset {
        name: "Wide 145%",
        params: &[(0, 0.0), (1, 145.0), (2, 1.0), (3, 110.0), (6, 1.0)],
    },
    FxDevicePreset {
        name: "Mono Check",
        params: &[(0, 0.0), (1, 0.0), (2, 0.0), (4, 0.0)],
    },
];

pub(super) const FILTER_PRESETS: &[FxDevicePreset] = &[
    FxDevicePreset {
        name: "Warm LP",
        params: &[(2, 0.0), (0, 1200.0), (1, 1.15), (3, 0.0)],
    },
    FxDevicePreset {
        name: "Sub Cut 90Hz",
        params: &[(2, 1.0), (0, 90.0), (1, 0.75), (3, 0.0)],
    },
    FxDevicePreset {
        name: "Acid Res",
        params: &[(2, 0.0), (0, 680.0), (1, 5.2), (3, 0.0)],
    },
];
