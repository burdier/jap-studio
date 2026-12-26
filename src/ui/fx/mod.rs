//! FX adapter for the shared TreeView; independent visual state per track.
pub(in crate::ui) mod analyzers;
mod audio;
pub(in crate::ui) mod backdrop;
pub(in crate::ui) mod clone;
mod commands;
pub(in crate::ui) mod comp_history;
pub(in crate::ui) mod device_presets;
mod drag;
mod edit;
mod host;
mod input;
mod levels;
pub(in crate::ui) mod library;
mod menu;
mod presentation;
mod presets;
mod thread;
mod view;
pub(in crate::ui) mod wires;
use super::components::tree::TreeStyle;
pub(in crate::ui) use drag::FxDrag;
use elevate::musical::{
    fx::{FxChain, FxEdit, FxId},
    model::InstrumentId,
    track::TrackId,
};
use gpui::{Context, EventEmitter, FocusHandle, Pixels, Point, UniformListScrollHandle};
pub(super) use host::FxDock;
use std::collections::{HashMap, HashSet};
pub(in crate::ui) use thread::ThreadDraft;

#[derive(Clone, Copy)]
pub(in crate::ui) struct FxTarget {
    pub track: TrackId,
    pub node: Option<FxId>,
}
#[derive(Clone)]
pub(super) enum FxEvent {
    Focused,
    Selection(FxTarget),
    Instrument(TrackId),
    Close,
    Add(FxTarget),
    Action(FxTarget, &'static str),
    Edit(TrackId, FxEdit),
    Menu(FxTarget, Point<Pixels>),
}
#[derive(Default)]
struct Presentation {
    selected: Option<FxId>,
    instrument_selected: bool,
    collapsed: HashSet<FxId>,
    root_closed: bool,
    scroll: UniformListScrollHandle,
}
#[derive(Clone)]
struct Row {
    id: Option<FxId>,
    depth: usize,
    name: String,
    container: bool,
    enabled: bool,
    parallel: bool,
    instrument: bool,
}
pub(super) struct FxTree {
    style: TreeStyle,
    pub focus: FocusHandle,
    pub track: Option<TrackId>,
    name: String,
    chain: FxChain,
    instrument: Option<InstrumentId>,
    instrument_name: String,
    views: HashMap<TrackId, Presentation>,
    rows: Vec<Row>,
    suspended: bool,
}
impl EventEmitter<FxEvent> for FxTree {}
impl FxTree {
    fn new(style: TreeStyle, cx: &mut Context<Self>) -> Self {
        Self {
            style,
            focus: cx.focus_handle(),
            track: None,
            name: String::new(),
            chain: FxChain::new(),
            instrument: None,
            instrument_name: String::new(),
            views: HashMap::new(),
            rows: Vec::new(),
            suspended: false,
        }
    }
}
