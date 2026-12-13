//! Async execution of Wine installers, yabridge sync, and live VST3 plugin probing.
use crate::audio::vst3::installer::{self, InstallOutcome, Vst3ProbeItem};
use crate::ui::DawApp;
use crate::ui::i18n::{active_language, tr, tr_fmt};
use gpui::{AppContext, Context};
use std::path::{Path, PathBuf};

fn format_plugin_list(plugins: &[String]) -> String {
    if plugins.len() <= 4 {
        return plugins.join(", ");
    }
    let shown = plugins[..4].join(", ");
    format!("{shown} (+{})", plugins.len() - 4)
}

impl DawApp {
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
        let runner = state.selected_runner.clone();
        state.running = true;
        state.error = None;
        state.status_ok = None;
        state.outcome = None;
        state.probe_results.clear();
        self.status_message = tr(active_language(), "wine.running").into();
        cx.notify();

        let prefix_for_task = prefix.clone();
        let work = cx.background_spawn(async move {
            installer::run_installer(
                &prefix_for_task,
                &installer_path,
                runner.as_deref(),
                auto_sync,
            )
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
                    let failed = outcome.probe_results.iter().filter(|p| !p.ok).count();
                    state.probe_results = outcome.probe_results.clone();
                    if failed > 0 {
                        let err = tr_fmt(
                            lang,
                            "wine.probe_failed_count",
                            &[("count", &failed.to_string())],
                        );
                        state.error = Some(err.clone());
                        self.status_message = err;
                    } else {
                        state.status_ok = Some(summary.clone());
                        self.status_message = summary;
                    }
                    state.outcome = Some(outcome);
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

    pub(in crate::ui) fn run_wine_prefix_probe(&mut self, cx: &mut Context<Self>) {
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
        state.probing = true;
        state.error = None;
        state.status_ok = None;
        state.probe_results.clear();
        self.status_message = tr(active_language(), "wine.probing").into();
        cx.notify();

        let prefix_for_task = prefix.clone();
        let work = cx.background_spawn(async move { installer::probe_prefix(&prefix_for_task) });
        if let Some(state) = self.wine_installer.as_mut() {
            state.run_task = Some(cx.spawn(async move |this, cx| {
                let items = work.await;
                let _ = this.update(cx, |this, cx| {
                    this.finish_wine_prefix_probe(&prefix, items, cx);
                });
            }));
        }
    }

    fn finish_wine_prefix_probe(
        &mut self,
        prefix: &Path,
        items: Vec<Vst3ProbeItem>,
        cx: &mut Context<Self>,
    ) {
        let lang = active_language();
        if let Some(state) = self.wine_installer.as_mut() {
            state.run_task = None;
            state.probing = false;
            if items.is_empty() {
                let prefix_name = installer::prefixes::friendly_prefix_name(prefix);
                let msg = tr_fmt(lang, "wine.probe_empty", &[("prefix", &prefix_name)]);
                state.error = Some(msg.clone());
                self.status_message = msg;
            } else {
                let total = items.len();
                let failed = items.iter().filter(|p| !p.ok).count();
                let passed = total - failed;
                state.probe_results = items;
                if failed > 0 {
                    let msg = tr_fmt(
                        lang,
                        "wine.probe_summary_fail",
                        &[("ok", &passed.to_string()), ("fail", &failed.to_string())],
                    );
                    state.error = Some(msg.clone());
                    self.status_message = msg;
                } else {
                    let msg = tr_fmt(
                        lang,
                        "wine.probe_summary_ok",
                        &[("count", &passed.to_string())],
                    );
                    state.status_ok = Some(msg.clone());
                    self.status_message = msg;
                }
                self.palette.request_plugin_rescan();
                self.scan_palette_plugins(cx);
            }
        }
        cx.notify();
    }

    pub(in crate::ui) fn create_new_wine_prefix(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.wine_installer.as_mut() else {
            return;
        };
        if state.is_busy() {
            return;
        }
        let raw_name = state.new_prefix_name.trim().to_string();
        let name = if raw_name.is_empty() {
            "vst-shared".to_string()
        } else {
            raw_name
        };
        let runner = state.selected_runner.clone();
        state.new_prefix_open = false;
        state.new_prefix_name.clear();
        state.active_tool_label = Some(format!("Creating prefix `{name}`…"));
        state.error = None;
        state.status_ok = None;
        self.status_message = format!("Creating Wine prefix {name}…");
        cx.notify();

        let work =
            cx.background_spawn(
                async move { installer::create_clean_prefix(&name, runner.as_deref()) },
            );
        if let Some(state) = self.wine_installer.as_mut() {
            state.run_task = Some(cx.spawn(async move |this, cx| {
                let result = work.await;
                let _ = this.update(cx, |this, cx| {
                    if let Some(state) = this.wine_installer.as_mut() {
                        state.run_task = None;
                        state.active_tool_label = None;
                        match result {
                            Ok(prefix) => {
                                let label = installer::prefixes::friendly_prefix_name(&prefix);
                                state.selected_prefix = Some(prefix);
                                let msg = tr_fmt(
                                    active_language(),
                                    "wine.prefix_created",
                                    &[("prefix", &label)],
                                );
                                state.status_ok = Some(msg.clone());
                                this.status_message = msg;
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

    pub(in crate::ui) fn run_winecfg_for_prefix(&mut self, cx: &mut Context<Self>) {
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
        let runner = state.selected_runner.clone();
        match installer::launch_winecfg(&prefix, runner.as_deref()) {
            Ok(msg) => {
                state.error = None;
                state.status_ok = Some(msg.clone());
                self.status_message = msg;
            }
            Err(err) => {
                state.error = Some(err.clone());
                self.status_message = err;
            }
        }
        cx.notify();
    }

    pub(in crate::ui) fn open_wine_vst3_folder(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.wine_installer.as_mut() else {
            return;
        };
        let Some(prefix) = state.selected_prefix.clone() else {
            state.error = Some(tr(active_language(), "wine.no_prefixes").to_string());
            cx.notify();
            return;
        };
        match installer::open_prefix_vst3_dir(&prefix) {
            Ok(dir) => {
                let msg = format!("Opened {}", dir.display());
                state.error = None;
                state.status_ok = Some(msg.clone());
                self.status_message = msg;
            }
            Err(err) => {
                state.error = Some(err.clone());
                self.status_message = err;
            }
        }
        cx.notify();
    }

    pub(in crate::ui) fn run_winetricks_verb(
        &mut self,
        verb: &'static str,
        cx: &mut Context<Self>,
    ) {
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
        let runner = state.selected_runner.clone();
        state.active_tool_label = Some(format!("winetricks -q {verb}…"));
        state.error = None;
        state.status_ok = None;
        self.status_message = format!("Running winetricks {verb}…");
        cx.notify();

        let work = cx.background_spawn(async move {
            installer::run_winetricks(&prefix, verb, runner.as_deref())
        });
        if let Some(state) = self.wine_installer.as_mut() {
            state.run_task = Some(cx.spawn(async move |this, cx| {
                let result = work.await;
                let _ = this.update(cx, |this, cx| {
                    if let Some(state) = this.wine_installer.as_mut() {
                        state.run_task = None;
                        state.active_tool_label = None;
                        match result {
                            Ok(msg) => {
                                state.status_ok = Some(msg.clone());
                                this.status_message = msg;
                            }
                            Err(err) => {
                                state.error = Some(err.clone());
                                this.status_message = err;
                            }
                        }
                    }
                    cx.notify();
                });
            }));
        }
    }

    pub(in crate::ui) fn run_webview2_install(&mut self, cx: &mut Context<Self>) {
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
        let runner = state.selected_runner.clone();
        state.active_tool_label = Some("Installing Microsoft Edge WebView2 Runtime…".into());
        state.error = None;
        state.status_ok = None;
        self.status_message = "Installing Microsoft Edge WebView2 Runtime…".into();
        cx.notify();

        let work =
            cx.background_spawn(
                async move { installer::install_webview2(&prefix, runner.as_deref()) },
            );
        if let Some(state) = self.wine_installer.as_mut() {
            state.run_task = Some(cx.spawn(async move |this, cx| {
                let result = work.await;
                let _ = this.update(cx, |this, cx| {
                    if let Some(state) = this.wine_installer.as_mut() {
                        state.run_task = None;
                        state.active_tool_label = None;
                        match result {
                            Ok(msg) => {
                                state.status_ok = Some(msg.clone());
                                this.status_message = msg;
                            }
                            Err(err) => {
                                state.error = Some(err.clone());
                                this.status_message = err;
                            }
                        }
                    }
                    cx.notify();
                });
            }));
        }
    }
}
