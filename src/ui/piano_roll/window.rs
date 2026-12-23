//! The window presents the same editor and observes the same clip as the Arrangement.
use crate::ui::DawApp;
use gpui::{
    App, AppContext, Context, Entity, FocusHandle, IntoElement, Render, Subscription, Window,
    WindowHandle, div, prelude::*, px, rgb,
};

pub(in crate::ui) struct DetachedPianoRoll {
    app: Entity<DawApp>,
    focus_handle: FocusHandle,
    _observe_app: Subscription,
}

impl DetachedPianoRoll {
    fn new(app: Entity<DawApp>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus_handle = cx.focus_handle();
        window.focus(&focus_handle, cx);
        let weak = app.downgrade();
        let window_id = window.window_handle().window_id();
        cx.on_release(move |_, cx| {
            // Closing the system window returns the editor to the bottom panel with its selection.
            if let Some(app) = weak.upgrade() {
                app.update(cx, |app, cx| {
                    app.end_roll_drag();
                    app.release_chord_audition();
                    app.release_midi_chord_expander();
                    app.piano_roll_window = None;
                    if app
                        .action_form
                        .as_ref()
                        .is_some_and(|form| form.window_id == window_id)
                    {
                        app.action_form = None;
                    }
                    cx.notify();
                });
            }
        })
        .detach();
        Self {
            _observe_app: cx.observe(&app, |_, _, cx| cx.notify()),
            app,
            focus_handle,
        }
    }
}

impl Render for DetachedPianoRoll {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.app.update(cx, |app, cx| {
            app.tick_history(cx);
            app.sync_score(cx);
            window.set_rem_size(px(app.ds.rem_size()));
            app.sync_audio_selectors(window, cx);
            let content = app
                .render_piano_roll(&self.focus_handle, cx)
                .into_any_element();
            let form = app
                .action_form
                .as_ref()
                .filter(|form| form.window_id == window.window_handle().window_id())
                .map(|_| {
                    app.render_action_form(window.viewport_size(), cx)
                        .into_any_element()
                });
            let picker = app
                .toolbar_icons
                .picker_open
                .then(|| app.render_icon_picker_overlay(cx).into_any_element());
            let settings = app
                .settings
                .is_visible()
                .then(|| app.render_settings_overlay(window, cx).into_any_element());
            let command_bar = app
                .command_open
                .then(|| app.render_command_bar(cx).into_any_element());
            let client = crate::ui::window_frame::draws_controls(window);
            let ds = app.ds.clone();
            div()
                .relative()
                .size_full()
                .flex()
                .flex_col()
                .bg(rgb(ds.bg))
                .text_color(rgb(ds.text))
                .when(client, |root| {
                    root.border_1().border_color(rgb(ds.frame_border())).child(
                        crate::ui::views::chrome::detached_titlebar(&ds, "Jap Studio · Piano roll"),
                    )
                })
                .on_mouse_up(
                    gpui::MouseButton::Left,
                    cx.listener(|this, _, _, _| {
                        this.release_chord_audition();
                    }),
                )
                .on_mouse_up_out(
                    gpui::MouseButton::Left,
                    cx.listener(|this, _, _, _| {
                        this.release_chord_audition();
                    }),
                )
                .on_key_up(cx.listener(|this, event: &gpui::KeyUpEvent, _, cx| {
                    this.handle_key_up(event);
                    cx.notify();
                }))
                .child(div().flex_1().min_h_0().w_full().child(content))
                .children(picker)
                .children(settings)
                .children(form)
                .children(command_bar)
                .when(client, |root| root.children(DawApp::window_resize_edges()))
        })
    }
}

impl DawApp {
    pub(in crate::ui) fn toggle_piano_roll_window(&mut self, cx: &mut Context<Self>) {
        if let Some(handle) = self.piano_roll_window.take() {
            cx.defer(move |cx| close(handle, cx));
        } else if self.piano_roll.open && self.timeline.midi_clip.is_some() {
            // open_window draws immediately: we must exit DawApp's update first.
            let app = cx.entity();
            cx.defer(move |cx| open(app, cx));
        }
    }

    pub(in crate::ui) fn focus_piano_roll(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(handle) = self.piano_roll_window {
            cx.defer(move |cx| {
                if let Err(error) = handle.update(cx, |root, window, cx| {
                    window.activate_window();
                    if let Ok(panel) = root.view().clone().downcast::<DetachedPianoRoll>() {
                        let focus = panel.read(cx).focus_handle.clone();
                        window.focus(&focus, cx);
                    }
                }) {
                    eprintln!("Could not focus the piano roll: {error}");
                }
            });
        } else {
            self.reveal_piano_roll_tab();
            self.workspace_focus.active = crate::ui::workspace_focus::Panel::PianoRoll;
            self.sync_midi_focus();
            window.focus(&self.piano_roll_focus, cx);
        }
    }
}

fn open(app: Entity<DawApp>, cx: &mut App) {
    if app.read(cx).piano_roll_window.is_some() || !app.read(cx).piano_roll.open {
        return;
    }
    let panel_app = app.clone();
    let opened = cx.open_window(
        crate::ui::window_frame::options("Jap Studio · Piano roll", 1258.0, 654.0, cx),
        |window, cx| {
            let panel = cx.new(|cx| DetachedPianoRoll::new(panel_app, window, cx));
            cx.new(|cx| gpui::base::Root::new(panel, window, cx))
        },
    );
    app.update(cx, |app, cx| {
        match opened {
            Ok(handle) => app.piano_roll_window = Some(handle),
            Err(error) => app.status_message = format!("Could not detach the piano roll: {error}"),
        }
        cx.notify();
    });
}

fn close(handle: WindowHandle<gpui::base::Root>, cx: &mut App) {
    if let Err(error) = handle.update(cx, |_, window, _| window.remove_window()) {
        eprintln!("Could not close the piano roll window: {error}");
    }
}
