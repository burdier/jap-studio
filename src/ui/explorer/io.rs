use super::Explorer;
use elevate::explorer::{persistence, read_directory};
use gpui::{AppContext, Context, PathPromptOptions, ScrollStrategy};
use std::path::PathBuf;

impl Explorer {
    pub(super) fn restore(&mut self, cx: &mut Context<Self>) {
        let Some(file) = self.config.clone() else {
            self.status = Some("Configuration folder not found".into());
            return;
        };
        let fav_file = self.favorites_config.clone();
        self.status = Some("Loading libraries…".into());
        let load = cx.background_spawn(async move {
            let roots = persistence::load(&file);
            let favorites = fav_file
                .as_deref()
                .map(persistence::load_favorites)
                .transpose()
                .unwrap_or_default()
                .unwrap_or_default();
            (roots, favorites)
        });
        self.restore_task = Some(cx.spawn(async move |this, cx| {
            let (result, favorites) = load.await;
            let _ = this.update(cx, |this, cx| {
                this.favorites = favorites.into_iter().collect();
                match result {
                    Ok(roots) => {
                        for path in roots {
                            this.tree.add(path.clone());
                            this.tree.toggle(&path); // Restoring shortcuts does not scan the disk.
                        }
                        this.ready = true;
                        this.status = None;
                        this.invalidate_search(cx);
                    }
                    Err(error) => {
                        this.status =
                            Some(format!("Could not load libraries: {error}. Click Refresh."))
                    }
                }
                cx.notify();
            });
        }));
    }

    pub(super) fn scan_pending(&mut self, cx: &mut Context<Self>) {
        for path in self.tree.pending() {
            let work_path = path.clone();
            // Keep folder browsing independent of audio size. Preview decodes the selected file.
            let scan = cx.background_spawn(async move { read_directory(&work_path) });
            let generation = self.generation;
            let key = path.clone();
            let task = cx.spawn(async move |this, cx| {
                let result = scan.await;
                let _ = this.update(cx, |this, cx| {
                    if this.generation != generation {
                        return;
                    }
                    this.scans.remove(&path);
                    this.tree.complete(path, result);
                    if !this.is_filtered_view()
                        && this.scans.is_empty()
                        && this.selected.is_some()
                        && this.selected_index().is_none()
                    {
                        this.selected = None;
                        this.stop_preview();
                    }
                    cx.notify();
                });
            });
            self.scans.insert(key, task);
        }
    }

    pub(super) fn add_library(&mut self, cx: &mut Context<Self>) {
        if !self.ready || self.picking {
            return;
        }
        self.picking = true;
        let prompt = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: true,
            prompt: Some("Add libraries".into()),
        });
        self.picker_task = Some(cx.spawn(async move |this, cx| {
            let result = prompt.await;
            let paths = match result {
                Ok(Ok(Some(paths))) => paths,
                Ok(Ok(None)) => Vec::new(),
                error => {
                    let _ = this.update(cx, |this, cx| {
                        this.picking = false;
                        this.status = Some(format!("Could not open picker: {error:?}"));
                        cx.notify();
                    });
                    return;
                }
            };
            let resolved = cx
                .background_spawn(async move {
                    paths
                        .into_iter()
                        .map(persistence::resolve_library)
                        .collect::<Vec<_>>()
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.picking = false;
                this.status = None;
                let mut changed = false;
                for result in resolved {
                    match result {
                        Ok(path) => {
                            this.selected = Some(path.clone());
                            changed |= this.tree.add(path);
                        }
                        Err(error) => this.status = Some(error),
                    }
                }
                if changed {
                    this.mappings_changed(cx);
                    this.invalidate_search(cx);
                }
                this.scan_pending(cx);
                if let Some(index) = this
                    .visible_rows()
                    .iter()
                    .position(|row| Some(&row.entry.path) == this.selected.as_ref())
                {
                    this.scroll.scroll_to_item(index, ScrollStrategy::Nearest);
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    pub(super) fn remove_library(&mut self, path: &PathBuf, cx: &mut Context<Self>) {
        self.stop_preview_in(path);
        self.tree.remove(path);
        self.scans
            .retain(|dir, _| this_root_contains(&self.tree, dir));
        if self
            .selected
            .as_ref()
            .is_some_and(|selected| selected.starts_with(path))
        {
            self.selected = None;
        }
        self.mappings_changed(cx);
        self.invalidate_search(cx);
        cx.notify();
    }

    pub(super) fn refresh(&mut self, cx: &mut Context<Self>) {
        if !self.ready {
            self.restore(cx);
            return;
        }
        self.generation = self.generation.wrapping_add(1);
        self.scans.clear();
        self.tree.refresh();
        if self.is_filtered_view() {
            self.invalidate_search(cx);
        } else {
            self.clear_search_cache();
        }
        self.stop_preview();
        self.status = None;
        self.scan_pending(cx);
        if self.save_error.is_some() {
            self.persist(cx);
        }
        cx.notify();
    }

    fn mappings_changed(&mut self, cx: &mut Context<Self>) {
        self.revision = self.revision.wrapping_add(1);
        self.persist(cx);
    }

    fn persist(&mut self, cx: &mut Context<Self>) {
        if self.saving {
            return;
        }
        let Some(file) = self.config.clone() else {
            return;
        };
        self.saving = true;
        let roots = self.tree.roots().to_vec();
        let revision = self.revision;
        let write = cx.background_spawn(async move { persistence::save(&file, &roots) });
        self.save_task = Some(cx.spawn(async move |this, cx| {
            let result = write.await;
            let _ = this.update(cx, |this, cx| {
                this.saving = false;
                this.save_error = result
                    .err()
                    .map(|error| format!("Unsaved libraries: {error}. Click Refresh to retry."));
                // Serializes writes: never publishes an older list after a newer one.
                if this.revision != revision {
                    this.persist(cx);
                }
                cx.notify();
            });
        }));
    }

    pub(super) fn toggle_favorite(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if !self.favorites.remove(&path) {
            self.favorites.insert(path);
        }
        self.favorites_revision = self.favorites_revision.wrapping_add(1);
        self.persist_favorites(cx);
        if self.filter == super::ExplorerFilter::Favorites {
            self.update_search(cx);
        } else {
            cx.notify();
        }
    }

    fn persist_favorites(&mut self, cx: &mut Context<Self>) {
        if self.favorites_saving {
            return;
        }
        let Some(file) = self.favorites_config.clone() else {
            return;
        };
        self.favorites_saving = true;
        let mut favorites: Vec<_> = self.favorites.iter().cloned().collect();
        favorites.sort();
        let revision = self.favorites_revision;
        let write =
            cx.background_spawn(async move { persistence::save_favorites(&file, &favorites) });
        self.favorites_save_task = Some(cx.spawn(async move |this, cx| {
            let _ = write.await;
            let _ = this.update(cx, |this, cx| {
                this.favorites_saving = false;
                if this.favorites_revision != revision {
                    this.persist_favorites(cx);
                }
                cx.notify();
            });
        }));
    }
}

fn this_root_contains(tree: &elevate::explorer::LibraryTree, path: &std::path::Path) -> bool {
    tree.roots().iter().any(|root| path.starts_with(root))
}
