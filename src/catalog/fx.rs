//! FX actions that edit labels without changing their bindings.
use super::{CatalogAction, CatalogEntry, EntryKind};

pub(super) const PANEL_LABEL: CatalogEntry = CatalogEntry {
    id: "action.fx.panel.label",
    kind: EntryKind::Action,
    name: "Hay Comp · Label…",
    summary: "Rename the selected knob in the Hay Comp panel editor",
    keywords: &["fx", "compressor", "layout"],
    action: CatalogAction::Invoke("fx.panel.label"),
};
pub(super) const RENAME: CatalogEntry = CatalogEntry {
    id: "action.fx.rename",
    kind: EntryKind::Action,
    name: "Rename FX…",
    summary: "Rename effect or container",
    keywords: &["fx", "plugin", "effect", "chain"],
    action: CatalogAction::Invoke("fx.rename"),
};
