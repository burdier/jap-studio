//! State for the Ableton Live 12-style instrument, audio FX, plugin, and action browser.
//! The UI renders results; the catalog and actions remain decoupled from GPUI views.
use super::DawApp;
use elevate::catalog::{self, EntryKind};
use gpui::UniformListScrollHandle;
use std::{collections::HashSet, path::PathBuf};

mod activate;
pub(in crate::ui) mod catalog_defaults;
mod counts;
mod entry;
mod plugins;
mod tags;
mod tools;
pub(in crate::ui) use entry::PaletteEntry;
pub(in crate::ui) use tags::{BrowserTag, entry_vendor_and_format};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::ui) enum PaletteCategory {
    Favorites,
    Recent,
    Devices,
    Hey,
    Instrument,
    Component,
    Primitive,
    Action,
    All,
}

impl PaletteCategory {
    pub fn matches(self, entry: &PaletteEntry, is_fav: bool, is_recent: bool) -> bool {
        match self {
            Self::All => true,
            Self::Favorites => is_fav,
            Self::Recent => is_recent,
            Self::Devices => {
                matches!(entry.kind, EntryKind::Instrument | EntryKind::Component)
                    || entry.is_fx_action()
            }
            Self::Hey => {
                entry.plugin.is_none()
                    && !entry.is_tool
                    && (entry.id == "instrument.piano"
                        || entry.id == "instrument.coopiano"
                        || entry.id == "instrument.chop"
                        || entry.id == "instrument.sampler"
                        || entry.id == "instrument.synth"
                        || entry.id == "instrument.guitar"
                        || entry.id == "instrument.choir"
                        || entry.id == "instrument.lab440"
                        || entry.id.starts_with("hay.")
                        || entry.id.starts_with("hey.")
                        || entry
                            .component_id
                            .as_deref()
                            .is_some_and(|cid| cid.starts_with("hay.") || cid.starts_with("hey.")))
            }
            Self::Instrument => entry.kind == EntryKind::Instrument,
            Self::Component => entry.kind == EntryKind::Component || entry.is_fx_action(),
            Self::Primitive => entry.kind == EntryKind::Primitive,
            Self::Action => entry.kind == EntryKind::Action,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::ui) enum PalettePanel {
    Categories,
    Filters,
    Details,
}

pub(super) struct Palette {
    open: bool,
    pub(super) panel: Option<PalettePanel>,
    target_track: Option<usize>,
    pub(super) fx_target: Option<super::fx::FxTarget>,
    category: PaletteCategory,
    active_tags: HashSet<BrowserTag>,
    query: String,
    selected: usize,
    results: Vec<PaletteEntry>,
    counts: std::cell::OnceCell<counts::Counts>,
    plugins: Vec<catalog::plugins::InstalledInstrument>,
    tools: Vec<catalog::tools::ToolCatalogEntry>,
    components: Vec<(String, String, String)>,
    favorites: HashSet<String>,
    recents: Vec<String>,
    state_file: Option<PathBuf>,
    pub(in crate::ui) scroll: UniformListScrollHandle,
    pub(in crate::ui) search_input: Option<gpui::Entity<gpui::component::input::InputState>>,
    pub(in crate::ui) search_sub: Option<gpui::Subscription>,
    pub(in crate::ui) focus_requested: bool,
    scan_needed: bool,
    scan_task: Option<gpui::Task<()>>,
}

impl Palette {
    pub const CATEGORIES: [PaletteCategory; 9] = [
        PaletteCategory::Devices,
        PaletteCategory::Instrument,
        PaletteCategory::Component,
        PaletteCategory::Hey,
        PaletteCategory::Favorites,
        PaletteCategory::Recent,
        PaletteCategory::All,
        PaletteCategory::Primitive,
        PaletteCategory::Action,
    ];

    pub fn new() -> Self {
        let state_file = if cfg!(test) {
            None
        } else {
            tags::default_state_file()
        };
        let (favorites, recents) = state_file
            .as_deref()
            .map(tags::load_browser_state)
            .unwrap_or_default();
        let mut palette = Self {
            open: false,
            panel: None,
            target_track: None,
            fx_target: None,
            category: PaletteCategory::All,
            active_tags: HashSet::new(),
            query: String::new(),
            selected: 0,
            results: Vec::new(),
            counts: Default::default(),
            plugins: Vec::new(),
            tools: Vec::new(),
            components: catalog_defaults::default_components(),
            favorites,
            recents,
            state_file,
            scroll: UniformListScrollHandle::new(),
            search_input: None,
            search_sub: None,
            focus_requested: false,
            scan_needed: false,
            scan_task: None,
        };
        palette.refresh();
        palette
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn is_scanning(&self) -> bool {
        self.scan_task.is_some()
    }

    pub fn request_plugin_rescan(&mut self) {
        self.scan_needed = true;
    }

    pub fn target_track(&self) -> Option<usize> {
        self.target_track
    }

    pub fn category(&self) -> PaletteCategory {
        self.category
    }

    pub fn toggle_panel(&mut self, panel: PalettePanel) {
        self.panel = (self.panel != Some(panel)).then_some(panel);
        self.focus_requested = true;
        self.select_and_scroll(self.selected);
    }

    pub fn dismiss_panel_or_close(&mut self) {
        if self.panel.take().is_some() {
            self.focus_requested = true;
        } else {
            self.close();
        }
    }

    pub fn set_category(&mut self, category: PaletteCategory) {
        if self.panel == Some(PalettePanel::Categories) {
            self.panel = None;
        }
        self.focus_requested = true;
        self.category = category;
        self.refresh();
    }

    pub fn cycle_category(&mut self) {
        let idx = Self::CATEGORIES
            .iter()
            .position(|c| *c == self.category)
            .unwrap_or(0);
        self.set_category(Self::CATEGORIES[(idx + 1) % Self::CATEGORIES.len()]);
    }

    pub fn cycle_category_backward(&mut self) {
        let idx = Self::CATEGORIES
            .iter()
            .position(|c| *c == self.category)
            .unwrap_or(0);
        self.set_category(
            Self::CATEGORIES[(idx + Self::CATEGORIES.len() - 1) % Self::CATEGORIES.len()],
        );
    }

    pub fn active_tags(&self) -> &HashSet<BrowserTag> {
        &self.active_tags
    }

    pub fn toggle_tag(&mut self, tag: BrowserTag) {
        self.focus_requested = true;
        if !self.active_tags.remove(&tag) {
            self.active_tags.insert(tag);
        }
        self.refresh();
    }

    pub fn clear_filters(&mut self) {
        self.focus_requested = true;
        self.query.clear();
        self.active_tags.clear();
        self.refresh();
    }

    pub fn is_favorite(&self, id: &str) -> bool {
        self.favorites.contains(id)
    }

    pub fn toggle_favorite(&mut self, id: &str) -> bool {
        self.counts.take();
        let now_fav = if self.favorites.remove(id) {
            false
        } else {
            self.favorites.insert(id.to_string());
            true
        };
        if let Some(file) = &self.state_file {
            tags::save_browser_state(file, &self.favorites, &self.recents);
        }
        if self.category == PaletteCategory::Favorites {
            self.refresh();
        }
        now_fav
    }

    pub fn record_recent(&mut self, id: &str) {
        self.counts.take();
        tags::push_recent(&mut self.recents, id);
        if let Some(file) = &self.state_file {
            tags::save_browser_state(file, &self.favorites, &self.recents);
        }
    }

    pub fn query(&self) -> &str {
        &self.query
    }

    pub fn set_query(&mut self, value: &str) {
        if self.query != value {
            self.query.clear();
            self.query.push_str(value);
            self.refresh();
        }
    }

    pub fn selected_entry(&self) -> Option<PaletteEntry> {
        self.results.get(self.selected).cloned()
    }

    pub fn toggle_favorite_selected(&mut self) {
        self.toggle_selected_favorite();
    }

    pub fn results(&self) -> &[PaletteEntry] {
        &self.results
    }

    pub fn selected(&self) -> usize {
        self.selected
    }

    pub fn select(&mut self, index: usize) {
        if index < self.results.len() {
            self.selected = index;
        }
    }

    pub fn select_and_scroll(&mut self, index: usize) {
        if index < self.results.len() {
            self.selected = index;
            self.scroll
                .scroll_to_item(index, gpui::ScrollStrategy::Nearest);
        }
    }

    pub fn step_selection(&mut self, delta: isize) {
        let len = self.results.len();
        if len == 0 {
            return;
        }
        let next = if delta == 1 && self.selected + 1 == len {
            0
        } else if delta == -1 && self.selected == 0 {
            len - 1
        } else if delta >= 0 {
            (self.selected + delta as usize).min(len - 1)
        } else {
            self.selected.saturating_sub((-delta) as usize)
        };
        self.select_and_scroll(next);
    }

    pub fn open_for_track(&mut self, track: usize) {
        self.open = true;
        self.panel = None;
        self.focus_requested = true;
        self.scan_needed = true;
        self.target_track = Some(track);
        self.fx_target = None;
        self.category = PaletteCategory::All;
        self.active_tags.clear();
        self.query.clear();
        self.refresh();
    }

    pub fn close(&mut self) {
        self.open = false;
        self.panel = None;
        self.focus_requested = false;
        self.target_track = None;
        self.fx_target = None;
        self.category = PaletteCategory::All;
        self.active_tags.clear();
        self.query.clear();
        self.selected = 0;
    }

    /// Returns the chosen entry when Enter is pressed. The caller decides how to act on it.
    #[cfg(test)]
    pub fn handle_key(&mut self, key: &str, text: bool) -> Option<PaletteEntry> {
        self.handle_key_input(key, text, false, false)
    }

    pub fn handle_key_input(
        &mut self,
        key: &str,
        text: bool,
        ctrl: bool,
        shift: bool,
    ) -> Option<PaletteEntry> {
        match key {
            "tab" if shift => self.cycle_category_backward(),
            "tab" => self.cycle_category(),
            "backtab" => self.cycle_category_backward(),
            "up" => self.step_selection(-1),
            "down" => self.step_selection(1),
            "pageup" => self.step_selection(-8),
            "pagedown" => self.step_selection(8),
            "home" => self.select_and_scroll(0),
            "end" => self.select_and_scroll(self.results.len().saturating_sub(1)),
            "enter" => return self.results.get(self.selected).cloned(),
            "d" | "D" if ctrl => self.toggle_selected_favorite(),
            "*" if text => self.toggle_selected_favorite(),
            "u" | "U" if ctrl => self.clear_filters(),
            "backspace" if ctrl => {
                pop_query_word(&mut self.query);
                self.refresh();
            }
            "backspace" if self.query.pop().is_some() => self.refresh(),
            "space" if text && !ctrl => {
                self.query.push(' ');
                self.refresh();
            }
            _ if text
                && !ctrl
                && key.chars().count() == 1
                && !key.chars().any(char::is_control) =>
            {
                self.query.push_str(key);
                self.refresh();
            }
            _ => {}
        }
        None
    }

    pub fn append_query_text(&mut self, text: &str) {
        let sanitized: String = text.chars().filter(|c| !c.is_control()).collect();
        if !sanitized.is_empty() {
            self.query.push_str(&sanitized);
            self.refresh();
        }
    }

    fn toggle_selected_favorite(&mut self) {
        if let Some(id) = self.results.get(self.selected).map(|e| e.id.clone()) {
            self.toggle_favorite(&id);
        }
    }

    fn matches_tags(&self, entry: &PaletteEntry) -> bool {
        if self.active_tags.is_empty() {
            return true;
        }
        let tags = entry.tags();
        self.active_tags.iter().all(|tag| tags.contains(tag))
    }

    fn all_entries(&self) -> Vec<PaletteEntry> {
        catalog::entries()
            .iter()
            .map(PaletteEntry::from)
            .chain(self.plugins.iter().map(PaletteEntry::from))
            .chain(self.tools.iter().map(PaletteEntry::from))
            .chain(self.components.iter().map(|(id, name, desc)| {
                PaletteEntry::component(id.clone(), name.clone(), desc.clone())
            }))
            .collect()
    }

    fn refresh(&mut self) {
        self.counts.take();
        if self.category == PaletteCategory::All
            && self.query.is_empty()
            && self.active_tags.is_empty()
        {
            self.results = self.all_entries();
            self.selected = 0;
            self.scroll.scroll_to_item(0, gpui::ScrollStrategy::Top);
            return;
        }
        let mut ranked: Vec<_> = self
            .all_entries()
            .into_iter()
            .filter_map(|entry| {
                let is_fav = self.favorites.contains(&entry.id);
                let recent_pos = self.recents.iter().position(|id| id == &entry.id);
                if !self.category.matches(&entry, is_fav, recent_pos.is_some())
                    || !self.matches_tags(&entry)
                {
                    return None;
                }
                let (score, kind_rank) = tags::entry_match_score(&entry, &self.query)?;
                Some((
                    score,
                    is_fav,
                    kind_rank,
                    recent_pos.unwrap_or(usize::MAX),
                    entry,
                ))
            })
            .collect();

        let query_empty = self.query.is_empty();
        let recent_mode = self.category == PaletteCategory::Recent && query_empty;
        ranked.sort_by(|a, b| {
            if recent_mode {
                return a.3.cmp(&b.3).then_with(|| {
                    a.4.name
                        .to_ascii_lowercase()
                        .cmp(&b.4.name.to_ascii_lowercase())
                });
            }
            let tier = if query_empty {
                std::cmp::Ordering::Equal
            } else {
                a.0.cmp(&b.0)
            };
            tier.then_with(|| (!a.1).cmp(&(!b.1)))
                .then_with(|| a.2.cmp(&b.2))
                .then_with(|| a.3.cmp(&b.3))
                .then_with(|| {
                    a.4.name
                        .to_ascii_lowercase()
                        .cmp(&b.4.name.to_ascii_lowercase())
                })
        });
        self.results = ranked
            .into_iter()
            .map(|(_, _, _, _, entry)| entry)
            .collect();
        self.selected = 0;
        self.scroll.scroll_to_item(0, gpui::ScrollStrategy::Top);
    }

    pub(in crate::ui) fn replace_components(&mut self, components: Vec<(String, String, String)>) {
        self.components = components;
        self.refresh();
    }
}

fn pop_query_word(query: &mut String) {
    while query.ends_with(' ') {
        query.pop();
    }
    while let Some(ch) = query.chars().last() {
        if ch == ' ' {
            break;
        }
        query.pop();
    }
}

#[cfg(test)]
mod tests {
    use super::{BrowserTag, Palette, PaletteCategory, PalettePanel};

    use elevate::catalog;

    #[test]
    fn launcher_drawers_keep_the_query_target_and_selected_device() {
        let mut p = Palette::new();
        p.open_for_track(3);
        p.set_category(PaletteCategory::All);
        p.set_query("volume");
        let id = p.selected_entry().unwrap().id;
        p.toggle_panel(PalettePanel::Details);
        p.toggle_panel(PalettePanel::Filters);
        assert_eq!(p.panel, Some(PalettePanel::Filters));
        p.dismiss_panel_or_close();
        assert!(p.is_open() && p.panel.is_none());
        assert_eq!(p.selected_entry().unwrap().id, id);
        p.toggle_panel(PalettePanel::Categories);
        p.handle_key("tab", false);
        assert!(p.panel.is_none());
        p.handle_key_input("tab", false, false, true);
        assert_eq!(p.category(), PaletteCategory::All);
        assert_eq!(p.target_track(), Some(3));
        assert_eq!(p.query(), "volume");
        p.dismiss_panel_or_close();
        assert!(!p.is_open());
        p.open_for_track(7);
        assert!(p.query().is_empty() && p.panel.is_none());
        assert_eq!(p.target_track(), Some(7));
    }

    #[test]
    fn palette_filters_by_accent_insensitive_query_and_resets_selection() {
        let mut palette = Palette::new();
        palette.open_for_track(0);
        assert!(palette.results().len() > 1);
        for key in "pláyback".chars() {
            palette.handle_key(&key.to_string(), true);
        }
        assert_eq!(palette.results().len(), 1);
        assert_eq!(palette.results()[0].name, "Play");
        assert_eq!(palette.selected(), 0);
    }

    #[test]
    fn backspace_restores_the_catalog_and_enter_returns_the_first_match() {
        let mut palette = Palette::new();
        palette.open_for_track(0);
        for key in "volume".chars() {
            palette.handle_key(&key.to_string(), true);
        }
        assert!(!palette.results().is_empty());
        assert_eq!(palette.results()[0].id, "primitive.volume");
        for _ in 0.."volume".len() {
            palette.handle_key("backspace", true);
        }
        assert_eq!(
            palette.results().len(),
            catalog::entries().len() + palette.components.len()
        );
        let entry = palette
            .handle_key("enter", true)
            .expect("non-empty catalog");
        assert_eq!(entry.id, catalog::entries()[0].id);
    }

    #[test]
    fn palette_remembers_the_target_track_and_forgets_it_on_close() {
        let mut palette = Palette::new();
        palette.open_for_track(3);
        assert_eq!(palette.target_track(), Some(3));
        palette.close();
        assert_eq!(palette.target_track(), None);
    }

    #[test]
    fn hey_category_includes_hay_synth_piano_and_sampler() {
        let mut palette = Palette::new();
        palette.open_for_track(0);
        palette.set_category(PaletteCategory::Hey);
        let ids: Vec<&str> = palette.results().iter().map(|e| e.id.as_str()).collect();
        assert!(
            ids.contains(&"instrument.synth"),
            "missing Hay Synth in Hey category: {ids:?}"
        );
        assert!(
            ids.contains(&"instrument.piano"),
            "missing Hay Piano in Hey category"
        );
        assert!(
            ids.contains(&"instrument.sampler"),
            "missing Hay Sampler in Hey category"
        );
    }

    #[test]
    fn devices_category_puts_instruments_and_fx_without_project_actions() {
        let mut palette = Palette::new();
        palette.open_for_track(0);
        palette.set_category(PaletteCategory::Devices);
        assert!(
            !palette
                .results()
                .iter()
                .any(|e| e.id == "action.project.reveal"),
            "Devices category must stay musical without project utility commands"
        );
        assert_eq!(palette.results()[0].kind, catalog::EntryKind::Instrument);
    }

    #[test]
    fn multi_term_space_search_and_tag_filters_rank_matching_devices() {
        let mut palette = Palette::new();
        palette.open_for_track(0);
        palette.set_category(PaletteCategory::Devices);
        for key in "hay".chars() {
            palette.handle_key(&key.to_string(), true);
        }
        palette.handle_key("space", true);
        for key in "ott".chars() {
            palette.handle_key(&key.to_string(), true);
        }
        assert_eq!(palette.results()[0].name, "Hay OTT");
        palette.clear_filters();
        palette.toggle_tag(BrowserTag::Dynamics);
        assert!(palette.results().iter().any(|e| e.name == "Hay Comp"));
        assert!(!palette.results().iter().any(|e| e.name == "Hay Reverb"));
    }

    #[test]
    fn stars_and_recents_round_trip_and_boost_rank() {
        let file =
            std::env::temp_dir().join(format!("hay-daw-browser-test-{}.state", std::process::id()));
        let _ = std::fs::remove_file(&file);
        let mut palette = Palette::new();
        palette.state_file = Some(file.clone());
        palette.open_for_track(0);
        palette.set_category(PaletteCategory::Devices);
        assert!(palette.toggle_favorite("lua.component.hay.fx.reverb"));
        palette.record_recent("instrument.synth");
        palette.set_category(PaletteCategory::Favorites);
        assert_eq!(palette.results().len(), 1);
        assert_eq!(palette.results()[0].name, "Hay Reverb");

        let (favs, recs) = super::tags::load_browser_state(&file);
        assert!(favs.contains("lua.component.hay.fx.reverb"));
        assert_eq!(recs, vec!["instrument.synth".to_string()]);
        let _ = std::fs::remove_file(&file);
    }
}
