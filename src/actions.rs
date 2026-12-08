//! Headless argument contracts. The UI collects values; the command receives the same data.
use std::collections::BTreeMap;
mod audio;
mod command;
mod fx;
mod owned;
mod piano_roll;
mod vst;
pub use command::tokenize;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ParameterKind<S = &'static str> {
    Text,
    Number {
        unit: S,
        min: f64,
        min_exclusive: bool,
        max: f64,
        /// Editing increment; does not quantize the entered value.
        step: f64,
        whole: bool,
    },
    Bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Argument {
    Positional,
    Flag(&'static str),
    Switch { on: &'static str, off: &'static str },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ActionParameter<S = &'static str> {
    pub key: S,
    pub label: S,
    pub hint: S,
    pub kind: ParameterKind<S>,
    pub default: S,
    /// None requires a value; Some maps an empty field to the command value.
    pub empty_value: Option<S>,
    pub argument: Argument,
}

#[derive(Clone, Debug)]
pub enum ParameterValue {
    Text(String),
    Number(f64),
    Bool(bool),
    Empty,
}

pub type ParameterValues<K = &'static str> = BTreeMap<K, ParameterValue>;

#[derive(Clone, Debug)]
pub struct ActionSpec<S = &'static str, P = &'static [ActionParameter]> {
    pub command: S,
    pub description: S,
    pub parameters: P,
}

pub type OwnedActionSpec = ActionSpec<String, Vec<ActionParameter<String>>>;

impl<S: AsRef<str>> ActionParameter<S> {
    /// Shared validation for a typed control and a written argument.
    pub fn validate(&self, value: &ParameterValue) -> Result<ParameterValue, String> {
        let raw = match (&self.kind, value) {
            (_, ParameterValue::Empty) => String::new(),
            (ParameterKind::Text, ParameterValue::Text(text)) => text.clone(),
            (ParameterKind::Number { .. }, ParameterValue::Number(number)) => number.to_string(),
            (ParameterKind::Bool, ParameterValue::Bool(boolean)) => boolean.to_string(),
            _ => return Err(format!("{}: wrong value type", self.label.as_ref())),
        };
        self.parse(&raw)
    }

    pub fn parse(&self, input: &str) -> Result<ParameterValue, String> {
        let fail = |reason: &str| format!("{}: {reason}", self.label.as_ref());
        if input.trim().is_empty() {
            return if self.empty_value.is_some() {
                Ok(ParameterValue::Empty)
            } else {
                Err(fail("fill in this field"))
            };
        }
        match &self.kind {
            ParameterKind::Text => {
                if input.contains(['\n', '\r', '\0']) {
                    return Err(fail("use a single line of text"));
                }
                Ok(ParameterValue::Text(input.into()))
            }
            ParameterKind::Bool => match input {
                "true" => Ok(ParameterValue::Bool(true)),
                "false" => Ok(ParameterValue::Bool(false)),
                _ => Err(fail("choose Yes or No")),
            },
            ParameterKind::Number {
                unit,
                min,
                min_exclusive,
                max,
                whole,
                ..
            } => {
                let unit = unit.as_ref();
                let number: f64 = input
                    .trim()
                    .replace(',', ".")
                    .parse()
                    .map_err(|_| fail(&format!("enter a number in {unit}")))?;
                if !number.is_finite() {
                    return Err(fail("use a finite number"));
                }
                if number < *min || (*min_exclusive && number == *min) {
                    let relation = if *min_exclusive { ">" } else { "≥" };
                    return Err(fail(&format!("must be {relation} {min} {unit}")));
                }
                if number > *max {
                    return Err(fail(&format!("must be ≤ {max} {unit}")));
                }
                if *whole && number.fract() != 0.0 {
                    return Err(fail(&format!("use whole {unit} without fractions")));
                }
                Ok(ParameterValue::Number(number))
            }
        }
    }
}

impl<S: AsRef<str>, P: AsRef<[ActionParameter<S>]>> ActionSpec<S, P> {
    /// Also validates headless calls; consumers do not need to build GPUI controls.
    pub fn command_with<K: std::borrow::Borrow<str> + Ord>(
        &self,
        values: &ParameterValues<K>,
    ) -> Result<String, String> {
        let parameters = self.parameters.as_ref();
        if values
            .keys()
            .any(|key| !parameters.iter().any(|p| p.key.as_ref() == key.borrow()))
        {
            return Err("Unknown parameter for this action".into());
        }
        let mut command = self.command.as_ref().to_string();
        for parameter in parameters {
            let value = values
                .get(parameter.key.as_ref())
                .ok_or_else(|| format!("Missing {}", parameter.label.as_ref()))?;
            let checked = parameter.validate(value)?;
            if let Argument::Switch { on, off } = parameter.argument {
                let ParameterValue::Bool(enabled) = checked else {
                    return Err(format!("{}: expected a boolean", parameter.label.as_ref()));
                };
                command.push(' ');
                command.push_str(if enabled { on } else { off });
                continue;
            }
            let encoded = match checked {
                ParameterValue::Text(text) => quote(&text),
                ParameterValue::Empty => {
                    quote(parameter.empty_value.as_ref().map_or("", AsRef::as_ref))
                }
                ParameterValue::Number(number) => number.to_string(),
                ParameterValue::Bool(boolean) => boolean.to_string(),
            };
            command.push(' ');
            if let Argument::Flag(flag) = parameter.argument {
                command.push_str(flag);
                command.push(' ');
            }
            command.push_str(&encoded);
        }
        Ok(command)
    }
}

// Quoting for Hay's command tokenizer; never executed through a shell.
fn quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', "'\"'\"'"))
}

/// Registry shared by the catalog, buttons, and future headless consumers.
pub fn find(command: &str) -> Option<&'static ActionSpec> {
    match command {
        "instrument.vst3.load" => Some(&vst::LOAD),
        "fx.vst3.load" => Some(&vst::EFFECT),
        "fx.rename" => Some(&fx::RENAME),
        "fx.parameters" => Some(&fx::PARAMETERS),
        "export" => Some(&crate::export::action::SPEC),
        "file.import" => Some(&FILE_IMPORT),
        "audio.collect" => Some(&AUDIO_COLLECT),
        "midi.script" => Some(&MIDI_SCRIPT),
        "track.script" => Some(&TRACK_SCRIPT),
        "vst3.script" => Some(&VST3_SCRIPT),
        "midi.quantize" => Some(&crate::scripting::actions::QUANTIZE),
        "midi.humanize" => Some(&crate::scripting::actions::HUMANIZE),
        "midi.subdivide" => Some(&crate::scripting::actions::SUBDIVIDE),
        "midi.gate" => Some(&crate::scripting::actions::GATE),
        "midi.swing" => Some(&crate::scripting::actions::SWING),
        "midi.scale.clamp" => Some(&crate::scripting::actions::CLAMP_SCALE),
        "midi.release_velocity" => Some(&crate::scripting::actions::RELEASE_VELOCITY),
        "midi.pan" => Some(&crate::scripting::actions::PAN),
        "midi.probability" => Some(&crate::scripting::actions::PROBABILITY),
        "midi.velocity" => Some(&crate::scripting::actions::VELOCITY),
        "midi.random" => Some(&crate::scripting::actions::RANDOM),
        "tempo.set" => Some(&TEMPO_SET),
        "meter.set" => Some(&METER_SET),
        "time.insert" => Some(&TIME_INSERT),
        "track.height" => Some(&TRACK_HEIGHT),
        "track.rename" => Some(&TRACK_RENAME),
        "hilo.rule" => Some(&HILO_RULE),
        "utility.gain" => Some(&UTILITY_GAIN),
        _ => piano_roll::find(command).or_else(|| audio::find(command)),
    }
}

static TEMPO_SET: ActionSpec = ActionSpec {
    command: "tempo.set",
    description: "Constant project tempo in BPM.",
    parameters: &[ActionParameter {
        key: "bpm",
        label: "Tempo",
        hint: "Beats per minute (quarter notes)",
        kind: ParameterKind::Number {
            unit: "BPM",
            min: 1.0,
            min_exclusive: false,
            max: 1000.0,
            step: 1.0,
            whole: false,
        },
        default: "120",
        empty_value: None,
        argument: Argument::Positional,
    }],
};

static METER_SET: ActionSpec = ActionSpec {
    command: "meter.set",
    description: "Project time signature; internal positions are in quarter notes.",
    parameters: &[
        ActionParameter {
            key: "numerator",
            label: "Beats per bar",
            hint: "From 1 to 32",
            kind: ParameterKind::Number {
                unit: "beats",
                min: 1.0,
                min_exclusive: false,
                max: 32.0,
                step: 1.0,
                whole: true,
            },
            default: "4",
            empty_value: None,
            argument: Argument::Positional,
        },
        ActionParameter {
            key: "denominator",
            label: "Beat unit",
            hint: "1, 2, 4, 8, or 16",
            kind: ParameterKind::Number {
                unit: "denominator",
                min: 1.0,
                min_exclusive: false,
                max: 16.0,
                step: 1.0,
                whole: true,
            },
            default: "4",
            empty_value: None,
            argument: Argument::Positional,
        },
    ],
};

static MIDI_SCRIPT: ActionSpec = ActionSpec {
    command: "midi.script",
    description: "Run a Lua script on the notes of the active MIDI clip",
    parameters: &[ActionParameter {
        key: "path",
        label: "Lua file",
        hint: "Path to a .lua file (max 256 KiB)",
        kind: ParameterKind::Text,
        default: "",
        empty_value: None,
        argument: Argument::Positional,
    }],
};

static TRACK_SCRIPT: ActionSpec = ActionSpec {
    command: "track.script",
    description: "Run a Lua file that produces a validated track batch",
    parameters: &[ActionParameter {
        key: "path",
        label: "Track Lua file",
        hint: "Path to a .lua file (max 256 KiB)",
        kind: ParameterKind::Text,
        default: "",
        empty_value: None,
        argument: Argument::Positional,
    }],
};

static VST3_SCRIPT: ActionSpec = ActionSpec {
    command: "vst3.script",
    description: "Run a VST3 Lua action validated by track and FX IDs",
    parameters: &[ActionParameter {
        key: "path",
        label: "VST3 Lua file",
        hint: "Path to a .lua file (max 256 KiB)",
        kind: ParameterKind::Text,
        default: "",
        empty_value: None,
        argument: Argument::Positional,
    }],
};

static FILE_IMPORT: ActionSpec = ActionSpec {
    command: "file.import",
    description: "Insert audio or MIDI on the active track at the Arrangement cursor.",
    parameters: &[ActionParameter {
        key: "path",
        label: "File",
        hint: "Full path to a MIDI, WAV, FLAC, MP3, Ogg, AAC, or M4A file",
        kind: ParameterKind::Text,
        default: "",
        empty_value: None,
        argument: Argument::Positional,
    }],
};

static AUDIO_COLLECT: ActionSpec = ActionSpec {
    command: "audio.collect",
    description: "Copy Arrangement audio to a new folder with relative Loro metadata.",
    parameters: &[ActionParameter {
        key: "directory",
        label: "New folder",
        hint: "Path for the folder that will contain Audio/ and session.loro; must not already exist",
        kind: ParameterKind::Text,
        default: "",
        empty_value: None,
        argument: Argument::Positional,
    }],
};

static UTILITY_GAIN: ActionSpec = ActionSpec {
    command: "utility.gain",
    description: "Hay Utility gain on the audition output. 1× preserves the original level.",
    parameters: &[ActionParameter {
        key: "gain",
        label: "Gain",
        hint: "0× mutes · 1× original level · 2× double amplitude",
        kind: ParameterKind::Number {
            unit: "×",
            min: 0.0,
            min_exclusive: false,
            max: 2.0,
            step: 0.1,
            whole: false,
        },
        default: "1",
        empty_value: None,
        argument: Argument::Positional,
    }],
};

static TRACK_RENAME: ActionSpec = ActionSpec {
    command: "track.rename",
    description: "Name of the selected track or group.",
    parameters: &[ActionParameter {
        key: "name",
        label: "Name",
        hint: "A name to identify the track",
        kind: ParameterKind::Text,
        default: "Track",
        empty_value: None,
        argument: Argument::Positional,
    }],
};

static HILO_RULE: ActionSpec = ActionSpec {
    command: "hilo.rule",
    description: "Branch order for the Thread. Enter 1-based numbers separated by commas; auto restores the normal distribution.",
    parameters: &[ActionParameter {
        key: "steps",
        label: "Branch sequence",
        hint: "Example: 1,3,2 · auto to restore the normal distribution",
        kind: ParameterKind::Text,
        default: "auto",
        empty_value: Some("auto"),
        argument: Argument::Positional,
    }],
};

static TRACK_HEIGHT: ActionSpec = ActionSpec {
    command: "track.height",
    description: "Visual height of the selected tracks. Does not affect audio.",
    parameters: &[ActionParameter {
        key: "height",
        label: "Height",
        hint: "32–240 px · compact tracks show essential controls",
        kind: ParameterKind::Number {
            unit: "px",
            min: 32.0,
            min_exclusive: false,
            max: 240.0,
            step: 4.0,
            whole: false,
        },
        default: "76",
        empty_value: None,
        argument: Argument::Positional,
    }],
};

static TIME_INSERT: ActionSpec = ActionSpec {
    command: "time.insert",
    description: "Insert empty bars before the Arrangement cursor (shifts clips, automation, markers, and loop).",
    parameters: &[ActionParameter {
        key: "bars",
        label: "Bars before cursor",
        hint: "How many bars to add before the cursor (e.g. 4 for a 4-bar intro · decimals allowed)",
        kind: ParameterKind::Number {
            unit: "bars",
            min: 0.0,
            min_exclusive: true,
            max: 1024.0,
            step: 1.0,
            whole: false,
        },
        default: "4",
        empty_value: None,
        argument: Argument::Positional,
    }],
};
