//! Editor shared between the Arrangement bottom panel and its detached window.
mod accent;
mod arp;
mod choices;
mod chord;
mod chord_sequence;
pub(super) mod control_lane;
pub(in crate::ui) mod grid;
pub(super) mod grid_background;
mod groove;
mod inspector;
mod mpe;
pub(super) mod note_frame;
mod operators;
pub(in crate::ui::views) mod playhead;
mod score;
mod toolbar;

use crate::ui::{
    DawApp,
    piano_roll::{RollAction, score::Mode},
    shortcuts::ShortcutAction,
};
use gpui::{
    Context, FocusHandle, IntoElement, KeyDownEvent, MouseButton, div, prelude::*, px, rgb,
};

impl DawApp {
    pub(in crate::ui) fn render_piano_roll(
        &self,
        focus: &FocusHandle,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let ds = &self.ds;
        let mode = self.piano_roll.score.mode;
        let clip = self.timeline.midi_clip.as_ref().expect("editor clip");
        let compact = self.piano_roll_window.is_none() && self.workspace_focus.expanded.is_none();
        let position = self.timeline.meter.position_label(self.piano_roll.cursor);
        let pass_badge = playhead::render_midi_pass_badge(
            ds,
            self.piano_roll.playback_clip(clip),
            self.timeline.visual_playhead(),
            self.timeline.clip_visual_playhead(clip),
        );
        let focus = focus.clone();
        div()
            .id("piano-roll-editor")
            .track_focus(&focus)
            .size_full()
            .min_h_0()
            .min_w_0()
            .overflow_hidden()
            .relative()
            .flex()
            .flex_col()
            .bg(rgb(ds.bg))
            .text_color(rgb(ds.text))
            .font_family("monospace")
            .capture_any_mouse_down(cx.listener(move |this, _, window, cx| {
                this.workspace_focus.active = crate::ui::workspace_focus::Panel::PianoRoll;
                this.sync_midi_focus();
                window.focus(&focus, cx);
            }))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, event: &gpui::MouseUpEvent, _, cx| {
                    if this.piano_roll.groove.dragging.is_some() {
                        this.finish_groove();
                        cx.notify();
                    }
                    if this.piano_roll.accent_drag.is_some() {
                        this.finish_dynamics();
                        cx.notify();
                    }
                    if this.piano_roll.keyboard_dragging
                        || this.piano_roll.audition_pitch().is_some()
                        || this.piano_roll.drag.is_some()
                        || this.piano_roll.pitch_drag.is_some()
                        || this.piano_roll.control_drag
                        || this.piano_roll.paint_stroke.is_some()
                        || this.piano_roll.ruler_drag
                    {
                        this.finish_roll_drag(event.position);
                        cx.notify();
                    }
                }),
            )
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, event: &gpui::MouseUpEvent, _, cx| {
                    if this.piano_roll.groove.dragging.is_some() {
                        this.finish_groove();
                        cx.notify();
                    }
                    if this.piano_roll.accent_drag.is_some() {
                        this.finish_dynamics();
                        cx.notify();
                    }
                    if this.piano_roll.keyboard_dragging
                        || this.piano_roll.audition_pitch().is_some()
                        || this.piano_roll.drag.is_some()
                        || this.piano_roll.pitch_drag.is_some()
                        || this.piano_roll.control_drag
                        || this.piano_roll.paint_stroke.is_some()
                        || this.piano_roll.ruler_drag
                    {
                        this.finish_roll_drag(event.position);
                        cx.notify();
                    }
                }),
            )
            .on_mouse_move(cx.listener(|this, event: &gpui::MouseMoveEvent, _, cx| {
                // Continue marquee/drag when crossing the ruler or inspector.
                if event.dragging() && this.piano_roll.pitch_drag.is_some() {
                    this.drag_roll_pitch(event.position, event.modifiers.shift);
                    cx.notify();
                } else if event.dragging() && this.piano_roll.drag.is_some() {
                    this.drag_roll_to(event.position);
                    cx.notify();
                }
                // Keep the explorer splitter responsive when dragging across the editor.
                if this.split_drag.is_none() && this.track_reorder_drag.is_none() {
                    cx.stop_propagation();
                }
                if this.hover_roll_at(event.position) {
                    cx.notify();
                }
            }))
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .on_pinch(|_, _, cx| cx.stop_propagation())
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if this.workspace_key(event, window, cx) {
                    cx.stop_propagation();
                    cx.notify();
                    return;
                }
                if this.action_form.is_some() {
                    return;
                }
                if this.toolbar_icons.picker_open || this.settings.is_visible() {
                    this.handle_key(event, window, cx);
                    cx.stop_propagation();
                    cx.notify();
                    return;
                }
                if this.piano_roll.choices.is_none()
                    && this.piano_roll.lane_menu.is_none()
                    && this.event_shortcut(event) == Some(ShortcutAction::TogglePianoRoll)
                {
                    this.handle_key(event, window, cx);
                    cx.stop_propagation();
                    cx.notify();
                    return;
                }
                // A focused roll consumes key events before the workspace handler.
                // Let the enabled computer keyboard play first (e.g. E is also Erase).
                if this.controller.enabled()
                    && this.piano_roll.choices.is_none()
                    && this.piano_roll.lane_menu.is_none()
                    && this.handle_performance_key(event)
                {
                    cx.stop_propagation();
                    cx.notify();
                    return;
                }
                if this.handle_roll_grid_key(event) {
                    cx.stop_propagation();
                    cx.notify();
                    return;
                }
                if this.handle_roll_selection_key(event, window, cx)
                    || this.handle_roll_nudge_key(event)
                {
                    cx.stop_propagation();
                    cx.notify();
                    return;
                }
                if this.piano_roll.choices.is_none()
                    && this.piano_roll.lane_menu.is_none()
                    && this.handle_transport_key(event)
                {
                    cx.stop_propagation();
                    cx.notify();
                    return;
                }
                let key = event
                    .keystroke
                    .key_char
                    .as_deref()
                    .unwrap_or(&event.keystroke.key);
                let modifiers = event.keystroke.modifiers;
                if this.command_open
                    || (key == ":" && !modifiers.control && !modifiers.alt && !modifiers.platform)
                    || ((modifiers.control || modifiers.platform)
                        && !modifiers.alt
                        && !modifiers.shift
                        && key.eq_ignore_ascii_case("p"))
                {
                    this.handle_key(event, window, cx);
                } else if !modifiers.alt && !modifiers.control && !modifiers.platform {
                    this.handle_roll_key(key, window, cx);
                }
                cx.stop_propagation();
                cx.notify();
            }))
            .child(
                div()
                    .h(px(28.0))
                    .flex_shrink_0()
                    .px_1()
                    .flex()
                    .items_center()
                    .justify_between()
                    .bg(rgb(ds.panel_dark))
                    .border_b_1()
                    .border_color(rgb(ds.border))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .min_w_0()
                            .flex_1()
                            .overflow_hidden()
                            .child(self.roll_clip_navigation(cx))
                            .children(pass_badge),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .when(matches!(mode, Mode::Staff | Mode::Both), |v| {
                                v.child(self.roll_expression_buttons(cx))
                            })
                            .when(clip.operators.steps().is_empty(), |v| {
                                v.child(self.open_midi_fx_button(cx))
                            })
                            .child(self.score_modes(cx))
                            .when(self.workspace_focus.expanded.is_none(), |v| {
                                v.child(self.workspace_zoom_button(cx))
                            })
                            .when(!compact, |v| {
                                v.child(self.roll_button(
                                    self.tr("piano_roll.fit"),
                                    false,
                                    RollAction::ResetView,
                                    cx,
                                ))
                            })
                            .child(self.roll_button(
                                if self.piano_roll_window.is_some() {
                                    self.tr("piano_roll.dock")
                                } else {
                                    self.tr("piano_roll.detach")
                                },
                                false,
                                RollAction::ToggleWindow,
                                cx,
                            ))
                            .when(self.piano_roll_window.is_none(), |header| {
                                header.child(self.roll_button(
                                    self.tr("settings.close_esc"),
                                    false,
                                    RollAction::Close,
                                    cx,
                                ))
                            }),
                    ),
            )
            .when(
                !clip.operators.steps().is_empty() && mode != Mode::Pages,
                |v| v.child(self.midi_fx_strip(clip, cx)),
            )
            .when(mode == Mode::Grid, |v| {
                v.child(self.render_roll_toolbar(cx))
            })
            .when(mode == Mode::Pages, |v| v.child(self.print_preview(cx)))
            .when(matches!(mode, Mode::Staff | Mode::Both), |v| {
                v.child(self.score_toolbar(cx))
                    .child(self.score_palette(cx))
                    .when(self.piano_roll.score.audit.open, |v| {
                        v.child(self.audit_panel(cx))
                    })
                    .child(self.score_canvas(cx))
            })
            .when(matches!(mode, Mode::Grid | Mode::Both), |v| {
                v.child(
                    div()
                        .flex()
                        .flex_1()
                        .min_h_0()
                        .min_w_0()
                        .when(
                            self.piano_roll.inspector_tab == 9 && clip.drum_target.is_none(),
                            |v| {
                                v.child(
                                    div()
                                        .id("toy-device-scroll")
                                        .w(px(356.))
                                        .h_full()
                                        .flex_shrink_0()
                                        .overflow_y_scroll()
                                        .p_2()
                                        .bg(rgb(ds.panel_dark))
                                        .child(self.toy_panel(cx)),
                                )
                            },
                        )
                        .when(
                            self.piano_roll.inspector_tab != 9
                                && ((!compact && mode == Mode::Grid)
                                    || (mode == Mode::Grid
                                        && (4..=6).contains(&self.piano_roll.inspector_tab))
                                    || self.piano_roll.inspector_tab == 8
                                    || (self.piano_roll.inspector_tab == 7
                                        && clip.drum_target.is_none())),
                            |v| {
                                v.child(self.render_roll_inspector(
                                    !compact
                                        && mode == Mode::Grid
                                        && self.piano_roll.inspector_tab < 4,
                                    cx,
                                ))
                            },
                        )
                        .child(self.render_roll_grid(cx)),
                )
            })
            .child(
                div()
                    .h(px(28.0))
                    .flex_shrink_0()
                    .px_1()
                    .flex()
                    .items_center()
                    .gap_4()
                    .bg(rgb(ds.panel_dark))
                    .border_t_1()
                    .border_color(rgb(ds.border))
                    .text_size(px(ds.font_size_xs - 1.0))
                    .child(div().text_color(rgb(ds.accent)).child("PIANO ROLL"))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_color(rgb(ds.muted))
                            .child(self.piano_roll.hint.clone()),
                    )
                    .child(div().text_color(rgb(ds.warning)).child(format!(
                        "Track {} · Clip: {}  │  {position}  │  {} notes  │  {} {}",
                        clip.track + 1,
                        clip.name,
                        clip.notes().len(),
                        [
                            "C", "C♯", "D", "D♯", "E", "F", "F♯", "G", "G♯", "A", "A♯", "B"
                        ][usize::from(self.piano_roll.scale_root)],
                        if self.piano_roll.scale_minor {
                            "minor"
                        } else {
                            "major"
                        }
                    ))),
            )
            .when(self.piano_roll.choices.is_some(), |root| {
                root.child(self.render_roll_choices(cx))
            })
            .children(
                self.piano_roll
                    .lane_preset_menu
                    .map(|position| self.render_lane_preset_menu(position, cx)),
            )
            .children(
                self.piano_roll
                    .lane_menu
                    .as_ref()
                    .map(|menu| self.render_roll_lane_menu(menu, cx)),
            )
    }

    fn render_lane_preset_menu(
        &self,
        position: gpui::Point<gpui::Pixels>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let ds = &self.ds;
        let chosen = self.piano_roll.selected_notes.len();
        let mut panel = crate::ui::components::context_menu::menu_panel(ds, 232.0)
            .id("roll-lane-preset-panel")
            .max_h(px(360.0))
            .overflow_y_scroll()
            .child(
                div()
                    .px_2()
                    .py(px(2.0))
                    .text_size(px(ds.font_size_xs - 1.0))
                    .text_color(rgb(ds.accent))
                    .child(if chosen >= 2 {
                        format!("Pattern on {chosen} selected notes")
                    } else {
                        "Pattern on all clip notes".to_string()
                    }),
            );
        let scope = self.piano_roll.lane_scope;
        let mut chips = div().flex().gap_1().px_1().pb_1();
        for option in crate::ui::piano_roll::LaneScope::ALL {
            chips = chips.child(
                div()
                    .px_2()
                    .py(px(2.0))
                    .text_size(px(ds.font_size_xs - 1.0))
                    .border_1()
                    .border_color(rgb(if option == scope {
                        ds.accent
                    } else {
                        ds.border
                    }))
                    .text_color(rgb(if option == scope { ds.accent } else { ds.text }))
                    .cursor_default()
                    .child(option.label())
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            this.apply_roll_action(RollAction::SetLaneScope(option), window, cx);
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            );
        }
        panel = panel.child(chips);
        for preset in crate::ui::piano_roll::LanePreset::ALL {
            panel = panel.child(
                crate::ui::components::context_menu::menu_row(ds, preset.label(), false, false)
                    .hover(|row| row.bg(rgb(ds.selection_background())))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            this.apply_roll_action(RollAction::ApplyLanePreset(preset), window, cx);
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            );
        }
        let close = std::rc::Rc::new(cx.listener(|this, _, _, cx| {
            this.piano_roll.lane_preset_menu = None;
            cx.notify();
        }));
        let pos = gpui::point(
            position.x.max(px(10.0)),
            (position.y - px(300.0)).max(px(32.0)),
        );
        crate::ui::components::context_menu::context_menu(pos, close, panel)
    }

    fn render_roll_lane_menu(
        &self,
        menu: &crate::ui::piano_roll::RollLaneMenu,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let ds = &self.ds;
        let active = self.piano_roll.active_lane;
        let mut panel = crate::ui::components::context_menu::menu_panel(ds, 224.0)
            .id("roll-lane-menu-panel")
            .max_h(px(320.0))
            .overflow_y_scroll();
        for (index, item) in crate::ui::piano_roll::lane::LANE_MENU_ITEMS
            .iter()
            .enumerate()
        {
            if let Some(section) = item.section {
                panel = panel.child(
                    div()
                        .px_2()
                        .pt(px(4.0))
                        .pb(px(2.0))
                        .text_size(px(ds.font_size_xs - 1.0))
                        .text_color(rgb(ds.accent))
                        .child(section),
                );
            }
            let is_active = item.lane == active;
            let is_selected = menu.selected == index;
            panel = panel.child(
                crate::ui::components::context_menu::menu_row(
                    ds,
                    item.lane.label(),
                    is_selected,
                    is_active,
                )
                .on_mouse_move(cx.listener(move |this, _, _, cx| {
                    if let Some(menu) = &mut this.piano_roll.lane_menu {
                        menu.selected = index;
                    }
                    cx.notify();
                }))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, window, cx| {
                        this.apply_roll_action(RollAction::SetLane(item.lane), window, cx);
                        cx.stop_propagation();
                        cx.notify();
                    }),
                ),
            );
            if item.separator_after {
                panel = panel.child(crate::ui::components::context_menu::menu_separator(ds));
            }
        }
        let close = std::rc::Rc::new(cx.listener(|this, _, _, cx| {
            this.piano_roll.lane_menu = None;
            cx.notify();
        }));
        let pos = gpui::point(
            menu.position.x.max(px(10.0)),
            (menu.position.y - px(260.0)).max(px(32.0)),
        );
        crate::ui::components::context_menu::context_menu(pos, close, panel)
    }
}
