//! Name index per library. Also searches inside collapsed folders.
use super::{Explorer, ExplorerEvent};
use elevate::explorer::{Entry, EntryKind, Row, read_directory};
use gpui::{
    AppContext, Context, Entity, Focusable, ScrollStrategy, Subscription, Task, Window,
    component::input::{InputEvent, InputState},
};
use std::{collections::HashSet, path::PathBuf};

const RESULT_LIMIT: usize = 500;

#[derive(Default)]
pub(super) struct Search {
    pub input: Option<Entity<InputState>>,
    subscription: Option<Subscription>,
    pub query: String,
    rows: Vec<Row>,
    index: Option<Vec<(String, Entry)>>,
    task: Option<Task<()>>,
    truncated: bool,
    tree_selection: Option<PathBuf>,
}

impl Explorer {
    pub(super) fn is_filtered_view(&self) -> bool {
        !self.search.query.is_empty() || self.filter != super::ExplorerFilter::All
    }

    pub(super) fn selected_index(&self) -> Option<usize> {
        let path = self.selected.as_ref()?;
        self.visible_rows()
            .iter()
            .position(|r| &r.entry.path == path)
    }

    pub(super) fn reveal_selected(&self) {
        if let Some(index) = self.selected_index() {
            self.scroll.scroll_to_item(index, ScrollStrategy::Nearest);
        }
    }

    pub(super) fn visible_rows(&self) -> &[Row] {
        if !self.is_filtered_view() {
            self.tree.rows()
        } else {
            &self.search.rows
        }
    }

    pub(super) fn search_message(&self) -> Option<&'static str> {
        if !self.is_filtered_view() {
            None
        } else if self.search.task.is_some() {
            Some("Searching libraries…")
        } else if self.search.rows.is_empty() {
            Some("No matches")
        } else if self.search.truncated {
            Some("First 500 matches")
        } else {
            None
        }
    }

    pub(super) fn init_search_input(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.search.input.is_some() {
            return;
        }
        let input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(crate::ui::i18n::tr(
                crate::ui::i18n::active_language(),
                "explorer.search",
            ))
        });
        self.search.subscription = Some(cx.subscribe_in(
            &input,
            window,
            |this, input, event, window, cx| match event {
                InputEvent::Change => {
                    let query = input.read(cx).value().trim().to_lowercase();
                    if this.search.query != query {
                        this.search.query = query;
                        this.stop_preview();
                        this.update_search(cx);
                    }
                }
                InputEvent::PressEnter { .. } => {
                    window.focus(&this.focus, cx);
                    if this.actions_visible()
                        && this.actions.visible.len() == 1
                        && this
                            .actions
                            .selected()
                            .is_some_and(|item| item.action.journey().is_some())
                    {
                        this.choose_action(cx);
                    }
                }
                InputEvent::Focus => cx.emit(ExplorerEvent::Focused),
                InputEvent::Blur => {}
            },
        ));
        self.search.input = Some(input);
    }

    pub(in crate::ui) fn search_has_focus(&self, window: &Window, cx: &gpui::App) -> bool {
        self.search
            .input
            .as_ref()
            .is_some_and(|input| input.read(cx).focus_handle(cx).is_focused(window))
    }

    pub(super) fn focus_search(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(input) = &self.search.input {
            let focus = input.read(cx).focus_handle(cx);
            window.focus(&focus, cx);
        }
    }

    pub(super) fn invalidate_search(&mut self, cx: &mut Context<Self>) {
        self.clear_search_cache();
        self.update_search(cx);
    }

    pub(super) fn clear_search_cache(&mut self) {
        self.search.task = None;
        self.search.index = None;
    }

    pub(super) fn update_search(&mut self, cx: &mut Context<Self>) {
        if self.filter == super::ExplorerFilter::Presets {
            return self.filter_presets(cx);
        }
        if self.is_filtered_view() && self.search.tree_selection.is_none() {
            self.search.tree_selection = self.selected.clone();
        }
        self.search.rows.clear();
        self.search.truncated = false;
        let filtering = self.is_filtered_view();
        if filtering {
            if let Some(index) = &self.search.index {
                let terms: Vec<_> = self.search.query.split_whitespace().collect();
                let matches = index.iter().filter(|(path, entry)| {
                    (terms.is_empty() || terms.iter().all(|term| path.contains(term)))
                        && self.matches_filter(entry)
                });
                let mut rows = Vec::new();
                let mut truncated = false;
                for (_, entry) in matches.take(RESULT_LIMIT + 1) {
                    if rows.len() == RESULT_LIMIT {
                        truncated = true;
                        break;
                    }
                    rows.push(Row {
                        entry: entry.clone(),
                        depth: 0,
                        root: false,
                        expanded: false,
                        status: None,
                    });
                }
                self.search.rows = rows;
                self.search.truncated = truncated;
            } else if self.search.task.is_none() && !self.tree.roots().is_empty() {
                let roots = self.tree.roots().to_vec();
                let work = cx.background_spawn(async move { build_index(roots) });
                self.search.task = Some(cx.spawn(async move |this, cx| {
                    let index = work.await;
                    let _ = this.update(cx, |this, cx| {
                        this.search.task = None;
                        this.search.index = Some(index);
                        this.update_search(cx);
                    });
                }));
            }
        }
        if filtering && self.search.task.is_some() {
            cx.notify();
            return;
        }
        if !filtering {
            let previous = self.search.tree_selection.take();
            if self.selected_index().is_none() {
                self.selected = previous;
            }
        }
        if let Some(index) = self.selected_index() {
            self.scroll.scroll_to_item(index, ScrollStrategy::Nearest);
        } else {
            self.selected = filtering
                .then(|| self.search.rows.first())
                .flatten()
                .map(|row| row.entry.path.clone());
            self.scroll.scroll_to_item(0, ScrollStrategy::Top);
        }
        cx.notify();
    }
}

fn build_index(roots: Vec<PathBuf>) -> Vec<(String, Entry)> {
    let mut seen = HashSet::new();
    let mut index = Vec::new();
    for root in roots {
        let mut pending = vec![root.clone()];
        while let Some(directory) = pending.pop() {
            if !seen.insert(directory.clone()) {
                continue;
            }
            let Ok(entries) = read_directory(&directory) else {
                continue;
            };
            for entry in entries {
                if entry.kind == EntryKind::Directory {
                    pending.push(entry.path);
                } else if entry.kind.importable() {
                    let key = entry
                        .path
                        .strip_prefix(&root)
                        .unwrap_or(&entry.path)
                        .to_string_lossy()
                        .to_lowercase();
                    index.push((key, entry));
                }
            }
        }
    }
    index.sort_by_cached_key(|(_, entry)| entry.name.to_lowercase());
    index
}
