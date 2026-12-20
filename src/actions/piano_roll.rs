//! Musical parameters shared by commands, the catalog, and the piano roll form.
use super::{ActionParameter, ActionSpec, Argument, ParameterKind};

const fn number(
    key: &'static str,
    label: &'static str,
    unit: &'static str,
    min: f64,
    max: f64,
    default: &'static str,
    whole: bool,
) -> ActionParameter {
    ActionParameter {
        key,
        label,
        hint: unit,
        kind: ParameterKind::Number {
            unit,
            min,
            min_exclusive: false,
            max,
            step: 1.0,
            whole,
        },
        default,
        empty_value: None,
        argument: Argument::Positional,
    }
}
const fn text(
    key: &'static str,
    label: &'static str,
    hint: &'static str,
    default: &'static str,
) -> ActionParameter {
    ActionParameter {
        key,
        label,
        hint,
        kind: ParameterKind::Text,
        default,
        empty_value: None,
        argument: Argument::Positional,
    }
}

pub static SPECS: &[ActionSpec] = &[
    ActionSpec {
        command: "midi.lane.select",
        description: "Select a lane by its stable name; does not modify musical content.",
        parameters: &[text(
            "lane",
            "Lane",
            "velocity, release_velocity, pan, probability, pitch, pressure, cc1, cc2, cc4, cc7, cc10, cc11, cc64, cc71, cc74",
            "velocity",
        )],
    },
    ActionSpec {
        command: "midi.cc",
        description: "Insert or update a MIDI controller at a musical position in the pattern (0-based).",
        parameters: &[
            number("controller", "CC controller", "CC", 0.0, 127.0, "1", true),
            number("value", "Value", "MIDI", 0.0, 127.0, "0", true),
            number(
                "beat",
                "Position",
                "beats from pattern start",
                0.0,
                131072.0,
                "0",
                false,
            ),
        ],
    },
    ActionSpec {
        command: "midi.pitch",
        description: "Channel pitch bend; 0 centers the pitch. Audible range depends on the instrument.",
        parameters: &[
            number(
                "value",
                "Pitch bend",
                "signed MIDI",
                -8192.0,
                8191.0,
                "0",
                true,
            ),
            number(
                "beat",
                "Position",
                "beats from pattern start",
                0.0,
                131072.0,
                "0",
                false,
            ),
        ],
    },
    ActionSpec {
        command: "midi.pressure",
        description: "Channel pressure; the instrument decides how to respond to aftertouch.",
        parameters: &[
            number("value", "Pressure", "MIDI", 0.0, 127.0, "0", true),
            number(
                "beat",
                "Position",
                "beats from pattern start",
                0.0,
                131072.0,
                "0",
                false,
            ),
        ],
    },
    ActionSpec {
        command: "midi.clip.global",
        description: "Blend the slow phrase contour with the original dynamics.",
        parameters: &[number(
            "amount",
            "Global phrasing",
            "%",
            0.0,
            100.0,
            "0",
            true,
        )],
    },
    ActionSpec {
        command: "midi.clip.balance",
        description: "Adjust melody against accompaniment on shared attacks.",
        parameters: &[number(
            "amount",
            "Voice balance",
            "%",
            0.0,
            100.0,
            "0",
            true,
        )],
    },
    ActionSpec {
        command: "midi.clip.local",
        description: "Blend local attack changes with the original phrasing.",
        parameters: &[number(
            "amount",
            "Local accents",
            "%",
            0.0,
            100.0,
            "0",
            true,
        )],
    },
    ActionSpec {
        command: "midi.clip.accent",
        description: "Blend chord accents with the original MIDI velocities. Zero bypasses the effect.",
        parameters: &[number("amount", "Chord accent", "%", 0.0, 100.0, "0", true)],
    },
    ActionSpec {
        command: "midi.clip.channel",
        description: "MIDI output channel for the clip (1–16). The sfizz sampler receives all channels on its single instance.",
        parameters: &[number(
            "channel",
            "MIDI channel",
            "channel",
            1.0,
            16.0,
            "1",
            true,
        )],
    },
    ActionSpec {
        command: "midi.clip.rename",
        description: "Name of the active MIDI clip.",
        parameters: &[text(
            "name",
            "Name",
            "Name shown in the Arrangement and piano roll",
            "MIDI Clip",
        )],
    },
    ActionSpec {
        command: "midi.clip.length",
        description: "Pattern length in project bars. Does not delete notes: rejects an end earlier than existing notes.",
        parameters: &[number("bars", "Length", "bars", 0.0625, 4096.0, "4", false)],
    },
    ActionSpec {
        command: "midi.draw.length",
        description: "Duration of new notes; independent of the grid.",
        parameters: &[number(
            "division",
            "Note value 1/",
            "musical denominator: 1, 2, 4, 8, 16, 32, 64, 128",
            1.0,
            128.0,
            "8",
            true,
        )],
    },
    ActionSpec {
        command: "midi.grid",
        description: "Snap and cursor resolution; does not modify existing notes.",
        parameters: &[number(
            "division",
            "Grid 1/",
            "musical denominator: 1, 2, 4, 8, 16, 32, 64, 128",
            1.0,
            128.0,
            "16",
            true,
        )],
    },
    ActionSpec {
        command: "midi.scale.root",
        description: "Root note for scale highlighting and note snapping.",
        parameters: &[text(
            "root",
            "Root",
            "C, C#, D, D#, E, F, F#, G, G#, A, A#, B (flats also accepted)",
            "C",
        )],
    },
    ActionSpec {
        command: "midi.scale.mode",
        description: "Scale for highlighting and note snapping.",
        parameters: &[text(
            "mode",
            "Scale",
            "major or minor (major or natural minor)",
            "minor",
        )],
    },
    ActionSpec {
        command: "midi.humanize.amount",
        description: "Amount used by the H button. Changing it does not transform notes until Humanize is run.",
        parameters: &[number(
            "amount",
            "Humanization",
            "%",
            0.0,
            100.0,
            "50",
            true,
        )],
    },
];

pub fn find(command: &str) -> Option<&'static ActionSpec> {
    SPECS.iter().find(|spec| spec.command == command)
}
