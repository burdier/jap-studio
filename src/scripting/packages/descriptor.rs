use super::{
    PackageDescriptor, PackageError,
    fields::{Fields, Location, identifier},
    parameters, presets,
};
use crate::scripting::sandbox;
use mlua::{Function, Lua, Value, chunk::ChunkMode};
use std::path::Path;

pub(super) fn read(
    source: &str,
    path: &Path,
    bundled: bool,
) -> Result<PackageDescriptor, PackageError> {
    let lua = sandbox::new().map_err(|e| PackageError::load(path, e))?;
    evaluate(&lua, source, path, bundled).map(|(descriptor, _)| descriptor)
}

/// Same evaluation and parsing when registering and running; the caller retains the VM
/// so evaluation and run share a single budget.
pub(super) fn evaluate(
    lua: &Lua,
    source: &str,
    path: &Path,
    bundled: bool,
) -> Result<(PackageDescriptor, Function), PackageError> {
    let value: Value = lua
        .load(source)
        .set_name(path.to_string_lossy())
        .set_mode(ChunkMode::Text)
        .eval()
        .map_err(|e| PackageError::load(path, e))?;
    let mut location = Location { path, id: None };
    let Value::Table(table) = value else {
        return Err(location.error("descriptor", "Package must return a table"));
    };
    if let Ok(Value::String(id)) = table.raw_get::<Value>("id") {
        location.id = id.to_str().ok().map(|s| s.to_string());
    }
    let fields = Fields {
        table,
        location: &location,
        prefix: String::new(),
    };
    fields.check(&[
        "api_version",
        "id",
        "name",
        "description",
        "parameters",
        "presets",
        "run",
    ])?;
    let version = fields.number("api_version")?;
    if version != 1.0 {
        return Err(fields.error("api_version", "Only API version 1 is supported"));
    }
    let id = fields.text("id", 64, false)?;
    if id.len() < 3 || !id.contains('.') || !id.split('.').all(identifier) {
        return Err(fields.error(
            "id",
            "Use at least two dot-separated [a-z][a-z0-9_]* segments",
        ));
    }
    if !bundled && id.starts_with("hay.") {
        return Err(fields.error("id", "The hay.* prefix is reserved for bundled packages"));
    }
    let name = fields.text("name", 128, false)?;
    let description = fields.text("description", 512, false)?;
    let Value::Function(run) = fields.get("run")? else {
        return Err(fields.error("run", "Expected a Lua function"));
    };
    if run.info().what != "Lua" {
        return Err(fields.error("run", "Expected a Lua function"));
    }
    let parameters = parameters::read(&fields)?;
    let presets = presets::read(&fields, &parameters)?;
    Ok((
        PackageDescriptor {
            api_version: 1,
            id,
            name,
            description,
            parameters,
            presets,
        },
        run,
    ))
}
