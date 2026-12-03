use super::{ActionParameter, ActionSpec, Argument, ParameterKind};
pub(super) static LOAD: ActionSpec = ActionSpec {
    command: "instrument.vst3.load",
    description: "Load a VST3 instance on the selected track.",
    parameters: &[ActionParameter {
        key: "bundle",
        label: "VST3 Bundle",
        hint: "Linux .vst3 path; for Windows plugins, select the yabridge wrapper",
        kind: ParameterKind::Text,
        default: "",
        empty_value: None,
        argument: Argument::Positional,
    }],
};

pub(super) static EFFECT: ActionSpec = ActionSpec {
    command: "fx.vst3.load",
    description: "Insert a VST3 effect into the selected track's chain.",
    parameters: &[ActionParameter {
        key: "bundle",
        label: "VST3 Bundle",
        hint: "Linux .vst3 path or yabridge wrapper",
        kind: ParameterKind::Text,
        default: "",
        empty_value: None,
        argument: Argument::Positional,
    }],
};
