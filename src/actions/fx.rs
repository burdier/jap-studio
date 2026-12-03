//! FX parameters reused by forms and text invocations.
use super::{ActionParameter, ActionSpec, Argument, ParameterKind};
pub(super) static RENAME: ActionSpec = ActionSpec {
    command: "fx.rename",
    description: "Name of the selected effect or container.",
    parameters: &[ActionParameter {
        key: "name",
        label: "Name",
        hint: "Preserves the node's identity and position",
        kind: ParameterKind::Text,
        default: "FX",
        empty_value: None,
        argument: Argument::Positional,
    }],
};
pub(super) static PARAMETERS: ActionSpec = ActionSpec {
    command: "fx.parameters",
    description: "Parameters of this Hay Utility instance on the track.",
    parameters: &[ActionParameter {
        key: "gain",
        label: "Gain",
        hint: "0× mutes · 1× preserves level · 2× doubles amplitude",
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
