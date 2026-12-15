//! Modal state, prefix picking, and keyboard navigation for the Wine VST installer.
mod runner;

use super::DawApp;
use crate::audio::vst3::{
    installer::{self, InstallOutcome, Vst3ProbeItem, WinePrefix, WineRunner, WineToolStatus},
    scan,
};
use crate::ui::i18n::{active_language, tr};
use gpui::{
    AppContext, Context, FocusHandle, KeyDownEvent, PathPromptOptions, ScrollHandle, Task, Window,
    WindowId,
};
use std::path::{Path, PathBuf};

pub(in crate::ui) struct WineInstallerState {
    pub window_id: WindowId,
    pub focus: FocusHandle,
    return_focus: Option<FocusHandle>,
    pub prefixes: Vec<WinePrefix>,
    pub selected_prefix: Option<PathBuf>,
    pub runners: Vec<WineRunner>,
    pub selected_runner: Option<PathBuf>,
    pub tool_status: WineToolStatus,
    pub new_prefix_open: bool,
    pub new_prefix_name: String,
    pub installer_path: Option<PathBuf>,
    pub auto_sync: bool,
    pub running: bool,
    pub syncing: bool,
    pub probing: bool,
    pub active_tool_label: Option<String>,
    pub status_ok: Option<String>,
    pub error: Option<String>,
    pub outcome: Option<InstallOutcome>,
    pub probe_results: Vec<Vst3ProbeItem>,
    pub scroll: ScrollHandle,
    pub results_scroll: ScrollHandle,
    picker_task: Option<Task<()>>,
    run_task: Option<Task<()>>,
    env_task: Option<Task<()>>,
}

impl WineInstallerState {
    pub(in crate::ui) fn is_busy(&self) -> bool {
        self.running || self.syncing || self.probing || self.active_tool_label.is_some()
    }

    pub(in crate::ui) fn selected_index(&self) -> Option<usize> {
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
        .is_some_and(|ext| {
            ext.eq_ignore_ascii_case("exe")
                || ext.eq_ignore_ascii_case("msi")
                || ext.eq_ignore_ascii_case("vst3")
        })
}

fn cached_error_probes() -> Vec<Vst3ProbeItem> {
    scan::recent_errors()
        .into_iter()
        .map(|(bundle, detail)| Vst3ProbeItem {
            name: bundle
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("VST3")
                .to_owned(),
            bundle,
            bridged: true,
            ok: false,
            detail,
        })
        .collect()
}

impl DawApp {
    pub(in crate::ui) fn open_wine_installer(
        &mut self,
        initial_installer: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let lang = active_language();
        let initial_error = initial_installer.as_ref().and_then(|path| {
            if !path.exists() {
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

        let env_work = cx.background_spawn(async move {
            (
                installer::detect_tool_status(),
                installer::discover_runners(),
            )
        });
        let env_task = Some(cx.spawn(async move |this, cx| {
            let (status, runners) = env_work.await;
            let _ = this.update(cx, |this, cx| {
                if let Some(state) = this.wine_installer.as_mut() {
                    state.env_task = None;
                    state.tool_status = status;
                    state.runners = runners;
                }
                cx.notify();
            });
        }));

        self.wine_installer = Some(WineInstallerState {
            window_id: window.window_handle().window_id(),
            focus,
            return_focus,
            prefixes,
            selected_prefix,
            runners: Vec::new(),
            selected_runner: None,
            tool_status: WineToolStatus::default(),
            new_prefix_open: false,
            new_prefix_name: String::new(),
            installer_path: valid_initial,
            auto_sync: true,
            running: false,
            syncing: false,
            probing: false,
            active_tool_label: None,
            status_ok: None,
            error: initial_error.or_else(|| {
                (!cfg!(target_os = "linux")).then(|| tr(lang, "wine.linux_only").to_string())
            }),
            outcome: None,
            probe_results: cached_error_probes(),
            scroll: ScrollHandle::new(),
            results_scroll: ScrollHandle::new(),
            picker_task: None,
            run_task: None,
            env_task,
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

    pub(in crate::ui) fn pick_wine_vst3_bundle(&mut self, cx: &mut Context<Self>) {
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
            prompt: Some(tr(active_language(), "wine.prompt_vst3").into()),
        });
        state.picker_task = Some(cx.spawn(async move |this, cx| {
            let result = prompt.await;
            let _ = this.update(cx, |this, cx| {
                if let Some(state) = this.wine_installer.as_mut() {
                    state.picker_task = None;
                    if let Ok(Ok(Some(paths))) = result
                        && let Some(bundle) = paths.into_iter().next()
                    {
                        if is_supported_installer(&bundle) {
                            state.installer_path = Some(bundle);
                            state.error = None;
                            state.outcome = None;
                            state.status_ok = None;
                        } else {
                            state.error =
                                Some(tr(active_language(), "wine.invalid_ext").to_string());
                        }
                    }
                }
                cx.notify();
            });
        }));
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
        if state.new_prefix_open {
            match key {
                "escape" => {
                    if let Some(state) = self.wine_installer.as_mut() {
                        state.new_prefix_open = false;
                        state.new_prefix_name.clear();
                    }
                    cx.stop_propagation();
                    cx.notify();
                    return true;
                }
                "enter" => {
                    self.create_new_wine_prefix(cx);
                    cx.stop_propagation();
                    return true;
                }
                "backspace" => {
                    if let Some(state) = self.wine_installer.as_mut() {
                        state.new_prefix_name.pop();
                    }
                    cx.stop_propagation();
                    cx.notify();
                    return true;
                }
                _ => {
                    if let Some(ch) = &event.keystroke.key_char
                        && !ch.is_empty()
                        && ch.chars().all(|c| !c.is_control())
                    {
                        if let Some(state) = self.wine_installer.as_mut()
                            && state.new_prefix_name.len() < 40
                        {
                            state.new_prefix_name.push_str(ch);
                        }
                        cx.stop_propagation();
                        cx.notify();
                        return true;
                    }
                    return false;
                }
            }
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
