use super::{
    PackageError,
    fields::{Fields, identifier},
};
use crate::actions::{ActionParameter, Argument, ParameterKind};
use mlua::Value;
use std::collections::HashSet;

pub(super) fn read(parent: &Fields<'_>) -> Result<Vec<ActionParameter<String>>, PackageError> {
    let Value::Table(table) = parent.get("parameters")? else {
        return Err(parent.error("parameters", "Expected a dense array"));
    };
    if table.metatable().is_some() {
        return Err(parent.error("parameters", "Metatables are not allowed"));
    }
    let mut count = 0;
    let mut last = 0;
    for pair in table.pairs::<Value, Value>() {
        let (key, _) = pair.map_err(|e| parent.error("parameters", e))?;
        let Value::Integer(index @ 1..=32) = key else {
            return Err(parent.error("parameters", "Use consecutive indices 1–32"));
        };
        last = last.max(index);
        count += 1;
    }
    if last != count {
        return Err(parent.error("parameters", "Array contains gaps"));
    }
    let mut parameters = Vec::with_capacity(count as usize);
    let mut keys = HashSet::new();
    for index in 1..=count {
        let prefix = format!("parameters[{index}]");
        let value = table
            .raw_get::<Value>(index)
            .map_err(|e| parent.error(&prefix, e))?;
        let Value::Table(table) = value else {
            return Err(parent.error(&prefix, "Expected a parameter descriptor"));
        };
        let fields = Fields {
            table,
            location: parent.location,
            prefix,
        };
        let parameter = read_parameter(&fields)?;
        if !keys.insert(parameter.key.clone()) {
            return Err(fields.error("key", "Duplicate key"));
        }
        parameters.push(parameter);
    }
    Ok(parameters)
}

fn read_parameter(fields: &Fields<'_>) -> Result<ActionParameter<String>, PackageError> {
    // Reject metatables before interpreting any parameter field.
    fields.check(&[
        "key",
        "label",
        "hint",
        "kind",
        "default",
        "min",
        "max",
        "step",
        "whole",
        "min_exclusive",
        "unit",
    ])?;
    let key = fields.text("key", 64, false)?;
    if !identifier(&key) {
        return Err(fields.error("key", "Use [a-z][a-z0-9_]*"));
    }
    let label = fields.text("label", 128, false)?;
    let hint = fields.text("hint", 256, true)?;
    let (kind, default) = match fields.text("kind", 16, false)?.as_str() {
        "number" => number(fields)?,
        kind @ ("text" | "bool") => {
            fields.check(&["key", "label", "hint", "kind", "default"])?;
            if kind == "text" {
                (ParameterKind::Text, fields.text("default", 1024, false)?)
            } else {
                (
                    ParameterKind::Bool,
                    fields.boolean("default", false)?.to_string(),
                )
            }
        }
        _ => return Err(fields.error("kind", "Unknown kind; use number, text, or bool")),
    };
    let parameter = ActionParameter {
        key,
        label,
        hint,
        kind,
        default,
        empty_value: None,
        argument: Argument::Positional,
    };
    // Value bounds and types share the native actions validator.
    parameter
        .parse(&parameter.default)
        .map_err(|e| fields.error("default", e))?;
    Ok(parameter)
}

fn number(fields: &Fields<'_>) -> Result<(ParameterKind<String>, String), PackageError> {
    let min = fields.number("min")?;
    let max = fields.number("max")?;
    let step = fields.number("step")?;
    let default = fields.number("default")?;
    let whole = fields.boolean("whole", true)?;
    let min_exclusive = fields.boolean("min_exclusive", true)?;
    let unit = fields.text("unit", 32, true)?;
    if min >= max {
        return Err(fields.error("max", "Must be greater than min"));
    }
    if step <= 0.0 {
        return Err(fields.error("step", "Must be greater than zero"));
    }
    if whole {
        for (key, value) in [
            ("min", min),
            ("max", max),
            ("step", step),
            ("default", default),
        ] {
            if value.fract() != 0.0 {
                return Err(fields.error(key, "Must be an integer when whole is true"));
            }
        }
    }
    Ok((
        ParameterKind::Number {
            min,
            max,
            step,
            whole,
            min_exclusive,
            unit,
        },
        default.to_string(),
    ))
}
