//! Built-in studio factory presets per native Hay FX device and collapsed-strip primary knob lookup.
mod drive;
mod grain;
mod texture;

use crate::ui::DawApp;
use elevate::musical::{
    fx::{FxEdit, FxId},
    track::TrackId,
};

#[derive(Clone, Copy)]
pub(in crate::ui) struct FxDevicePreset {
    pub name: &'static str,
    pub params: &'static [(u32, f32)],
}

const REVERB_PRESETS: &[FxDevicePreset] = &[
    FxDevicePreset {
        name: "Vocal Plate",
        params: &[
            (0, 0.0),
            (1, 28.0),
            (2, 1.8),
            (3, 58.0),
            (4, 84.0),
            (5, 180.0),
            (6, 9500.0),
            (7, 32.0),
            (8, 24.0),
            (9, 0.0),
        ],
    },
    FxDevicePreset {
        name: "Drum Room",
        params: &[
            (0, 0.0),
            (1, 6.0),
            (2, 0.55),
            (3, 34.0),
            (4, 70.0),
            (5, 110.0),
            (6, 7200.0),
            (7, 58.0),
            (8, 18.0),
            (9, 0.0),
        ],
    },
    FxDevicePreset {
        name: "Huge Hall",
        params: &[
            (0, 0.0),
            (1, 42.0),
            (2, 6.5),
            (3, 92.0),
            (4, 90.0),
            (5, 140.0),
            (6, 12500.0),
            (7, 25.0),
            (8, 42.0),
            (9, 0.0),
        ],
    },
    FxDevicePreset {
        name: "Pad Freeze",
        params: &[
            (0, 1.0),
            (1, 15.0),
            (2, 12.0),
            (3, 95.0),
            (4, 92.0),
            (5, 160.0),
            (6, 8500.0),
            (7, 20.0),
            (8, 55.0),
            (9, 0.0),
        ],
    },
];

const ECHO_PRESETS: &[FxDevicePreset] = &[
    FxDevicePreset {
        name: "Dub Ping 1/8.",
        params: &[
            (0, 1.0),
            (9, 1.0),
            (10, 3.0),
            (11, 3.0),
            (3, 56.0),
            (4, 240.0),
            (5, 4200.0),
            (6, 28.0),
            (7, 18.0),
            (8, 32.0),
        ],
    },
    FxDevicePreset {
        name: "Slapback",
        params: &[
            (0, 0.0),
            (9, 0.0),
            (1, 92.0),
            (2, 108.0),
            (3, 14.0),
            (4, 160.0),
            (5, 5800.0),
            (6, 22.0),
            (7, 8.0),
            (8, 24.0),
        ],
    },
    FxDevicePreset {
        name: "Wide Tape 1/4",
        params: &[
            (0, 2.0),
            (9, 1.0),
            (10, 5.0),
            (11, 6.0),
            (3, 45.0),
            (4, 180.0),
            (5, 4800.0),
            (6, 35.0),
            (7, 34.0),
            (8, 28.0),
        ],
    },
    FxDevicePreset {
        name: "Throw 1/2",
        params: &[
            (0, 1.0),
            (9, 1.0),
            (10, 7.0),
            (11, 7.0),
            (3, 62.0),
            (4, 300.0),
            (5, 3600.0),
            (6, 24.0),
            (7, 15.0),
            (8, 38.0),
        ],
    },
];

const COMP_PRESETS: &[FxDevicePreset] = &[
    FxDevicePreset {
        name: "Drum Glue",
        params: &[
            (7, 3.0),
            (0, -16.0),
            (1, 4.0),
            (2, 28.0),
            (3, 95.0),
            (4, 4.0),
            (5, 2.5),
            (6, 100.0),
            (9, 90.0),
            (18, 18.0),
        ],
    },
    FxDevicePreset {
        name: "Vocal Opto",
        params: &[
            (7, 2.0),
            (0, -22.0),
            (1, 3.2),
            (2, 8.0),
            (3, 160.0),
            (4, 9.0),
            (5, 3.5),
            (6, 100.0),
            (9, 80.0),
            (18, 8.0),
        ],
    },
    FxDevicePreset {
        name: "NY Parallel",
        params: &[
            (7, 0.0),
            (0, -34.0),
            (1, 10.0),
            (2, 1.2),
            (3, 65.0),
            (4, 6.0),
            (5, 8.0),
            (6, 42.0),
            (9, 110.0),
            (18, 32.0),
        ],
    },
    FxDevicePreset {
        name: "Tight Bass",
        params: &[
            (7, 1.0),
            (0, -20.0),
            (1, 5.0),
            (2, 12.0),
            (3, 85.0),
            (4, 5.0),
            (5, 3.0),
            (6, 100.0),
            (9, 60.0),
            (18, 14.0),
        ],
    },
    FxDevicePreset {
        name: "Clean RMS",
        params: &[
            (7, 1.0),
            (0, -18.0),
            (1, 4.0),
            (2, 2.0),
            (3, 50.0),
            (4, 0.0),
            (5, 0.0),
            (6, 100.0),
            (8, 0.0),
            (9, 20.0),
            (10, 0.0),
            (11, 0.0),
            (12, 60.0),
            (13, 0.0),
            (14, 20000.0),
            (15, 0.0),
            (16, 100.0),
            (17, 0.0),
            (18, 0.0),
        ],
    },
    FxDevicePreset {
        name: "Bus Glue",
        params: &[
            (7, 4.),
            (0, -15.),
            (1, 2.),
            (2, 30.),
            (3, 150.),
            (4, 6.),
            (5, 0.),
            (6, 100.),
            (8, 0.),
            (9, 80.),
            (10, 0.),
            (11, 0.),
            (12, 4.),
            (13, 1.),
            (14, 20000.),
            (15, 0.),
            (16, 100.),
            (17, 1.),
            (18, 0.),
        ],
    },
];

const LIMITER_PRESETS: &[FxDevicePreset] = &[
    FxDevicePreset {
        name: "Stream -1 dB",
        params: &[(0, 2.5), (1, -1.0), (2, 120.0), (3, 1.0)],
    },
    FxDevicePreset {
        name: "Club -0.3 dB",
        params: &[(0, 5.0), (1, -0.3), (2, 65.0), (3, 0.0)],
    },
    FxDevicePreset {
        name: "Bus Catch",
        params: &[(0, 1.0), (1, -0.5), (2, 80.0), (3, 0.0)],
    },
];

const SATURATOR_PRESETS: &[FxDevicePreset] = &[
    FxDevicePreset {
        name: "Warm Tape",
        params: &[
            (5, 1.0),
            (6, 1.0),
            (0, 7.5),
            (1, 8.0),
            (2, -14.0),
            (3, -1.5),
            (4, 100.0),
        ],
    },
    FxDevicePreset {
        name: "808 Sub Drive",
        params: &[
            (5, 0.0),
            (6, 1.0),
            (0, 13.0),
            (1, 18.0),
            (2, -28.0),
            (3, -3.0),
            (4, 85.0),
        ],
    },
    FxDevicePreset {
        name: "Hard Clip",
        params: &[
            (5, 2.0),
            (6, 1.0),
            (0, 11.0),
            (1, 0.0),
            (2, 10.0),
            (3, -2.5),
            (4, 75.0),
        ],
    },
    FxDevicePreset {
        name: "Lo-Fi Crush",
        params: &[
            (5, 4.0),
            (6, 0.0),
            (0, 16.0),
            (1, 0.0),
            (2, -18.0),
            (3, -3.5),
            (4, 65.0),
        ],
    },
];

pub(in crate::ui) fn presets_for_device(desc_id: &str) -> &'static [FxDevicePreset] {
    match desc_id {
        "hay.fx.reverb" => REVERB_PRESETS,
        "hay.fx.echo" => ECHO_PRESETS,
        "hay.fx.compressor" => COMP_PRESETS,
        "hay.fx.limiter" => LIMITER_PRESETS,
        "hay.fx.lab_drive" => drive::PRESETS,
        "hay.fx.saturator" => SATURATOR_PRESETS,
        "hay.fx.ott" => texture::OTT_PRESETS,
        "hay.fx.transient" => texture::TRANSIENT_PRESETS,
        "hay.fx.modulation" => texture::MOD_PRESETS,
        "hay.fx.shaper" => texture::SHAPER_PRESETS,
        "hay.fx.disperser" => texture::DISPERSER_PRESETS,
        "hay.fx.grain_cloud" => grain::CLOUD,
        "hay.fx.grain_harmony" => grain::HARMONY,
        "hay.fx.grain_reverse" => grain::REVERSE,
        "hay.fx.erosion" => texture::EROSION_PRESETS,
        "hay.fx.multiband_filter" => texture::MULTIBAND_PRESETS,
        "hay.fx.utility_pro" => texture::UTILITY_PRESETS,
        "hay.fx.filter" => texture::FILTER_PRESETS,
        _ => &[],
    }
}

/// Primary Mix / Output parameter ID exposed on a collapsed FX strip.
pub(in crate::ui) fn primary_strip_control_id(desc_id: &str) -> Option<u32> {
    match desc_id {
        "hay.fx.reverb" | "hay.fx.echo" | "hay.fx.modulation" => Some(8),
        "hay.fx.compressor" => Some(6),
        "hay.fx.lab_drive" => Some(2),
        "hay.fx.saturator" | "hay.fx.disperser" | "hay.fx.erosion" => Some(4),
        "hay.fx.grain_cloud"
        | "hay.fx.grain_harmony"
        | "hay.fx.grain_reverse"
        | "hay.fx.transient" => Some(5),
        "hay.fx.shaper" => Some(7),
        "hay.fx.multiband_filter" => Some(15),
        "hay.fx.ott"
        | "hay.fx.limiter"
        | "hay.fx.utility_pro"
        | "hay.fx.double_volume"
        | "hay.fx.filter" => Some(0),
        _ => None,
    }
}

impl DawApp {
    pub(in crate::ui) fn apply_fx_device_preset(
        &mut self,
        track: TrackId,
        fx_id: FxId,
        preset: &FxDevicePreset,
    ) {
        let component = self.lua_components.instances.get(&fx_id).cloned();
        let running = self.transport_active() || self.is_any_recording();
        for &(param, value) in preset.params {
            // Keep the live delay plan and avoid applying only part of the preset.
            if component.as_ref().is_some_and(|fx| {
                (running || fx.descriptor().id == elevate::primitives::lab_drive::ID)
                    && fx.latency_control(param)
            }) {
                continue;
            }
            if let Err(err) = self.edit_fx(track, FxEdit::Parameter(fx_id, param, value)) {
                self.status_message = err;
                return;
            }
        }
        self.fx.active_device_preset.insert(fx_id, preset.name);
        self.status_message = format!("FX Preset · {}", preset.name);
    }
}
