//! Searchable musical actions. Only metadata is read while browsing.
use super::{Explorer, ExplorerEvent};
use crate::ui::{
    i18n::{Language, active_language, tr},
    scripting::{MidiPreset, MidiScope},
};
use elevate::{musical::clip::ClipId, scripting::packages::PackageRegistry};
use gpui::{Context, ScrollStrategy, UniformListScrollHandle};

#[derive(Clone, PartialEq, Eq, Debug)]
pub(in crate::ui) enum Action {
    Preset(MidiPreset),
    Recipe(String, String),
    Tool(String, bool),
}

impl Action {
    pub(super) fn journey(&self) -> Option<&str> {
        match self {
            Self::Recipe(package, id) if package == "hay.midi.harmonic_journeys" => Some(id),
            _ => None,
        }
    }
    pub(in crate::ui) fn needs_notes(&self) -> bool {
        match self {
            Self::Preset(p) => p.requires_notes(),
            Self::Recipe(_, _) => false,
            Self::Tool(id, _) => id == "hay.midi.chord_utility",
        }
    }
    pub(super) fn enabled(&self, scope: MidiScope) -> bool {
        match scope {
            MidiScope::Blank | MidiScope::NewClip(_) => self.journey().is_some(),
            MidiScope::Selection(_) => true,
            MidiScope::Clip => !self.needs_notes(),
            _ => false,
        }
    }
}

pub(super) struct Entry {
    pub action: Action,
    pub group: &'static str,
    pub name: String,
    pub detail: String,
    search: String,
}

#[derive(Default)]
pub(super) struct Actions {
    pub entries: Vec<Entry>,
    pub visible: Vec<usize>,
    pub current: usize,
    pub scroll: UniformListScrollHandle,
    pub group: &'static str,
    pub stamp: Option<(u64, Language)>,
}

fn shortcut(preset: MidiPreset) -> (&'static str, &'static str, &'static str, &'static str) {
    use MidiPreset::*;
    match preset {
        Triad => (
            "harmony",
            "explorer.triad",
            "explorer.triad_hint",
            "triada triad note to chord nota a acorde",
        ),
        Seventh => (
            "harmony",
            "explorer.seventh",
            "explorer.seventh_hint",
            "septima seventh note to chord nota a acorde 7",
        ),
        Open => (
            "harmony",
            "explorer.open_chord",
            "explorer.open_chord_hint",
            "open abierto note to chord nota a acorde",
        ),
        Scale => (
            "harmony",
            "explorer.scale",
            "explorer.scale_hint",
            "scale escala tono pitch",
        ),
        Swing => (
            "rhythm",
            "explorer.swing",
            "explorer.swing_hint",
            "swing groove",
        ),
        Push => (
            "rhythm",
            "explorer.push",
            "explorer.push_hint",
            "swing groove",
        ),
        Subdivide => (
            "rhythm",
            "explorer.subdivide",
            "explorer.subdivide_hint",
            "subdivide subdividir split roll",
        ),
        Accent => (
            "expression",
            "explorer.accent",
            "explorer.accent_hint",
            "accent acento velocity",
        ),
        Humanize => (
            "expression",
            "explorer.humanize",
            "explorer.humanize_hint",
            "humanize humanizar velocity",
        ),
        Gate => (
            "expression",
            "explorer.gate",
            "explorer.gate_hint",
            "cortar short gate staccato",
        ),
    }
}

impl MidiPreset {
    pub(in crate::ui) fn title(self) -> &'static str {
        tr(active_language(), shortcut(self).1)
    }
}

impl Actions {
    fn populate(&mut self, registry: &PackageRegistry, language: Language) {
        self.entries.clear();
        self.stamp = Some((registry.generation(), language));
        let add = |action, group, name: &str, detail: &str, alias: &str| {
            let search = normalized(&format!(
                "{name} {detail} {alias} {group} {}",
                tr(language, group_key(group))
            ));
            Entry {
                action,
                group,
                name: name.into(),
                detail: detail.into(),
                search,
            }
        };
        for preset in MidiPreset::ALL {
            let (group, key, hint, aliases) = shortcut(preset);
            self.entries.push(add(
                Action::Preset(preset),
                group,
                tr(language, key),
                tr(language, hint),
                aliases,
            ));
        }
        for package in registry.packages() {
            let d = package.descriptor();
            for recipe in &d.presets {
                let group = match recipe.group.as_str() {
                    "harmony" => "harmony",
                    "rhythm" => "rhythm",
                    "expression" => "expression",
                    _ => continue,
                };
                let (name, description) = recipe
                    .translations
                    .get(language.token())
                    .map_or((&recipe.name, &recipe.description), |(name, hint)| {
                        (name, hint)
                    });
                let mut aliases = format!("{} {} {}", recipe.id, recipe.name, d.id);
                if d.id == "hay.midi.harmonic_journeys" {
                    aliases.push_str(" viajes armónicos progresiones grados progressions degrees 和弦进行 和声进行 级数");
                }
                for (name, _) in recipe.translations.values() {
                    aliases.push(' ');
                    aliases.push_str(name);
                }
                self.entries.push(add(
                    Action::Recipe(d.id.clone(), recipe.id.clone()),
                    group,
                    name,
                    description,
                    &aliases,
                ));
            }
            // These are already present as named actions. Keep configurable tools too.
            if matches!(
                d.id.as_str(),
                "hay.midi.note_midi_to_chord" | "hay.midi.subdivide" | "hay.midi.musical_recipes"
            ) {
                continue;
            }
            self.entries.push(add(
                Action::Tool(d.id.clone(), !d.parameters.is_empty()),
                "tools",
                &d.name,
                &d.description,
                &format!("lua {}", d.id),
            ));
        }
    }

    pub fn selected(&self) -> Option<&Entry> {
        self.entries.get(*self.visible.get(self.current)?)
    }

    fn filter(&mut self, query: &str, keep: Option<Action>) {
        let query = normalized(query);
        let words: Vec<_> = query.split_whitespace().collect();
        self.visible = self
            .entries
            .iter()
            .enumerate()
            .filter(|(_, item)| {
                (self.group.is_empty() || self.group == item.group)
                    && words.iter().all(|word| item.search.contains(*word))
            })
            .map(|(i, _)| i)
            .collect();
        // A collection name such as Rap also occurs inside Trap. When a
        // collection matches exactly, show its own presets in catalog order.
        let collection = |&i: &usize| {
            let entry = &self.entries[i];
            entry.action.journey().is_some()
                && entry
                    .name
                    .split_once(" · ")
                    .is_some_and(|(name, _)| normalized(name) == query.trim())
        };
        if self.visible.iter().any(collection) {
            self.visible.retain(collection);
        }
        // Prefer a named action like "note to chord" over unrelated descriptions
        // containing those fragments. Keep free word order for exploratory queries.
        if words.len() > 1 {
            let phrase = words.join(" ");
            let matches = |&i: &usize| self.entries[i].search.contains(&phrase);
            if self.visible.iter().any(matches) {
                self.visible.retain(matches);
            }
        }
        self.current = keep
            .and_then(|action| {
                self.visible
                    .iter()
                    .position(|&idx| self.entries[idx].action == action)
            })
            .unwrap_or(0);
        if !self.visible.is_empty() {
            self.scroll
                .scroll_to_item(self.current, ScrollStrategy::Nearest);
        }
    }
}

pub(super) fn group_key(group: &str) -> &'static str {
    match group {
        "harmony" => "explorer.harmony",
        "rhythm" => "explorer.rhythm",
        "expression" => "explorer.expression",
        "tools" => "explorer.lua",
        "saved" => "explorer.saved",
        "creative" => "explorer.creative",
        "racks" => "explorer.racks",
        "devices" => "explorer.devices",
        _ => "explorer.all",
    }
}

pub(super) fn normalized(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ã' => 'a',
            'é' | 'è' | 'ê' => 'e',
            'í' | 'î' => 'i',
            'ó' | 'ô' | 'õ' => 'o',
            'ú' | 'ü' => 'u',
            '-' | '_' | '·' => ' ',
            other => other,
        })
        .collect()
}

impl Explorer {
    pub(in crate::ui) fn actions_visible(&self) -> bool {
        self.filter == super::ExplorerFilter::Presets && self.midi_tab
    }
    pub(in crate::ui) fn actions_stale(
        &self,
        generation: u64,
        target: Option<ClipId>,
        scope: MidiScope,
    ) -> bool {
        self.actions.stamp != Some((generation, active_language()))
            || (self.action_target, self.action_scope) != (target, scope)
    }
    pub(in crate::ui) fn sync_actions(
        &mut self,
        registry: &PackageRegistry,
        target: Option<ClipId>,
        scope: MidiScope,
    ) {
        self.action_scope = scope;
        self.action_target = target;
        if self.actions.stamp != Some((registry.generation(), active_language())) {
            let keep = self.actions.selected().map(|e| e.action.clone());
            self.actions.populate(registry, active_language());
            self.actions.filter(&self.search.query, keep);
        }
    }
    pub(super) fn filter_actions(&mut self, cx: &mut Context<Self>) {
        let keep = self.actions.selected().map(|e| e.action.clone());
        self.actions.filter(&self.search.query, keep);
        cx.notify();
    }
    pub(super) fn choose_action(&self, cx: &mut Context<Self>) {
        if let Some(item) = self.actions.selected()
            && let Some(preset) = item.action.journey()
        {
            if item.action.enabled(self.action_scope)
                && let Some((generation, _)) = self.actions.stamp
            {
                cx.emit(ExplorerEvent::InsertJourney(
                    preset.to_owned(),
                    self.action_target,
                    self.action_scope,
                    generation,
                ));
            }
            return;
        }
        self.choose_operator(cx);
    }

    pub(super) fn choose_operator(&self, cx: &mut Context<Self>) {
        if let Some(item) = self.actions.selected()
            && item.action.enabled(self.action_scope)
            && matches!(self.action_scope, MidiScope::Selection(_) | MidiScope::Clip)
            && let (Some(target), Some((generation, _))) = (self.action_target, self.actions.stamp)
        {
            cx.emit(ExplorerEvent::MidiAction(
                item.action.clone(),
                target,
                self.action_scope,
                generation,
            ));
        }
    }
    pub(super) fn action_key(&mut self, key: &str, held: bool, cx: &mut Context<Self>) {
        let b = &mut self.actions;
        if b.visible.is_empty() {
            return;
        }
        match key {
            "enter" if !held => return self.choose_action(cx),
            "up" => b.current = b.current.saturating_sub(1),
            "down" => b.current = (b.current + 1).min(b.visible.len() - 1),
            _ => return,
        }
        b.scroll.scroll_to_item(b.current, ScrollStrategy::Nearest);
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use elevate::scripting::packages::PackageDirectories;
    #[test]
    fn catalog_filters_by_musical_intent_and_preserves_choice_across_reload() {
        let mut tools = PackageRegistry::default();
        tools
            .reload(&PackageDirectories {
                bundled: std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("assets/scripts/tools/midi"),
                user: None,
            })
            .unwrap();
        let mut shelf = Actions::default();
        for language in Language::ALL {
            shelf.populate(&tools, language);
            assert_eq!(
                shelf
                    .entries
                    .iter()
                    .filter(|e| matches!(e.action, Action::Preset(_) | Action::Recipe(..)))
                    .count(),
                50 + 108
            );
            shelf.group = "harmony";
            for genre in [
                "rap",
                "trap",
                "R&B",
                "rnb",
                "neo soul",
                "bachata",
                "reggaeton",
                "drill",
                "jazz",
                "gospel",
            ] {
                shelf.filter(genre, None);
                assert_eq!(shelf.visible.len(), 12, "{genre}");
            }
            if language == Language::Zh {
                shelf.filter("薄雾", None);
                let found = shelf.selected().unwrap();
                assert_eq!(found.action.journey(), Some("trap_01"));
                assert!(found.detail.contains("小调"));
            }
            shelf.filter("neblina", None);
            let insert = &shelf.selected().unwrap().action;
            assert_eq!(insert.journey(), Some("trap_01"));
            assert!(insert.enabled(MidiScope::Blank));
            assert!(insert.enabled(MidiScope::NewClip(None)));
            assert!(!insert.enabled(MidiScope::Empty));
            assert!(!insert.enabled(MidiScope::Locked));
            assert_eq!(
                shelf.selected().unwrap().action,
                Action::Recipe("hay.midi.harmonic_journeys".into(), "trap_01".into())
            );
            assert!(shelf.selected().unwrap().detail.contains("i bVI bIII bVII"));
            shelf.group = "";
            assert!(
                shelf
                    .entries
                    .iter()
                    .all(|e| !e.name.is_empty() && !e.detail.is_empty())
            );
            shelf.filter("note to chord", None);
            assert_eq!(shelf.visible.len(), 3);
            assert!(shelf.visible.iter().all(|&i| matches!(
                shelf.entries[i].action,
                Action::Preset(MidiPreset::Triad | MidiPreset::Seventh | MidiPreset::Open)
            )));
            let pick = Action::Preset(MidiPreset::Seventh);
            shelf.filter("seventh   chord", None);
            assert_eq!(shelf.selected().unwrap().action, pick);
            shelf.filter("septima", Some(pick.clone()));
            assert_eq!(shelf.selected().unwrap().action, pick);
            assert!(!pick.enabled(MidiScope::Clip));
            assert!(pick.enabled(MidiScope::Selection(1)));
            shelf.group = "rhythm";
            shelf.filter("dembow", Some(pick));
            let hit = &shelf.selected().unwrap().action;
            assert_eq!(
                hit,
                &Action::Recipe("hay.midi.musical_recipes".into(), "dembow".into())
            );
            assert!(!hit.enabled(MidiScope::Empty));
            assert!(!hit.enabled(MidiScope::Blank));
            assert!(!hit.enabled(MidiScope::NewClip(None)));
            assert!(!hit.enabled(MidiScope::Locked));
            assert!(hit.enabled(MidiScope::Clip));
            shelf.group = "tools";
            shelf.filter("dembow", None);
            assert!(shelf.selected().is_none());
            shelf.filter("chord_utility", None);
            assert!(matches!(
                shelf.selected().unwrap().action,
                Action::Tool(_, true)
            ));
            shelf.group = "";
        }
    }
}

impl Explorer {
    pub(in crate::ui) fn open_midi_bank(&mut self, cx: &mut Context<Self>) {
        self.midi_tab = true;
        self.set_filter(super::ExplorerFilter::Presets, cx);
        self.filter_presets(cx);
        cx.notify();
    }
}
