//! Optional v1 shortcuts. Only validated, owned metadata leaves the Lua VM.
use super::{
    PackageError,
    fields::{Fields, identifier},
};
use crate::{actions::ActionParameter, scripting::arrays};
use mlua::{Table, Value};
use std::collections::{BTreeMap, HashSet};

const MAX_PRESETS: usize = 128;
const MAX_LANGUAGES: usize = 16;
const MAX_METADATA_BYTES: usize = 256 * 1024;

/// A shortcut to the package's existing run function. Arguments are positional
/// values for Package::invoke, not command-line fragments or Lua expressions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToolPreset {
    pub id: String,
    pub group: String,
    pub name: String,
    pub description: String,
    pub arguments: Vec<String>,
    /// Two-letter language code to localized (name, description).
    pub translations: BTreeMap<String, (String, String)>,
}

pub(super) fn read(
    parent: &Fields<'_>,
    parameters: &[ActionParameter<String>],
) -> Result<Vec<ToolPreset>, PackageError> {
    let value = parent.get("presets")?;
    if value == Value::Nil {
        return Ok(Vec::new());
    }
    let (table, count) = array(parent, "presets", value, MAX_PRESETS)?;
    let mut presets = Vec::with_capacity(count);
    let mut ids = HashSet::with_capacity(count);
    let mut bytes = 0;
    for index in 1..=count {
        let prefix = format!("presets[{index}]");
        let value = table
            .raw_get::<Value>(index)
            .map_err(|e| parent.error(&prefix, e))?;
        let fields = Fields {
            table: plain_table(parent, &prefix, value)?,
            location: parent.location,
            prefix,
        };
        fields.check(&[
            "id",
            "group",
            "name",
            "description",
            "arguments",
            "translations",
        ])?;
        let id = fields.text("id", 64, false)?;
        if !identifier(&id) {
            return Err(fields.error("id", "Use [a-z][a-z0-9_]*"));
        }
        if !ids.insert(id.clone()) {
            return Err(fields.error("id", "Duplicate preset ID"));
        }
        let group = fields.text("group", 16, false)?;
        if !matches!(group.as_str(), "harmony" | "rhythm" | "expression") {
            return Err(fields.error("group", "Use harmony, rhythm, or expression"));
        }
        let preset = ToolPreset {
            id,
            group,
            name: fields.text("name", 128, false)?,
            description: fields.text("description", 512, false)?,
            arguments: arguments(&fields, parameters)?,
            translations: translations(&fields)?,
        };
        // Lua may alias one long string/table many times. Bound the cost of the
        // Rust copies independently of the VM's allocation and source limits.
        bytes += preset.id.len()
            + preset.group.len()
            + preset.name.len()
            + preset.description.len()
            + preset.arguments.iter().map(String::len).sum::<usize>()
            + preset
                .translations
                .iter()
                .map(|(lang, (name, desc))| lang.len() + name.len() + desc.len())
                .sum::<usize>();
        if bytes > MAX_METADATA_BYTES {
            return Err(parent.error("presets", "Preset metadata exceeds 256 KiB"));
        }
        presets.push(preset);
    }
    Ok(presets)
}

fn arguments(
    fields: &Fields<'_>,
    parameters: &[ActionParameter<String>],
) -> Result<Vec<String>, PackageError> {
    let (table, count) = array(
        fields,
        "arguments",
        fields.get("arguments")?,
        parameters.len(),
    )?;
    if count != parameters.len() {
        return Err(fields.error("arguments", "Expected one value per parameter"));
    }
    let mut arguments = Vec::with_capacity(count);
    for (index, parameter) in parameters.iter().enumerate() {
        let raw = item_text(fields, "arguments", &table, index + 1, 1024)?;
        parameter
            .parse(&raw)
            .map_err(|e| fields.error(&format!("arguments[{}]", index + 1), e))?;
        arguments.push(raw);
    }
    Ok(arguments)
}

fn translations(fields: &Fields<'_>) -> Result<BTreeMap<String, (String, String)>, PackageError> {
    let mut translations = BTreeMap::new();
    let value = fields.get("translations")?;
    if value == Value::Nil {
        return Ok(translations);
    }
    let table = plain_table(fields, "translations", value)?;
    for pair in table.pairs::<Value, Value>() {
        if translations.len() >= MAX_LANGUAGES {
            return Err(fields.error("translations", "At most 16 languages per preset"));
        }
        let (language, value) = pair.map_err(|e| fields.error("translations", e))?;
        let lang = fields.text_value("translations", language, 2, false)?;
        if lang.len() != 2 || !lang.bytes().all(|c| c.is_ascii_lowercase()) {
            return Err(fields.error(
                "translations",
                "Expected a two-letter lowercase language code",
            ));
        }
        let key = format!("translations.{lang}");
        let (pair, count) = array(fields, &key, value, 2)?;
        if count != 2 {
            return Err(fields.error(&key, "Expected a name and a description"));
        }
        let name = item_text(fields, &key, &pair, 1, 128)?;
        let description = item_text(fields, &key, &pair, 2, 512)?;
        translations.insert(lang, (name, description));
    }
    Ok(translations)
}

fn item_text(
    fields: &Fields<'_>,
    key: &str,
    table: &Table,
    index: usize,
    max: usize,
) -> Result<String, PackageError> {
    let item = format!("{key}[{index}]");
    let value = table
        .raw_get::<Value>(index)
        .map_err(|e| fields.error(&item, e))?;
    fields.text_value(&item, value, max, false)
}

fn plain_table(fields: &Fields<'_>, key: &str, value: Value) -> Result<Table, PackageError> {
    let Value::Table(table) = value else {
        return Err(fields.error(key, "Expected a table"));
    };
    if table.metatable().is_some() {
        return Err(fields.error(key, "Metatables are not allowed"));
    }
    Ok(table)
}

fn array(
    fields: &Fields<'_>,
    key: &str,
    value: Value,
    max: usize,
) -> Result<(Table, usize), PackageError> {
    let table = plain_table(fields, key, value)?;
    let count = arrays::length(&table, max).map_err(|e| fields.error(key, e))?;
    Ok((table, count))
}
