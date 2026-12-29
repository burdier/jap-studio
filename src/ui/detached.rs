//! Detached windows for components with audio output (plugin-editor style).
//! The window only presents UI and forwards input; state and audio stay in `DawApp`.
use super::DawApp;
use gpui::{
    App, Context, Entity, FocusHandle, IntoElement, KeyDownEvent, KeyUpEvent, MouseButton, Render,
    Subscription, Window, WindowHandle, div, prelude::*, px, rgb,
};

/// Root view of a detached instrument window.
pub(super) struct DetachedPanel {
    app: Entity<DawApp>,
    focus_handle: FocusHandle,
    _observe_app: Subscription,
    repaint: super::repaint::Repaint,
}

impl DetachedPanel {
    fn new(app: Entity<DawApp>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus_handle = cx.focus_handle();
        window.focus(&focus_handle, cx);
        // When closing the window by any means, the component re-docks.
        let weak = app.downgrade();
        cx.on_release(move |_, cx| {
            weak.update(cx, |app, cx| {
                app.instrument_window = None;
                app.all_notes_off();
                cx.notify();
            })
            .ok();
        })
        .detach();
        Self {
            repaint: Default::default(),
            _observe_app: cx.observe(&app, |_, _, cx| cx.notify()),
            app,
            focus_handle,
        }
    }
}

impl Render for DetachedPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let start = std::time::Instant::now();
        let client = crate::ui::window_frame::draws_controls(window);
        let (content, ds, rem_size, title, refresh) = self.app.update(cx, |app, cx| {
            app.poll_live_midi();
            let panel_inst = app.active_panel_instrument();
            if !panel_inst
                .is_some_and(|id| app.is_sampler_id(id) || app.is_vst_id(id) || app.is_synth_id(id))
            {
                app.instrument.request_resources();
            }
            let piano_loading = app.poll_piano_resources(cx);
            (
                app.render_instrument(cx).into_any_element(),
                app.ds.clone(),
                app.ds.rem_size(),
                format!("Jap Studio · {}", app.active_instrument_name()),
                {
                    let moving = piano_loading
                        || app.instrument.is_running()
                        || app.sampler.clip_playing()
                        || app.vst.clip_playing()
                        || app.synth.active_note_count() > 0
                        || app.synth_ui.scope_active();
                    moving.then(|| app.repaint_delay(window, true))
                },
            )
        });
        window.set_rem_size(px(rem_size));
        if let Some(delay) = refresh {
            self.repaint.request(
                window,
                cx,
                start + delay,
                |view| &mut view.repaint,
                |view, cx| {
                    view.app.update(cx, |app, cx| {
                        let changed = app.poll_live_midi();
                        if changed {
                            cx.notify();
                        }
                        changed
                    })
                },
            );
        }
        div()
            .id("hay-detached-instrument")
            .track_focus(&self.focus_handle)
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(ds.bg))
            .text_color(rgb(ds.text))
            .font_family("monospace")
            .when(client, |root| {
                root.border_1()
                    .border_color(rgb(ds.frame_border()))
                    .child(super::views::chrome::detached_titlebar(&ds, title))
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    window.focus(&this.focus_handle, cx);
                }),
            )
            .capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if this.app.read(cx).synth_ui.lab_browser.searching(window, cx) {
                    return;
                }
                let workspace_handled = this
                    .app
                    .update(cx, |app, cx| app.workspace_key(event, window, cx));
                if workspace_handled {
                    cx.stop_propagation();
                    cx.notify();
                    return;
                }
                if this.focus_handle.is_focused(window)
                    || this.app.read(cx).synth_ui.lab_browser.focused(window)
                {
                    let handled = this.app.update(cx, |app, cx| {
                        app.focus_midi_instrument();
                        let handled = app.handle_performance_key(event);
                        if handled {
                            cx.notify();
                        }
                        handled
                    });
                    if handled {
                        cx.stop_propagation();
                    }
                }
            }))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if this.app.read(cx).synth_ui.lab_browser.searching(window, cx) {
                    return;
                }
                this.app.update(cx, |app, cx| {
                    app.focus_midi_instrument();
                    app.handle_detached_key(event);
                    cx.notify();
                });
            }))
            .on_key_up(cx.listener(|this, event: &KeyUpEvent, _, cx| {
                this.app.update(cx, |app, cx| {
                    app.handle_key_up(event);
                    cx.notify();
                });
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.app.update(cx, |app, cx| {
                        app.release_mouse_note();
                        cx.notify();
                    });
                }),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.app.update(cx, |app, cx| {
                        app.release_mouse_note();
                        cx.notify();
                    });
                }),
            )
            .child(div().flex_1().min_h_0().w_full().child(content))
            .when(client, |root| root.children(DawApp::window_resize_edges()))
    }
}

impl DawApp {
    pub(super) fn instrument_detached(&self) -> bool {
        self.instrument_window.is_some()
    }

    /// Global undo/redo shortcuts shared across detached windows.
    pub(super) fn handle_global_undo_key(&mut self, event: &KeyDownEvent) -> bool {
        if event.is_held {
            return false;
        }
        let mods = event.keystroke.modifiers;
        if !(mods.control || mods.platform) || mods.alt {
            return false;
        }
        match event.keystroke.key.to_ascii_lowercase().as_str() {
            "z" if !mods.shift => {
                self.undo_project();
                true
            }
            "z" if mods.shift => {
                self.redo_project();
                true
            }
            "y" if !mods.shift => {
                self.redo_project();
                true
            }
            _ => false,
        }
    }

    /// Detached window shares transport and Undo/Redo; Esc keeps note release.
    pub(super) fn handle_detached_key(&mut self, event: &KeyDownEvent) {
        if self.handle_global_undo_key(event) {
            return;
        }
        if self.handle_performance_key(event) {
            return;
        }
        let key = event
            .keystroke
            .key_char
            .as_deref()
            .unwrap_or(&event.keystroke.key);
        if key == "escape" {
            self.synth_ui.knob_mod_menu = None;
            self.synth_ui.armed_mod_source = None;
            self.all_notes_off();
        }
    }

    /// Handles window requests triggered from keyboard commands (`:detach`, `:dock`).
    pub(super) fn sync_windows(&mut self, cx: &mut Context<Self>) {
        match self.window_request.take() {
            Some(true) if !self.instrument_detached() => self.toggle_instrument_window(cx),
            Some(false) if self.instrument_detached() => self.toggle_instrument_window(cx),
            _ => {}
        }
    }

    pub(super) fn toggle_instrument_window(&mut self, cx: &mut Context<Self>) {
        if let Some(handle) = self.instrument_window.take() {
            // Close outside the active event; on_release will no longer find the handle.
            cx.defer(move |cx| close(handle, cx));
            self.status_message = "Instrument docked".into();
            return;
        }
        if self.vst_selected() {
            if let Some(track) = self.tracks.get(self.cursor_row) {
                self.open_track_instrument(track.id);
            }
            return;
        }
        // `open_window` renders the new window immediately and it reads `DawApp`:
        // it must be called outside any `DawApp` `update`.
        let app = cx.entity();
        cx.defer(move |cx| open_instrument_window(app, cx));
    }
}

fn open_instrument_window(app: Entity<DawApp>, cx: &mut App) {
    if app.read(cx).instrument_window.is_some() {
        return;
    }
    let name = app.read(cx).active_instrument_name().to_string();
    let panel_app = app.clone();
    let opened = cx.open_window(
        super::window_frame::options(name.clone(), 900.0, 640.0, cx),
        |window, cx| {
            let panel = cx.new(|cx| DetachedPanel::new(panel_app, window, cx));
            cx.new(|cx| gpui::base::Root::new(panel, window, cx))
        },
    );
    app.update(cx, |this, cx| {
        match opened {
            Ok(handle) => {
                this.instrument_window = Some(handle);
                this.status_message = format!("{name} in detached window");
            }
            Err(error) => this.status_message = format!("Could not open window: {error}"),
        }
        cx.notify();
    });
}

fn close(handle: WindowHandle<gpui::base::Root>, cx: &mut App) {
    handle
        .update(cx, |_, window, _| window.remove_window())
        .ok();
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(in crate::ui) enum DetachedModuleKind {
    Explorer,
    Fx,
    Mixer,
    Drums,
}

impl DetachedModuleKind {
    pub(in crate::ui) fn label(self) -> &'static str {
        match self {
            Self::Explorer => "Explorer",
            Self::Fx => "FX Rack",
            Self::Mixer => "Mixer",
            Self::Drums => "Drums",
        }
    }

    fn default_size(self) -> (f32, f32) {
        match self {
            Self::Explorer => (420.0, 680.0),
            Self::Fx => (1160.0, 420.0),
            Self::Mixer => (1080.0, 460.0),
            Self::Drums => (960.0, 620.0),
        }
    }
}

/// Reusable standalone window for Explorer, FX Rack, Mixer, or Drums.
pub(super) struct DetachedModule {
    app: Entity<DawApp>,
    kind: DetachedModuleKind,
    focus_handle: FocusHandle,
    _observe_app: Subscription,
    repaint: super::repaint::Repaint,
}

impl DetachedModule {
    fn new(
        app: Entity<DawApp>,
        kind: DetachedModuleKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus_handle = cx.focus_handle();
        window.focus(&focus_handle, cx);
        let weak = app.downgrade();
        cx.on_release(move |_, cx| {
            weak.update(cx, |app, cx| {
                app.detached_windows.remove(&kind);
                app.status_message = format!("{} docked", kind.label());
                cx.notify();
            })
            .ok();
        })
        .detach();
        Self {
            repaint: Default::default(),
            _observe_app: cx.observe(&app, |_, _, cx| cx.notify()),
            app,
            kind,
            focus_handle,
        }
    }
}

impl Render for DetachedModule {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let kind = self.kind;
        let start = std::time::Instant::now();
        let client = crate::ui::window_frame::draws_controls(window);
        let (content, ds, rem_size, refresh) = self.app.update(cx, |app, cx| {
            app.poll_live_midi();
            if kind == DetachedModuleKind::Fx {
                app.sync_fx(window, cx);
                app.poll_fx_analyzers();
                app.poll_fx_levels();
            } else if kind == DetachedModuleKind::Explorer {
                app.sync_explorer(window, cx);
            } else if kind == DetachedModuleKind::Mixer {
                if let Some(player) = &mut app.player {
                    player.poll_master_meter(true);
                }
            }
            let content = match kind {
                DetachedModuleKind::Explorer => app
                    .explorer
                    .view
                    .clone()
                    .cached(gpui::StyleRefinement::default().size_full())
                    .into_any_element(),
                DetachedModuleKind::Fx => app.render_fx_rack(cx).into_any_element(),
                DetachedModuleKind::Mixer => app.render_mixer(cx).into_any_element(),
                DetachedModuleKind::Drums => app.render_pattern(cx).into_any_element(),
            };
            (
                content,
                app.ds.clone(),
                app.ds.rem_size(),
                app.player
                    .is_some()
                    .then(|| app.repaint_delay(window, true)),
            )
        });
        window.set_rem_size(px(rem_size));
        if let Some(delay) = refresh {
            self.repaint.request(
                window,
                cx,
                start + delay,
                |view| &mut view.repaint,
                |view, cx| {
                    view.app.update(cx, |app, cx| {
                        let changed = app.poll_live_midi();
                        if changed {
                            cx.notify();
                        }
                        changed
                    })
                },
            );
        }
        let title = format!("Jap Studio · {}", kind.label());
        div()
            .id(("hay-detached-module", kind as usize))
            .track_focus(&self.focus_handle)
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(ds.bg))
            .text_color(rgb(ds.text))
            .when(client, |root| {
                root.border_1()
                    .border_color(rgb(ds.frame_border()))
                    .child(super::views::chrome::detached_titlebar(&ds, title))
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    window.focus(&this.focus_handle, cx);
                }),
            )
            .capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                let handled = this.app.update(cx, |app, cx| {
                    if app.explorer_visible()
                        && app.explorer.view.read(cx).search_has_focus(window, cx)
                    {
                        return false;
                    }
                    if app.handle_global_undo_key(event) {
                        return true;
                    }
                    if app.workspace_key(event, window, cx) {
                        return true;
                    }
                    if app.handle_transport_key(event) {
                        return true;
                    }
                    false
                });
                if handled {
                    cx.stop_propagation();
                    cx.notify();
                }
            }))
            .on_mouse_move(cx.listener(|this, event: &gpui::MouseMoveEvent, _, cx| {
                this.app.update(cx, |app, cx| {
                    if app.update_drum_offset_drag(event)
                        || app.update_mixer_drag(
                            event.position.y,
                            event.dragging(),
                            event.modifiers.shift,
                        )
                    {
                        cx.notify();
                    }
                });
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.app.update(cx, |app, cx| {
                        app.mixer_drag = None;
                        app.release_mouse_note();
                        cx.notify();
                    });
                }),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.app.update(cx, |app, cx| {
                        app.mixer_drag = None;
                        app.release_mouse_note();
                        cx.notify();
                    });
                }),
            )
            .child(div().flex_1().min_h_0().w_full().child(content))
            .when(client, |root| root.children(DawApp::window_resize_edges()))
    }
}

impl DawApp {
    pub(in crate::ui) fn is_module_detached(&self, kind: DetachedModuleKind) -> bool {
        self.detached_windows.contains_key(&kind)
    }

    pub(in crate::ui) fn toggle_detached_module(
        &mut self,
        kind: DetachedModuleKind,
        cx: &mut Context<Self>,
    ) {
        if let Some(handle) = self.detached_windows.remove(&kind) {
            cx.defer(move |cx| close(handle, cx));
            self.status_message = format!("{} docked", kind.label());
            return;
        }
        let app = cx.entity();
        cx.defer(move |cx| open_module_window(app, kind, cx));
    }
}

fn open_module_window(app: Entity<DawApp>, kind: DetachedModuleKind, cx: &mut App) {
    if app.read(cx).detached_windows.contains_key(&kind) {
        return;
    }
    let (w, h) = kind.default_size();
    let title = format!("Jap Studio · {}", kind.label());
    let panel_app = app.clone();
    let opened = cx.open_window(
        super::window_frame::options(title, w, h, cx),
        |window, cx| {
            let panel = cx.new(|cx| DetachedModule::new(panel_app, kind, window, cx));
            cx.new(|cx| gpui::base::Root::new(panel, window, cx))
        },
    );
    app.update(cx, |this, cx| {
        match opened {
            Ok(handle) => {
                this.detached_windows.insert(kind, handle);
                this.status_message = format!("{} in detached window", kind.label());
            }
            Err(error) => {
                this.status_message = format!("Could not detach {}: {error}", kind.label());
            }
        }
        cx.notify();
    });
}
