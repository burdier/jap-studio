use super::*;
use gpui::{PathPromptOptions, PromptLevel, Window};

impl DawApp {
    pub(in crate::ui) fn project_command(
        &mut self,
        command: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        match command.trim() {
            "project.save" => self.choose_project_save(false, cx),
            "project.save_as" => self.choose_project_save(true, cx),
            "project.reveal" => {
                if let Some(path) = &self.project.path {
                    cx.reveal_path(path);
                    self.status_message = path.display().to_string();
                } else {
                    self.status_message = "Save the project to reveal its location".into();
                }
            }
            "project.open" => self.confirm_project_open(None, window, cx),
            #[cfg(feature = "p2p")]
            "project.share" => self.share_project(window, cx),
            #[cfg(feature = "p2p")]
            "project.sync" => self.force_sync_shared_project(cx),
            #[cfg(feature = "p2p")]
            "project.join" => self.join_shared_project(cx),
            #[cfg(feature = "p2p")]
            "project.leave" => self.leave_shared_project(),
            #[cfg(feature = "p2p")]
            "project.identity" => self.open_identity_dialog(window, cx),
            _ => return false,
        }
        cx.notify();
        true
    }

    fn choose_project_save(&mut self, save_as: bool, cx: &mut Context<Self>) {
        if self.project.dialog.is_some() || self.project_busy() {
            return;
        }
        if !save_as {
            if let Some(path) = self.project.path.clone() {
                self.save_project_to(path, false, cx);
                return;
            }
        }
        let directory = self
            .project
            .path
            .as_ref()
            .and_then(|path| path.parent())
            .map(ToOwned::to_owned)
            .or_else(dirs::document_dir)
            .or_else(dirs::home_dir)
            .unwrap_or_else(|| PathBuf::from("."));
        let prompt = cx.prompt_for_new_path(&directory, Some("My project.loro"));
        self.project.dialog = Some(cx.spawn(async move |this, cx| {
            let result = prompt.await;
            let _ = this.update(cx, |this, cx| {
                this.project.dialog = None;
                match result {
                    Ok(Ok(Some(path))) => {
                        this.save_project_to(path, true, cx);
                    }
                    Ok(Ok(None)) => {}
                    _ => this.status_message = "Could not open save dialog".into(),
                }
                cx.notify();
            });
        }));
    }

    pub(in crate::ui) fn confirm_project_open(
        &mut self,
        target: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.project.dialog.is_some() || self.project_busy() {
            return;
        }
        self.project.checked = None;
        self.refresh_project_dirty();
        if !self.project.dirty {
            self.choose_project_open(target, cx);
            return;
        }
        let prompt = window.prompt(
            PromptLevel::Warning,
            "Unsaved changes",
            Some(
                "Save first to keep them. Opening will discard changes once the project is ready.",
            ),
            &["Cancel", "Save…", "Open and discard"],
            cx,
        );
        self.project.dialog = Some(cx.spawn(async move |this, cx| {
            let answer = prompt.await;
            let _ = this.update(cx, |this, cx| {
                this.project.dialog = None;
                match answer {
                    Ok(1) => this.choose_project_save(false, cx),
                    Ok(2) => this.choose_project_open(target, cx),
                    _ => {}
                }
                cx.notify();
            });
        }));
    }

    fn choose_project_open(&mut self, target: Option<PathBuf>, cx: &mut Context<Self>) {
        if let Some(path) = target {
            self.open_project_path(path, cx);
            return;
        }
        let prompt = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Open .loro project".into()),
        });
        self.project.dialog = Some(cx.spawn(async move |this, cx| {
            let result = prompt.await;
            let _ = this.update(cx, |this, cx| {
                this.project.dialog = None;
                match result {
                    Ok(Ok(Some(paths))) => {
                        if let Some(path) = paths.first() {
                            this.open_project_path(path.clone(), cx);
                        }
                    }
                    Ok(Ok(None)) => {}
                    _ => this.status_message = "Could not open project picker".into(),
                }
                cx.notify();
            });
        }));
    }

    pub(in crate::ui) fn guard_project_close(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.project_busy() || self.project.dialog.is_some() {
            return false;
        }
        self.project.checked = None;
        self.refresh_project_dirty();
        if !self.project.dirty {
            self.project
                .clear_session_autosave(&autosave::autosave_path());
            return true;
        }
        let prompt = window.prompt(
            PromptLevel::Warning,
            "Close with unsaved changes",
            None,
            &["Cancel", "Save…", "Close and discard"],
            cx,
        );
        let handle = window.window_handle();
        self.project.dialog = Some(cx.spawn(async move |this, cx| {
            let answer = prompt.await;
            let _ = this.update(cx, |this, cx| {
                this.project.dialog = None;
                if answer == Ok(1) {
                    this.choose_project_save(false, cx);
                } else if answer == Ok(2) {
                    this.project
                        .clear_session_autosave(&autosave::autosave_path());
                }
            });
            if answer == Ok(2) {
                let _ = handle.update(cx, |_, window, _| window.remove_window());
            }
        }));
        false
    }
}
