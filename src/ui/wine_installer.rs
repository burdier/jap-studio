//! Controller and modal state for launching Windows VST installers inside a Wine/Proton prefix.
use crate::audio::vst3::installer::{self, InstallOutcome, WinePrefix};
use crate::ui::i18n::{active_language, tr, tr_fmt};
use gpui::{
    AppContext, Context, FocusHandle, KeyDownEvent, PathPromptOptions, ScrollHandle, Task, Window,
    WindowId,
};
use std::path::{Path, PathBuf};

pub(super) struct WineInstallerState {
    pub window_id: WindowId,
    pub focus: FocusHandle,
    return_focus: Option<FocusHandle>,
    pub prefixes: Vec<WinePrefix>,
    pub selected_prefix: Option<PathBuf>,
    pub installer_path: Option<PathBuf>,
    pub auto_sync: bool,
    pub running: bool,
    pub syncing: bool,
    pub status_ok: Option<String>,
    pub error: Option<String>,
    pub outcome: Option<InstallOutcome>,
    pub scroll: ScrollHandle,
    picker_task: Option<Task<()>>,
    run_task: Option<Task<()>>,
}

impl WineInstallerState {
    pub(super) fn is_busy(&self) -> bool {
        self.running || self.syncing
    }

    pub(super) fn selected_index(&self) -> Option<usize> {
        let selected = self.selected_prefix.as_ref()?;
        let selected_canon = selected.canonicalize().ok();
        self.prefixes.iter().position(|entry| {
            &entry.path == selected
                || (selected_canon.is_some() && entry.path.canonicalize().ok() == selected_canon)
        })
    }
}

fn is_supported_installer(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("exe") || ext.eq_ignore_ascii_case("msi"))
}

fn format_plugin_list(plugins: &[String]) -> String {
    if plugins.len() <= 4 {
        return plugins.join(", ");
    }
    let shown = plugins[..4].join(", ");
    format!("{shown} (+{})", plugins.len() - 4)
}

impl super::DawApp {
    pub(in crate::ui) fn open_wine_installer(
        &mut self,
        initial_installer: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let lang = active_language();
        let initial_error = initial_installer.as_ref().and_then(|path| {
            if !path.is_file() {
                Some(format!("Installer not found: {}", path.display()))
            } else if !is_supported_installer(path) {
                Some(tr(lang, "wine.invalid_ext").to_string())
            } else {
                None
            }
        });
        let valid_initial = initial_installer.filter(|_| initial_error.is_none());

        if let Some(state) = self.wine_installer.as_mut() {
            state.window_id = window.window_handle().window_id();
            if let Some(path) = valid_initial {
                state.installer_path = Some(path);
                state.outcome = None;
                state.status_ok = None;
            }
            if let Some(err) = initial_error {
                state.error = Some(err);
            }
            window.focus(&state.focus, cx);
            cx.notify();
            return;
        }

        let last = installer::last_used_prefix();
        let prefixes = installer::discover_prefixes(last.as_deref());
        let selected_prefix = last
            .filter(|path| path.is_dir())
            .or_else(|| prefixes.first().map(|entry| entry.path.clone()));
        let focus = cx.focus_handle();
        let return_focus = window.focused(cx);
        window.focus(&focus, cx);

        self.wine_installer = Some(WineInstallerState {
            window_id: window.window_handle().window_id(),
            focus,
            return_focus,
            prefixes,
            selected_prefix,
            installer_path: valid_initial,
            auto_sync: true,
            running: false,
            syncing: false,
            status_ok: None,
            error: initial_error.or_else(|| {
                (!cfg!(target_os = "linux")).then(|| tr(lang, "wine.linux_only").to_string())
            }),
            outcome: None,
            scroll: ScrollHandle::new(),
            picker_task: None,
            run_task: None,
        });
        cx.notify();
    }

    pub(in crate::ui) fn close_wine_installer(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self
            .wine_installer
            .as_ref()
            .is_some_and(WineInstallerState::is_busy)
        {
            if let Some(state) = self.wine_installer.as_mut() {
                state.error = Some(tr(active_language(), "wine.busy_wait").to_string());
            }
            cx.notify();
            return;
        }
        if let Some(state) = self.wine_installer.take() {
            window.focus(
                state.return_focus.as_ref().unwrap_or(&self.focus_handle),
                cx,
            );
            cx.notify();
        }
    }

    pub(in crate::ui) fn refresh_wine_prefixes(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.wine_installer.as_mut() else {
            return;
        };
        let keep = state.selected_prefix.clone();
        let last = if keep.is_none() {
            installer::last_used_prefix()
        } else {
            None
        };
        let mut prefixes = installer::discover_prefixes(keep.as_deref().or(last.as_deref()));
        if let Some(custom) = keep.as_ref().filter(|path| {
            let canon = path.canonicalize().ok();
            !prefixes.iter().any(|entry| {
                &entry.path == *path || (canon.is_some() && entry.path.canonicalize().ok() == canon)
            })
        }) {
            prefixes.insert(0, WinePrefix::custom(custom));
        }
        state.prefixes = prefixes;
        if state.selected_prefix.is_none() {
            state.selected_prefix = state.prefixes.first().map(|entry| entry.path.clone());
        }
        cx.notify();
    }

    pub(in crate::ui) fn select_wine_prefix(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let Some(state) = self.wine_installer.as_mut() else {
            return;
        };
        if state.is_busy() {
            return;
        }
        state.selected_prefix = Some(path);
        state.error = None;
        state.status_ok = None;
        cx.notify();
    }

    pub(in crate::ui) fn toggle_wine_auto_sync(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.wine_installer.as_mut() else {
            return;
        };
        if state.is_busy() {
            return;
        }
        state.auto_sync = !state.auto_sync;
        cx.notify();
    }

    pub(in crate::ui) fn pick_custom_wine_prefix(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.wine_installer.as_mut() else {
            return;
        };
        if state.is_busy() || state.picker_task.is_some() {
            return;
        }
        let prompt = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(tr(active_language(), "wine.prompt_prefix").into()),
        });
        state.picker_task = Some(cx.spawn(async move |this, cx| {
            let result = prompt.await;
            let _ = this.update(cx, |this, cx| {
                if let Some(state) = this.wine_installer.as_mut() {
                    state.picker_task = None;
                    if let Ok(Ok(Some(paths))) = result
                        && let Some(dir) = paths.into_iter().next()
                    {
                        let canon = dir.canonicalize().ok();
                        let existing_path = state
                            .prefixes
                            .iter()
                            .find(|entry| {
                                entry.path == dir
                                    || (canon.is_some() && entry.path.canonicalize().ok() == canon)
                            })
                            .map(|entry| entry.path.clone());
                        if let Some(path) = existing_path {
                            state.selected_prefix = Some(path);
                        } else {
                            let custom = WinePrefix::custom(&dir);
                            let path = custom.path.clone();
                            state.prefixes.insert(0, custom);
                            state.selected_prefix = Some(path);
                        }
                        state.error = None;
                        state.outcome = None;
                        state.status_ok = None;
                    }
                }
                cx.notify();
            });
        }));
    }

    pub(in crate::ui) fn pick_wine_installer_file(
        &mut self,
        auto_launch: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(state) = self.wine_installer.as_mut() else {
            return;
        };
        if state.is_busy() || state.picker_task.is_some() {
            return;
        }
        let prompt = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(tr(active_language(), "wine.prompt_installer").into()),
        });
        state.picker_task = Some(cx.spawn(async move |this, cx| {
            let result = prompt.await;
            let _ = this.update(cx, |this, cx| {
                let mut launch_now = false;
                if let Some(state) = this.wine_installer.as_mut() {
                    state.picker_task = None;
                    if let Ok(Ok(Some(paths))) = result
                        && let Some(file) = paths.into_iter().next()
                    {
                        if is_supported_installer(&file) {
                            state.installer_path = Some(file);
                            state.error = None;
                            state.outcome = None;
                            state.status_ok = None;
                            launch_now = auto_launch && state.selected_prefix.is_some();
                        } else {
                            state.error =
                                Some(tr(active_language(), "wine.invalid_ext").to_string());
                        }
                    }
                }
                if launch_now {
                    this.launch_wine_installer(cx);
                } else {
                    cx.notify();
                }
            });
        }));
    }

    pub(in crate::ui) fn launch_wine_installer(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.wine_installer.as_mut() else {
            return;
        };
        if state.is_busy() {
            return;
        }
        let Some(prefix) = state.selected_prefix.clone() else {
            state.error = Some(tr(active_language(), "wine.no_prefixes").to_string());
            cx.notify();
            return;
        };
        let Some(installer_path) = state.installer_path.clone() else {
            self.pick_wine_installer_file(true, cx);
            return;
        };

        let auto_sync = state.auto_sync;
        state.running = true;
        state.error = None;
        state.status_ok = None;
        state.outcome = None;
        self.status_message = tr(active_language(), "wine.running").into();
        cx.notify();

        let prefix_for_task = prefix.clone();
        let work = cx.background_spawn(async move {
            installer::run_installer(&prefix_for_task, &installer_path, auto_sync)
        });
        if let Some(state) = self.wine_installer.as_mut() {
            state.run_task = Some(cx.spawn(async move |this, cx| {
                let result = work.await;
                let _ = this.update(cx, |this, cx| {
                    this.finish_wine_installer(prefix, result, cx);
                });
            }));
        }
    }

    fn finish_wine_installer(
        &mut self,
        prefix: PathBuf,
        result: Result<InstallOutcome, String>,
        cx: &mut Context<Self>,
    ) {
        let lang = active_language();
        if let Some(state) = self.wine_installer.as_mut() {
            state.run_task = None;
            state.running = false;
            match result {
                Ok(outcome) => {
                    let prefix_name = installer::prefixes::friendly_prefix_name(&prefix);
                    let mut summary = tr_fmt(lang, "wine.done_prefix", &[("prefix", &prefix_name)]);
                    if !outcome.new_plugins.is_empty() {
                        let list = format_plugin_list(&outcome.new_plugins);
                        summary.push_str(" · ");
                        summary.push_str(&tr_fmt(lang, "wine.new_plugins", &[("list", &list)]));
                    }
                    state.status_ok = Some(summary.clone());
                    state.outcome = Some(outcome);
                    self.status_message = summary;
                    self.palette.request_plugin_rescan();
                    self.scan_palette_plugins(cx);
                }
                Err(err) => {
                    state.error = Some(err.clone());
                    self.status_message = err;
                }
            }
        }
        self.refresh_wine_prefixes(cx);
        cx.notify();
    }

    pub(in crate::ui) fn run_wine_yabridge_sync(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.wine_installer.as_mut() else {
            return;
        };
        if state.is_busy() {
            return;
        }
        let prefix = state.selected_prefix.clone();
        state.syncing = true;
        state.error = None;
        state.status_ok = None;
        self.status_message = tr(active_language(), "wine.syncing").into();
        cx.notify();

        let prefix_for_task = prefix.clone();
        let work = cx
            .background_spawn(async move { installer::sync_yabridge(prefix_for_task.as_deref()) });
        if let Some(state) = self.wine_installer.as_mut() {
            state.run_task = Some(cx.spawn(async move |this, cx| {
                let result = work.await;
                let _ = this.update(cx, |this, cx| {
                    if let Some(state) = this.wine_installer.as_mut() {
                        state.run_task = None;
                        state.syncing = false;
                        match result {
                            Ok((added, note)) => {
                                let msg = if added.is_empty() {
                                    note
                                } else {
                                    format!(
                                        "+{dir_count} yabridge dir · {note}",
                                        dir_count = added.len()
                                    )
                                };
                                state.status_ok = Some(msg.clone());
                                this.status_message = msg;
                                this.palette.request_plugin_rescan();
                                this.scan_palette_plugins(cx);
                            }
                            Err(err) => {
                                state.error = Some(err.clone());
                                this.status_message = err;
                            }
                        }
                    }
                    this.refresh_wine_prefixes(cx);
                    cx.notify();
                });
            }));
        }
    }

    pub(in crate::ui) fn wine_installer_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(state) = self.wine_installer.as_ref() else {
            return false;
        };
        if state.window_id != window.window_handle().window_id() {
            return false;
        }
        let key = event.keystroke.key.as_str();
        let modifiers = event.keystroke.modifiers;
        if modifiers.control || modifiers.alt || modifiers.platform {
            return false;
        }
        if key == "escape" {
            self.close_wine_installer(window, cx);
            cx.stop_propagation();
            return true;
        }
        if state.is_busy() {
            cx.stop_propagation();
            return true;
        }
        match key {
            "up" | "down" if !state.prefixes.is_empty() => {
                let cur = state.selected_index().unwrap_or(0);
                let next = if key == "up" {
                    cur.saturating_sub(1)
                } else {
                    (cur + 1).min(state.prefixes.len() - 1)
                };
                let path = state.prefixes[next].path.clone();
                if let Some(state) = self.wine_installer.as_mut() {
                    state.selected_prefix = Some(path);
                    state.scroll.scroll_to_item(next);
                }
                cx.stop_propagation();
                cx.notify();
                true
            }
            "enter" => {
                self.launch_wine_installer(cx);
                cx.stop_propagation();
                true
            }
            _ => false,
        }
    }
}
