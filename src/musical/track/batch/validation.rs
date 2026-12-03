//! Batch references, text limits, and FX devices.
use super::{TrackBatchError, TrackRef};
use crate::{
    devices,
    musical::{
        fx::{FxEdit, FxKind, FxNode},
        track::{TrackDevice, TrackId, TrackSnapshotEntry},
    },
};
use std::collections::BTreeMap;

pub(super) fn error(code: &'static str, message: impl Into<String>) -> TrackBatchError {
    TrackBatchError {
        code,
        operation: None,
        action: None,
        message: message.into(),
    }
}

pub(super) fn reference(
    reference: &TrackRef,
    handles: &BTreeMap<String, TrackId>,
) -> Result<TrackId, TrackBatchError> {
    match reference {
        TrackRef::Id(id) => Ok(*id),
        TrackRef::Handle(handle) => handles.get(handle).copied().ok_or_else(|| {
            error(
                "referencia_invalida",
                format!("Unknown handle: {handle}"),
            )
        }),
    }
}

pub(super) fn index(entries: &[TrackSnapshotEntry], id: TrackId) -> Result<usize, TrackBatchError> {
    entries
        .iter()
        .position(|entry| entry.track.id == id)
        .ok_or_else(|| {
            error(
                "referencia_invalida",
                format!("Nonexistent track: {}", id.0),
            )
        })
}

pub(super) fn name(value: &str) -> Result<(), TrackBatchError> {
    if value.trim().is_empty() || value.len() > 128 || value.contains(['\n', '\r', '\0']) {
        Err(error(
            "operacion_invalida",
            "Name must be 1–128 bytes on a single line",
        ))
    } else {
        Ok(())
    }
}

pub(super) fn new_handle(
    handle: &str,
    handles: &BTreeMap<String, TrackId>,
) -> Result<(), TrackBatchError> {
    if handle.is_empty()
        || handle.len() > 64
        || !handle
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'_')
    {
        return Err(error(
            "operacion_invalida",
            "Invalid handle (1–64 ASCII alphanumeric characters or _)",
        ));
    }
    if handles.contains_key(handle) {
        return Err(error(
            "referencia_invalida",
            format!("Duplicate handle: {handle}"),
        ));
    }
    Ok(())
}

pub(super) fn validate_fx(
    edit: &FxEdit,
    entry: &TrackSnapshotEntry,
) -> Result<(), TrackBatchError> {
    if !utility_only(entry.track.chain.nodes()) {
        return Err(error(
            "recurso_no_disponible",
            "This chain requires an FX instance or tap; batch only supports Hay Utility",
        ));
    }
    match edit {
        FxEdit::Insert(node, _) => {
            name(&node.name)?;
            if node.children().is_some_and(|children| !children.is_empty()) {
                return Err(error(
                    "operacion_invalida",
                    "Insert empty FX containers and add their children afterward",
                ));
            }
            if let FxKind::Effect {
                plugin_id,
                parameters,
            } = &node.kind
            {
                let TrackDevice::Hay { catalog_id } = plugin_id else {
                    return Err(error(
                        "recurso_no_disponible",
                        "VST3 insertion requires preparing an instance in the host",
                    ));
                };
                if catalog_id != "hay.utility" {
                    return Err(error(
                        "recurso_no_disponible",
                        "Batch only supports Hay Utility",
                    ));
                }
                let descriptor = devices::find(catalog_id).ok_or_else(|| {
                    error(
                        "recurso_no_disponible",
                        format!("Hay device unavailable: {catalog_id}"),
                    )
                })?;
                for (&id, &value) in parameters {
                    let spec = descriptor
                        .parameters
                        .iter()
                        .find(|spec| spec.id.0 == id)
                        .ok_or_else(|| {
                            error(
                                "operacion_invalida",
                                format!("Unknown FX parameter: {id}"),
                            )
                        })?;
                    spec.validate(value)
                        .map_err(|e| error("operacion_invalida", e.to_string()))?;
                }
            }
        }
        FxEdit::Parameter(id, parameter, value) => {
            let node = entry
                .track
                .chain
                .find(*id)
                .ok_or_else(|| error("referencia_invalida", "Nonexistent FX"))?;
            let FxKind::Effect {
                plugin_id: TrackDevice::Hay { catalog_id },
                ..
            } = &node.kind
            else {
                return Err(error(
                    "recurso_no_disponible",
                    "Only Hay parameters can be edited via batch",
                ));
            };
            let descriptor = devices::find(catalog_id)
                .ok_or_else(|| error("recurso_no_disponible", "Hay device unavailable"))?;
            let spec = descriptor
                .parameters
                .iter()
                .find(|spec| spec.id.0 == *parameter)
                .ok_or_else(|| error("operacion_invalida", "Unknown FX parameter"))?;
            spec.validate(*value)
                .map_err(|e| error("operacion_invalida", e.to_string()))?;
        }
        FxEdit::Rename(_, value) => name(value)?,
        _ => {}
    }
    Ok(())
}

fn utility_only(nodes: &[FxNode]) -> bool {
    nodes.iter().all(|node| match &node.kind {
        FxKind::Effect {
            plugin_id: TrackDevice::Hay { catalog_id },
            ..
        } => catalog_id == "hay.utility",
        FxKind::Effect { .. } => false,
        FxKind::SerialChain { children } => utility_only(children),
        FxKind::Crossover { .. } => false,
        FxKind::ParallelChain { branches } => utility_only(branches),
    })
}

pub(super) fn validate_instruments(entries: &[TrackSnapshotEntry]) -> Result<(), TrackBatchError> {
    let mut assigned = std::collections::HashSet::new();
    for entry in entries {
        if let Some(instrument) = entry.track.instrument
            && !assigned.insert(instrument)
        {
            return Err(error(
                "estructura_invalida",
                "An instrument is assigned to more than one track",
            ));
        }
    }
    Ok(())
}
