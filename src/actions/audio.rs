//! Audio device actions; contracts independent of CPAL and GPUI.
use super::{ActionParameter, ActionSpec, Argument, ParameterKind};
const fn text(label: &'static str, hint: &'static str) -> ActionParameter {
    ActionParameter {
        key: "device",
        label,
        hint,
        kind: ParameterKind::Text,
        default: "default",
        empty_value: None,
        argument: Argument::Positional,
    }
}
const fn number(
    label: &'static str,
    unit: &'static str,
    min: f64,
    max: f64,
    default: &'static str,
) -> ActionParameter {
    ActionParameter {
        key: "value",
        label,
        hint: unit,
        kind: ParameterKind::Number {
            unit,
            min,
            min_exclusive: false,
            max,
            step: 1.0,
            whole: true,
        },
        default,
        empty_value: None,
        argument: Argument::Positional,
    }
}
pub static SPECS: &[ActionSpec] = &[
    ActionSpec {
        command: "audio.output",
        description: "Select and save the shared output device. Stops playback when applied.",
        parameters: &[text(
            "Output interface",
            "Number from :list device, ID, exact name, or default",
        )],
    },
    ActionSpec {
        command: "audio.input",
        description: "Select an input device for the meter. Recording audio to tracks is not implemented yet.",
        parameters: &[text(
            "Input interface",
            "Number from :list device, ID, exact name, or default",
        )],
    },
    ActionSpec {
        command: "audio.driver",
        description: "Change the draft driver and query its devices. Use audio.apply to save.",
        parameters: &[text("Driver", "Name of an available backend or default")],
    },
    ActionSpec {
        command: "audio.rate",
        description: "Shared playback sample rate. Validated against the interface.",
        parameters: &[number("Sample rate", "Hz · 0 = Auto", 0., 384000., "0")],
    },
    ActionSpec {
        command: "audio.buffer",
        description: "Buffer size requested from the driver. Smaller values reduce latency and increase load; 0 uses Auto.",
        parameters: &[number("Buffer", "samples", 0., 8192., "0")],
    },
    ActionSpec {
        command: "audio.output.channel",
        description: "First physical channel of the stereo pair (1 selects 1/2, 3 selects 3/4).",
        parameters: &[number("First channel", "physical channel", 1., 255., "1")],
    },
    ActionSpec {
        command: "audio.input.channel",
        description: "Mono physical channel for the input meter.",
        parameters: &[number("Channel", "physical channel", 1., 255., "1")],
    },
];
pub fn find(command: &str) -> Option<&'static ActionSpec> {
    SPECS.iter().find(|s| s.command == command)
}
