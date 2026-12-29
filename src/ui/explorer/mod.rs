//! Standalone view: headless model, async reads, and virtualized list.
mod action_view;
mod actions;
use crate::ui::scripting::MidiScope;
pub(super) use actions::Action as MidiAction;
use elevate::musical::clip::ClipId;
mod input;
mod inspector;
mod io;
mod presets;
mod preview;
mod preview_controls;
mod search;
mod view;

pub(super) use presets::PresetDrag;
pub(super) use view::ExplorerSampleDrag;

use super::components::tree::TreeStyle as ExplorerStyle;
use elevate::explorer::{Entry, LibraryTree};
use gpui::{Context, EventEmitter, FocusHandle, Task, UniformListScrollHandle};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum ExplorerFilter {
    #[default]
    All,
    Audio,
    Midi,
    Favorites,
    Presets,
}

pub(super) enum ExplorerEvent {
    MidiAction(MidiAction, ClipId, MidiScope, u64),
    InsertJourney(String, Option<ClipId>, MidiScope, u64),
    NewChop(std::path::PathBuf),
    ReloadTools,
    Insert(PathBuf),
    Preset(super::fx::library::Preset, bool),
    SendToDrums(PathBuf),
    PreviewPhrase(PathBuf, u8, i32),
    LoadRoot(PathBuf, u8, i32),
    AddToHilo(PathBuf, u8, i32),
    Detach,
    Maximize,
    Close,
    Focused,
}

pub(super) struct Explorer {
    pub(super) style: ExplorerStyle,
    pub(super) focus: FocusHandle,
    tree: LibraryTree,
    selected: Option<PathBuf>,
    search: search::Search,
    presets: presets::Bank,
    compact_bank: (bool, bool),
    midi_tab: bool,
    sound_group: &'static str,
    actions: actions::Actions,
    action_target: Option<ClipId>,
    action_scope: MidiScope,
    pub(super) target_name: String,
    pub(super) filter: ExplorerFilter,
    pub(super) favorites: HashSet<PathBuf>,
    favorites_config: Option<PathBuf>,
    favorites_save_task: Option<Task<()>>,
    favorites_revision: u64,
    favorites_saving: bool,
    preview: preview::Preview,
    pub(super) inspector_open: bool,
    pub(super) has_phrase: bool,
    pub(super) project_bpm: f64,
    scroll: UniformListScrollHandle,
    config: Option<PathBuf>,
    ready: bool,
    status: Option<String>,
    save_error: Option<String>,
    revision: u64,
    saving: bool,
    picking: bool,
    generation: u64,
    scans: HashMap<PathBuf, Task<()>>,
    restore_task: Option<Task<()>>,
    picker_task: Option<Task<()>>,
    save_task: Option<Task<()>>,
}

impl EventEmitter<ExplorerEvent> for Explorer {}

impl Explorer {
    pub(super) fn library_roots(&self) -> &[PathBuf] {
        self.tree.roots()
    }

    pub(super) fn new(style: ExplorerStyle, cx: &mut Context<Self>) -> Self {
        let mut this = Self {
            style,
            focus: cx.focus_handle(),
            tree: LibraryTree::default(),
            selected: None,
            search: search::Search::default(),
            presets: presets::Bank::default(),
            compact_bank: (false, false),
            midi_tab: false,
            sound_group: "",
            actions: Default::default(),
            action_target: None,
            action_scope: MidiScope::Empty,
            target_name: String::new(),
            filter: ExplorerFilter::All,
            favorites: HashSet::new(),
            favorites_config: dirs::config_dir().map(|path| path.join("hay-daw/favorites")),
            favorites_save_task: None,
            favorites_revision: 0,
            favorites_saving: false,
            preview: preview::Preview::default(),
            inspector_open: false,
            has_phrase: false,
            project_bpm: 120.0,
            scroll: UniformListScrollHandle::new(),
            config: dirs::config_dir().map(|path| path.join("hay-daw/libraries")),
            ready: false,
            status: None,
            save_error: None,
            revision: 0,
            saving: false,
            picking: false,
            generation: 0,
            scans: HashMap::new(),
            restore_task: None,
            picker_task: None,
            save_task: None,
        };
        this.restore(cx);
        this
    }

    pub(super) fn set_filter(&mut self, filter: ExplorerFilter, cx: &mut Context<Self>) {
        if self.filter == filter {
            return;
        }
        self.stop_preview();
        self.filter = filter;
        self.refresh_presets(cx);
        self.update_search(cx);
    }

    pub(super) fn is_favorite(&self, path: &Path) -> bool {
        self.favorites.contains(path)
    }

    pub(super) fn matches_filter(&self, entry: &Entry) -> bool {
        match self.filter {
            ExplorerFilter::All => true,
            ExplorerFilter::Presets => false,
            ExplorerFilter::Audio => matches!(
                entry.kind,
                elevate::explorer::EntryKind::Audio | elevate::explorer::EntryKind::Hydrogen
            ),
            ExplorerFilter::Midi => matches!(
                entry.kind,
                elevate::explorer::EntryKind::Midi | elevate::explorer::EntryKind::LilyPond
            ),
            ExplorerFilter::Favorites => self.favorites.contains(&entry.path),
        }
    }

    pub(super) fn selected_file(&self) -> Option<PathBuf> {
        if self.filter == ExplorerFilter::Presets {
            return None;
        }
        self.visible_rows()
            .iter()
            .find(|row| {
                Some(&row.entry.path) == self.selected.as_ref() && row.entry.kind.importable()
            })
            .map(|row| row.entry.path.clone())
    }
}
