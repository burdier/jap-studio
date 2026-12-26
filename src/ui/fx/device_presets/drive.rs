//! Always recall the entire patch, even after the user has moved a cable.
use super::FxDevicePreset;
const fn patch(global: [f32; 10], a: [f32; 5], b: [f32; 5], c: [f32; 5]) -> [(u32, f32); 31] {
    let [lo, hi, mix, out, feedback, route, order, input, punch, body] = global;
    let mut params = [(0, 0.); 31];
    let knobs = [lo, hi, mix, out, feedback, 0., route, order];
    let mut i = 0;
    while i < 8 {
        params[i] = (i as u32, knobs[i]);
        i += 1;
    }
    while i < 23 {
        params[i] = (i as u32, [a, b, c][(i - 8) / 5][(i - 8) % 5]);
        i += 1;
    }
    params[23] = (23, input);
    params[24] = (24, 1.);
    params[25] = (25, 0.);
    params[26] = (26, 0.);
    params[27] = (27, 0.);
    params[28] = (28, punch);
    params[29] = (29, 1.);
    params[30] = (30, body);
    params
}

// Split points, mix, trim, return, routing, order, input, attack protection, body.
// Each card specifies circuit, push, bias, level and control-voltage depth.
pub(super) const PRESETS: &[FxDevicePreset] = &[
    FxDevicePreset {
        name: "Studio",
        params: &patch(
            [180., 3200., 80., 0., 0., 0., 0., 0., 0., 65.],
            [1., 24., 0., 0., 0.],
            [2., 42., 8., 0., 25.],
            [3., 31., 0., 0., 0.],
        ),
    },
    FxDevicePreset {
        name: "Piano Silk",
        params: &patch(
            [220., 4100., 58., -3., 4., 0., 0., 2., 24., 80.],
            [4., 0., 0., 0., 0.],
            [2., 36., -14., 0.3, 12.],
            [0., 25., 4., 0., 0.],
        ),
    },
    FxDevicePreset {
        name: "Vocal Glow",
        params: &patch(
            [145., 5100., 65., -4., 9., 0., 2., 2.5, 15., 46.],
            [2., 52., 19., 0., 18.],
            [4., 0., 0., 0., 0.],
            [1., 20., -5., -1., -12.],
        ),
    },
    FxDevicePreset {
        name: "Drum Bite",
        params: &patch(
            [125., 2700., 72., -5.5, 13., 0., 0., 3., 65., 52.],
            [0., 31., -12., 0., 0.],
            [1., 64., -8., 0., 18.],
            [3., 56., 11., -1., 12.],
        ),
    },
    FxDevicePreset {
        name: "Bass Coat",
        params: &patch(
            [180., 1800., 82., -4., 6., 0., 0., 1., 18., 25.],
            [2., 37., 26., 0., 0.],
            [1., 52., 8., 0., 20.],
            [4., 0., 0., -1., 0.],
        ),
    },
    FxDevicePreset {
        name: "Hot Glass",
        params: &patch(
            [180., 3200., 56., -5.5, 11., 1., 1., 1.5, 10., 60.],
            [2., 55., -25., 0., 12.],
            [0., 32., 16., 0., 0.],
            [3., 43., 7., 0., 16.],
        ),
    },
    FxDevicePreset {
        name: "Dust Bus",
        params: &patch(
            [210., 2600., 72., -4., 17., 2., 0., 3., 44., 70.],
            [4., 0., 0., 0., 0.],
            [0., 69., 35., -1., 10.],
            [3., 73., -21., 0., 20.],
        ),
    },
    FxDevicePreset {
        name: "Crushed",
        params: &patch(
            [180., 3200., 50., -8., 22., 1., 4., 7., 0., 44.],
            [3., 82., 13., 0., 10.],
            [1., 57., -5., -1., 10.],
            [0., 65., 12., 0., 10.],
        ),
    },
    FxDevicePreset {
        name: "Felt Console",
        params: &patch(
            [195., 3850., 85., -4., 12., 1., 0., 1., 46., 86.],
            [2., 64., 20., 0., 10.],
            [0., 36., 5., 0., 0.],
            [3., 45., -10., 0., 8.],
        ),
    },
];

#[cfg(test)]
mod tests {
    use super::*;
    use elevate::{
        ParameterId, ProcessSpec,
        devices::{Device, audio_component::AudioComponentDevice},
        scripting::audio_components::parse,
    };
    use std::{collections::BTreeSet, sync::Arc};
    #[test]
    fn lab_drive_factory_patches_recall_all_knobs_and_render_distinct_audio() {
        let desc = Arc::new(
            parse(include_str!(
                "../../../../assets/scripts/components/audio/lab_drive.lua"
            ))
            .unwrap(),
        );
        let mut results = BTreeSet::new();
        let mut device =
            AudioComponentDevice::new(desc.clone(), ProcessSpec::new(48000.).unwrap()).unwrap();
        for preset in PRESETS {
            let mut ids = BTreeSet::new();
            for &(id, value) in preset.params {
                assert!(ids.insert(id));
                device.set_parameter(ParameterId(id), value).unwrap();
            }
            assert_eq!(ids.len(), desc.controls.len());
            device.reset();
            let mut audio: Vec<_> = (0..2400)
                .map(|i| [(i as f32 * 0.07).sin() * 0.25, 0.])
                .collect();
            device.process(&mut audio);
            assert!(audio.iter().all(|s| s[0].is_finite() && s[1] == 0.));
            assert!(results.insert(audio.iter().map(|s| s[0].to_bits()).collect::<Vec<_>>()));
        }
    }
}
