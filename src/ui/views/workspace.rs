//! Top Arrangement and bottom editor dock; the mixer fills the gap when detached.
use crate::ui::{
    CenterView, DawApp,
    components::{
        button::{led_dot, switch_text, view_switch},
        splitter::{SplitDrag, horizontal_splitter, vertical_splitter},
        window_frame::{
            module_container, module_titlebar, window_caption_button, window_controls_group,
        },
    },
    detached::DetachedModuleKind,
    piano_roll::RollAction,
    toolbar::ToolbarAction,
    workspace_focus::{BottomTab, Panel},
};
use gpui::{
    Context, FontWeight, IntoElement, MouseButton, MouseDownEvent, StyleRefinement, div,
    prelude::*, px, relative, rgb,
};

use std::{cell::Cell, rc::Rc};

const TEJER_MAX_FRACTION: f32 = 0.65;

impl DawApp {
    pub(super) fn workspace_with_explorer(
        &self,
        content: gpui::AnyElement,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let resizing = matches!(self.split_drag, Some(SplitDrag::Explorer { .. }));
        let on_right = self.workspace_presets.explorer_right;
        let show_panel =
            self.explorer.width > 0.0 && !self.is_module_detached(DetachedModuleKind::Explorer);
        let show_split =
            show_panel || (resizing && !self.is_module_detached(DetachedModuleKind::Explorer));

        let make_panel = || {
            let focused = self.workspace_focus.active == Panel::Explorer;
            module_container(&self.ds, focused)
                .w(px(self.explorer.width))
                .max_w(relative(0.48))
                .h_full()
                .flex_shrink_0()
                .flex()
                .flex_col()
                .child(
                    self.explorer
                        .view
                        .clone()
                        .cached(StyleRefinement::default().size_full()),
                )
        };
        let make_splitter = |cx: &mut Context<Self>| {
            vertical_splitter(&self.ds, resizing).on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, window, cx| {
                    this.split_drag = Some(SplitDrag::Explorer {
                        start_x: f32::from(event.position.x),
                        start_width: this.explorer.width,
                    });
                    window.focus(&this.focus_handle, cx);
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
        };

        let mut row = div()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .flex()
            .gap(px(3.0))
            .overflow_hidden();
        if !on_right {
            if show_panel {
                row = row.child(make_panel());
            }
            if show_split {
                row = row.child(make_splitter(cx));
            }
            row = row.child(content);
        } else {
            row = row.child(content);
            if show_split {
                row = row.child(make_splitter(cx));
            }
            if show_panel {
                row = row.child(make_panel());
            }
        }
        row
    }

    pub(super) fn render_arrangement_workspace(
        &self,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        self.render_arrangement_editors(cx)
    }

    fn render_arrangement_editors(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let instrument_open = self.editor_instrument_track().is_some();
        let mixer_open = self.center_view == crate::ui::CenterView::Mixer
            && !self.is_module_detached(DetachedModuleKind::Mixer);
        let fx_open = self.fx.width > 0.0 && !self.is_module_detached(DetachedModuleKind::Fx);
        let piano_roll_open = self.piano_roll.open && self.timeline.midi_clip.is_some();
        let active_tab = match self.workspace_focus.bottom_tab {
            BottomTab::Mixer if mixer_open => BottomTab::Mixer,
            BottomTab::Instrument if instrument_open => BottomTab::Instrument,
            BottomTab::PianoRoll if piano_roll_open || self.piano_roll_window.is_some() => {
                BottomTab::PianoRoll
            }
            BottomTab::Fx if fx_open => BottomTab::Fx,
            _ => {
                if fx_open {
                    BottomTab::Fx
                } else if mixer_open {
                    BottomTab::Mixer
                } else if instrument_open {
                    BottomTab::Instrument
                } else {
                    BottomTab::PianoRoll
                }
            }
        };
        let tejer_open = self.fx.tejer.is_some_and(|target| {
            self.tracks
                .get(self.cursor_row)
                .is_some_and(|track| track.id == target.track)
        });
        let instrument_showing =
            instrument_open && active_tab == BottomTab::Instrument && !self.instrument_detached();
        let clip_panel = if tejer_open {
            Some((
                "WEAVE EQ",
                self.render_tejer_selector(self.cursor_row, cx)
                    .into_any_element(),
            ))
        } else if instrument_showing {
            None
        } else {
            self.shown_sample().map(|clip| {
                (
                    "AUDIO CLIP",
                    self.render_sample_editor(clip, cx).into_any_element(),
                )
            })
        };
        let editor_open = mixer_open
            || instrument_open
            || fx_open
            || (piano_roll_open || self.piano_roll_window.is_some());
        let dragging_split = matches!(self.split_drag, Some(SplitDrag::WorkspaceVertical { .. }));
        let ratio = self.workspace_split_ratio;
        let arr_focused = self.workspace_focus.active == Panel::Arrangement;
        let arr_subtitle = if let Some(track) = self.tracks.get(self.cursor_row) {
            Some(
                format!(
                    "{} tracks · Track {}: {}",
                    self.tracks.len(),
                    self.cursor_row + 1,
                    track.name
                )
                .into(),
            )
        } else {
            Some("Empty".into())
        };
        let arr_titlebar = module_titlebar(
            &self.ds,
            "ARRANGEMENT",
            arr_subtitle,
            arr_focused,
            self.ds.accent,
        )
        .child(window_controls_group(
            None,
            Some(
                window_caption_button(
                    &self.ds,
                    "arr-maximize",
                    "⤢",
                    "Maximize Arrangement (F11)",
                    false,
                    self.ds.accent,
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, window, cx| {
                        this.workspace_focus.active = Panel::Arrangement;
                        this.toggle_workspace_focus(window, cx);
                        cx.stop_propagation();
                        cx.notify();
                    }),
                )
                .into_any_element(),
            ),
            None,
        ));

        div()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .flex()
            .flex_col()
            .overflow_hidden()
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .min_w_0()
                    .when(editor_open, |top| {
                        top.flex_basis(relative(ratio))
                            .flex_grow_0()
                            .flex_shrink_0()
                    })
                    .when_some(clip_panel, |row, (label, panel)| {
                        row.child(
                            module_container(&self.ds, false)
                                .w(relative(0.44))
                                .when_some(
                                    self.fx.tejer_width.filter(|_| tejer_open),
                                    |el, width| el.w(px(width)).max_w(relative(TEJER_MAX_FRACTION)),
                                )
                                .min_w_0()
                                .h_full()
                                .flex_shrink_0()
                                .flex()
                                .flex_col()
                                .child(
                                    module_titlebar(&self.ds, label, None, false, self.ds.cyan)
                                        .child(window_controls_group(
                                            None,
                                            None,
                                            Some(
                                                window_caption_button(
                                                    &self.ds,
                                                    "clip-side-close",
                                                    "×",
                                                    "Close editor",
                                                    false,
                                                    self.ds.danger,
                                                )
                                                .on_mouse_down(
                                                    MouseButton::Left,
                                                    cx.listener(move |this, _, _, cx| {
                                                        if tejer_open {
                                                            this.fx.tejer = None;
                                                            this.fx.cut_draft = None;
                                                        } else {
                                                            this.timeline.focused_audio = None;
                                                            this.timeline.sample_editor.silence();
                                                        }
                                                        cx.stop_propagation();
                                                        cx.notify();
                                                    }),
                                                )
                                                .into_any_element(),
                                            ),
                                        )),
                                )
                                .child(div().flex_1().min_h_0().overflow_hidden().child(panel)),
                        )
                    })
                    .when(tejer_open, |row| {
                        let sizes = Rc::new(Cell::new((0.0, 0.0)));
                        let measured = sizes.clone();
                        let active = matches!(self.split_drag, Some(SplitDrag::Tejer { .. }));
                        row.on_children_prepainted(move |bounds, _, _| {
                            if let (Some(editor), Some(arrangement)) =
                                (bounds.first(), bounds.last())
                            {
                                let total = f32::from(arrangement.right() - editor.left());
                                measured.set((
                                    f32::from(editor.size.width),
                                    total * TEJER_MAX_FRACTION,
                                ));
                            }
                        })
                        .child(
                            vertical_splitter(&self.ds, active).on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                                    if event.click_count == 2 {
                                        this.fx.tejer_width = None;
                                        this.split_drag = None;
                                    } else {
                                        let (start_width, max_width) = sizes.get();
                                        if max_width > 0.0 {
                                            this.split_drag = Some(SplitDrag::Tejer {
                                                start_x: f32::from(event.position.x),
                                                start_width,
                                                max_width,
                                            });
                                        }
                                    }
                                    cx.stop_propagation();
                                    cx.notify();
                                }),
                            ),
                        )
                    })
                    .child(
                        module_container(&self.ds, arr_focused)
                            .flex_1()
                            .min_w_0()
                            .min_h_0()
                            .flex()
                            .flex_col()
                            .capture_any_mouse_down(cx.listener(|this, _, window, cx| {
                                this.workspace_focus.active = Panel::Arrangement;
                                window.focus(&this.focus_handle, cx);
                                this.sync_midi_focus();
                            }))
                            .child(arr_titlebar)
                            .child(self.render_arrangement(cx)),
                    ),
            )
            .when(editor_open, |workspace| {
                let ds = &self.ds;
                let has_instrument = self.editor_instrument_track().is_some()
                    || self
                        .tracks
                        .get(self.cursor_row)
                        .is_some_and(|t| t.instrument.is_some());
                let active_dock_panel = match active_tab {
                    BottomTab::Mixer => Panel::Center,
                    BottomTab::Instrument => Panel::Instrument,
                    BottomTab::Fx => Panel::Fx,
                    BottomTab::PianoRoll => Panel::PianoRoll,
                };
                let dock_focused = self.workspace_focus.active == active_dock_panel;
                let fx_count = if self.fx.master_focus {
                    self.master_chain.nodes().len()
                } else {
                    self.tracks
                        .get(self.cursor_row)
                        .map_or(0, |t| t.chain.nodes().len())
                };
                let fx_label = if fx_count > 0 {
                    format!("FX Rack ({fx_count})")
                } else {
                    "FX Rack".into()
                };
                let dock_tab = |id: &'static str, label: String, active: bool, accent: u32| {
                    view_switch(ds, active, accent)
                        .id(id)
                        .h(px(22.0))
                        .px(px(10.0))
                        .gap(px(5.0))
                        .text_size(px(10.5))
                        .font_weight(if active {
                            FontWeight::BOLD
                        } else {
                            FontWeight::MEDIUM
                        })
                        .text_color(rgb(switch_text(ds, active)))
                        .when(active, |el| {
                            el.child(led_dot(
                                if ds.sevenpitch() { ds.orange } else { accent },
                                4.5,
                                !ds.sevenpitch(),
                            ))
                        })
                        .child(label)
                };
                let tab_detached = match active_tab {
                    BottomTab::PianoRoll => self.piano_roll_window.is_some(),
                    BottomTab::Instrument => self.instrument_detached(),
                    BottomTab::Fx => self.is_module_detached(DetachedModuleKind::Fx),
                    BottomTab::Mixer => self.is_module_detached(DetachedModuleKind::Mixer),
                };
                let dock_header = div()
                    .h(px(30.0))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px(px(8.0))
                    .bg(rgb(ds.panel_dark))
                    .border_b_1()
                    .border_color(rgb(ds.module_border()))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(
                                dock_tab(
                                    "dock-tab-roll",
                                    "Piano Roll".into(),
                                    active_tab == BottomTab::PianoRoll,
                                    ds.accent,
                                )
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, window, cx| {
                                        this.set_center_view(CenterView::Arrangement);
                                        this.workspace_focus.bottom_tab = BottomTab::PianoRoll;
                                        this.workspace_focus.active = Panel::PianoRoll;
                                        this.sync_midi_focus();
                                        if !this.piano_roll.open {
                                            this.execute_toolbar_action(
                                                ToolbarAction::OpenPianoRoll,
                                                window,
                                                cx,
                                            );
                                        }
                                        cx.stop_propagation();
                                        cx.notify();
                                    }),
                                ),
                            )
                            .when(has_instrument, |tabs| {
                                tabs.child(
                                    dock_tab(
                                        "dock-tab-instrument",
                                        "Instrument".into(),
                                        active_tab == BottomTab::Instrument,
                                        ds.accent,
                                    )
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|this, _, window, cx| {
                                            this.set_center_view(CenterView::Arrangement);
                                            if let Some(track) = this
                                                .tracks
                                                .get(this.cursor_row)
                                                .filter(|t| t.instrument.is_some())
                                            {
                                                this.fx.editor_track = Some(track.id);
                                            }
                                            this.workspace_focus.bottom_tab = BottomTab::Instrument;
                                            this.workspace_focus.active = Panel::Instrument;
                                            this.sync_midi_focus();
                                            window.focus(&this.focus_handle, cx);
                                            cx.stop_propagation();
                                            cx.notify();
                                        }),
                                    ),
                                )
                            })
                            .child(
                                dock_tab(
                                    "dock-tab-fx",
                                    fx_label,
                                    active_tab == BottomTab::Fx,
                                    ds.cyan,
                                )
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, window, cx| {
                                        if this.is_module_detached(DetachedModuleKind::Fx) {
                                            this.toggle_detached_module(DetachedModuleKind::Fx, cx);
                                        }
                                        this.show_fx();
                                        window.focus(&this.focus_handle, cx);
                                        cx.stop_propagation();
                                        cx.notify();
                                    }),
                                ),
                            )
                            .child(
                                dock_tab(
                                    "dock-tab-mixer",
                                    "Mixer".into(),
                                    active_tab == BottomTab::Mixer,
                                    ds.cyan,
                                )
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, window, cx| {
                                        if this.is_module_detached(DetachedModuleKind::Mixer) {
                                            this.toggle_detached_module(
                                                DetachedModuleKind::Mixer,
                                                cx,
                                            );
                                        }
                                        this.set_center_view(CenterView::Mixer);
                                        this.workspace_focus.bottom_tab = BottomTab::Mixer;
                                        this.workspace_focus.active = Panel::Center;
                                        this.sync_midi_focus();
                                        window.focus(&this.focus_handle, cx);
                                        cx.stop_propagation();
                                        cx.notify();
                                    }),
                                ),
                            ),
                    )
                    .child(window_controls_group(
                        Some(
                            window_caption_button(
                                ds,
                                "dock-detach",
                                if tab_detached { "↙" } else { "↗" },
                                if tab_detached {
                                    "Dock module back in place"
                                } else {
                                    "Detach module into a separate window"
                                },
                                tab_detached,
                                ds.cyan,
                            )
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, _, cx| {
                                    match active_tab {
                                        BottomTab::PianoRoll => {
                                            this.toggle_piano_roll_window(cx);
                                        }
                                        BottomTab::Instrument => {
                                            this.toggle_instrument_window(cx);
                                        }
                                        BottomTab::Fx => {
                                            this.toggle_detached_module(DetachedModuleKind::Fx, cx);
                                        }
                                        BottomTab::Mixer => {
                                            this.toggle_detached_module(
                                                DetachedModuleKind::Mixer,
                                                cx,
                                            );
                                        }
                                    }
                                    this.sync_bottom_tab_after_close();
                                    cx.stop_propagation();
                                    cx.notify();
                                }),
                            )
                            .into_any_element(),
                        ),
                        Some(
                            window_caption_button(
                                ds,
                                "dock-expand",
                                "⤢",
                                "Maximize module (F11)",
                                false,
                                ds.accent,
                            )
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, window, cx| {
                                    this.workspace_focus.active = active_dock_panel;
                                    this.toggle_workspace_focus(window, cx);
                                    cx.stop_propagation();
                                    cx.notify();
                                }),
                            )
                            .into_any_element(),
                        ),
                        Some(
                            window_caption_button(
                                ds,
                                "dock-close",
                                "×",
                                "Close active module",
                                false,
                                ds.danger,
                            )
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, _, cx| {
                                    match active_tab {
                                        BottomTab::Mixer => {
                                            this.set_center_view(CenterView::Arrangement);
                                        }
                                        BottomTab::Instrument => {
                                            this.fx.editor_track = None;
                                        }
                                        BottomTab::Fx => {
                                            this.close_fx_dock();
                                        }
                                        BottomTab::PianoRoll => {
                                            this.piano_roll.open = false;
                                        }
                                    }
                                    this.sync_bottom_tab_after_close();
                                    this.workspace_focus.active = Panel::Arrangement;
                                    cx.stop_propagation();
                                    cx.notify();
                                }),
                            )
                            .into_any_element(),
                        ),
                    ));
                let bottom = match active_tab {
                    BottomTab::Mixer => self.render_mixer(cx).into_any_element(),
                    BottomTab::Instrument => {
                        if self.instrument_detached() {
                            self.render_instrument_placeholder(cx).into_any_element()
                        } else {
                            self.render_instrument(cx).into_any_element()
                        }
                    }
                    BottomTab::Fx => self.render_fx_rack(cx).into_any_element(),
                    BottomTab::PianoRoll => {
                        if self.piano_roll_window.is_some() {
                            self.render_mixer_dock(cx).into_any_element()
                        } else {
                            self.render_piano_roll(&self.piano_roll_focus, cx)
                                .into_any_element()
                        }
                    }
                };
                workspace
                    .child(
                        horizontal_splitter(&self.ds, dragging_split)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, event: &MouseDownEvent, _, cx| {
                                    this.split_drag = Some(SplitDrag::WorkspaceVertical {
                                        start_y: f32::from(event.position.y),
                                        start_ratio: this.workspace_split_ratio,
                                    });
                                    cx.stop_propagation();
                                    cx.notify();
                                }),
                            )
                            .on_mouse_down(
                                MouseButton::Right,
                                cx.listener(|this, _, _, cx| {
                                    this.workspace_split_ratio = 0.38;
                                    this.status_message = "Arrangement / Editor split reset".into();
                                    cx.stop_propagation();
                                    cx.notify();
                                }),
                            ),
                    )
                    .child(
                        module_container(&self.ds, dock_focused)
                            .flex_1()
                            .min_h_0()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(dock_header)
                            .capture_any_mouse_down(cx.listener(move |this, _, window, cx| {
                                this.workspace_focus.active = active_dock_panel;
                                if matches!(
                                    active_tab,
                                    BottomTab::Mixer | BottomTab::Instrument | BottomTab::Fx
                                ) {
                                    window.focus(&this.focus_handle, cx);
                                    this.sync_midi_focus();
                                }
                            }))
                            .child(bottom),
                    )
            })
    }

    fn render_mixer_dock(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(
                div()
                    .h(px(28.0))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px_2()
                    .bg(rgb(self.ds.panel_dark))
                    .text_size(px(11.0))
                    .child("Mixer · Piano Roll in detached window")
                    .child(self.roll_button(
                        "Dock piano roll",
                        false,
                        RollAction::ToggleWindow,
                        cx,
                    )),
            )
            .child(self.render_mixer(cx))
    }
}
