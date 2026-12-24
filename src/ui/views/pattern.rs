//! Drums Latex: Song matrix, step sequencer, MPC Pads, and Piano Roll Light.
mod context_bar;
mod drawers;
mod inspector;
mod lane_head;
mod lane_menu;
mod mpc;
mod pad;
mod repeat;
mod roll;
mod song;
mod steps;
mod toolbar;

use crate::ui::{
    CenterView, DawApp,
    components::{
        button::panel_shadow,
        window_frame::{module_titlebar, window_caption_button, window_controls_group},
    },
    design::blend_color,
    detached::DetachedModuleKind,
    explorer::ExplorerSampleDrag,
    pattern_editor::{DrumSampleTarget, DrumViewMode, PatternAction, PatternOptions},
    workspace_focus::Panel,
};
use elevate::musical::drums::DrumPlaybackSource;
use gpui::{
    Context, Div, FontWeight, MouseButton, SharedString, Stateful, div, prelude::*, px, rgb, rgba,
};
use toolbar::studio_tool_btn;

impl DawApp {
    pub(in crate::ui) fn render_pattern(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let editor = &self.pattern_editor;
        let has_kit = !editor.session.kit.pieces.is_empty();
        let selected = editor.roll.piece.and_then(|id| {
            editor
                .session
                .kit
                .pieces
                .iter()
                .find(|piece| piece.id == id)
        });
        let instrument = selected.or_else(|| editor.session.kit.pieces.get(editor.cursor_lane));
        let show_song =
            has_kit && !editor.mixer_open && editor.session.source == DrumPlaybackSource::Song;

        let show_toolbar = has_kit || editor.mixer_open || editor.view_mode == DrumViewMode::Pads;
        let focused = self.workspace_focus.active == Panel::Center;
        let detached = self.is_module_detached(DetachedModuleKind::Drums);
        let drums_titlebar = module_titlebar(
            &self.ds,
            "DRUMS",
            Some(editor.session.active_pattern().name.clone().into()),
            focused,
            self.ds.orange,
        )
        .child(window_controls_group(
            Some(
                window_caption_button(
                    &self.ds,
                    "drums-detach",
                    if detached { "↙" } else { "↗" },
                    if detached {
                        "Dock Drums"
                    } else {
                        "Detach Drums into a separate window"
                    },
                    detached,
                    self.ds.cyan,
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        this.toggle_detached_module(DetachedModuleKind::Drums, cx);
                        cx.stop_propagation();
                        cx.notify();
                    }),
                )
                .into_any_element(),
            ),
            (!detached).then(|| {
                window_caption_button(
                    &self.ds,
                    "drums-maximize",
                    "⤢",
                    "Maximize Drums (F11)",
                    false,
                    self.ds.accent,
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, window, cx| {
                        this.workspace_focus.active = Panel::Center;
                        this.toggle_workspace_focus(window, cx);
                        cx.stop_propagation();
                        cx.notify();
                    }),
                )
                .into_any_element()
            }),
            Some(
                window_caption_button(
                    &self.ds,
                    "drums-close",
                    "×",
                    "Close Drums panel",
                    false,
                    self.ds.danger,
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        if detached {
                            this.toggle_detached_module(DetachedModuleKind::Drums, cx);
                        } else {
                            this.set_center_view(CenterView::Arrangement);
                        }
                        cx.stop_propagation();
                        cx.notify();
                    }),
                )
                .into_any_element(),
            ),
        ));
        let panel_border = if focused {
            blend_color(self.ds.module_border(), self.ds.muted, 42)
        } else {
            self.ds.module_border()
        };
        div()
            .id("drums-latex")
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .overflow_hidden()
            .rounded(px(4.0))
            .border_1()
            .border_color(rgb(panel_border))
            .bg(rgb(self.ds.bg))
            .shadow(panel_shadow(&self.ds))
            .child(drums_titlebar)
            .capture_any_mouse_down(cx.listener(|this, _, window, cx| {
                if this.workspace_focus.active != Panel::Center {
                    this.workspace_focus.active = Panel::Center;
                    this.sync_midi_focus();
                }
                window.focus(&this.focus_handle, cx);
            }))
            .when(show_toolbar, |panel| {
                panel
                    .child(self.render_drum_toolbar(cx))
                    .when(
                        !editor.mixer_open && editor.options == Some(PatternOptions::Repeat),
                        |panel| panel.child(self.render_repeat_bars(cx)),
                    )
                    .when(
                        !editor.mixer_open && editor.options == Some(PatternOptions::Grid),
                        |p| p.child(self.render_grid_picker_drawer(cx)),
                    )
                    .when(editor.options == Some(PatternOptions::Kit), |p| {
                        p.child(self.render_kit_actions_drawer(cx))
                    })
                    .when(show_song, |p| p.child(self.render_drum_song(cx)))
                    .when_some(
                        instrument.filter(|_| editor.inspector_open && !editor.mixer_open),
                        |p, piece| p.child(self.render_drum_inspector(piece, cx)),
                    )
            })
            .child(
                div()
                    .id("drum-sample-drop")
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .min_w_0()
                    .overflow_hidden()
                    .on_drop(
                        cx.listener(|this, files: &gpui::ExternalPaths, window, cx| {
                            this.drop_drum_files(files.paths(), None, window, cx);
                        }),
                    )
                    .drag_over::<ExplorerSampleDrag>({
                        let cyan = self.ds.cyan;
                        move |style, _, _, _| style.border_2().border_color(rgb(cyan))
                    })
                    .on_drop(
                        cx.listener(|this, sample: &ExplorerSampleDrag, window, cx| {
                            this.drop_drum_sample(sample.path.clone(), None, window, cx);
                        }),
                    )
                    .child(if editor.mixer_open {
                        self.render_drum_mixer(cx).into_any_element()
                    } else if editor.view_mode == DrumViewMode::Pads && selected.is_none() {
                        self.render_mpc_pads(cx).into_any_element()
                    } else if !has_kit {
                        self.render_drum_empty_state(cx).into_any_element()
                    } else if let Some(piece) = selected {
                        self.render_drum_roll(piece, cx).into_any_element()
                    } else {
                        self.render_drum_steps(cx).into_any_element()
                    }),
            )
    }

    /// Clean initial state: no panels or controls until a sample is dropped or loaded.
    fn render_drum_empty_state(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let ds = &self.ds;
        let dark = ds.is_dark();
        let pad = |lit: bool| {
            div()
                .size(px(14.0))
                .rounded(px(2.0))
                .bg(rgb(if lit { ds.accent } else { ds.panel_dark }))
                .border_1()
                .border_color(rgba(if lit {
                    (ds.accent << 8) | 0x66
                } else if dark {
                    0xffffff12
                } else {
                    0x0f172a18
                }))
        };
        let pad_emblem = div()
            .p(px(7.0))
            .rounded(px(4.0))
            .bg(rgb(ds.bg))
            .border_1()
            .border_color(rgba(if dark { 0xffffff10 } else { 0x0f172a14 }))
            .flex()
            .flex_col()
            .gap(px(3.0))
            .child(div().flex().gap(px(3.0)).child(pad(true)).child(pad(false)))
            .child(
                div()
                    .flex()
                    .gap(px(3.0))
                    .child(pad(false))
                    .child(pad(false)),
            );

        div()
            .id("drums-empty-scroll")
            .flex_1()
            .min_w_0()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .p(px(16.0))
            .overflow_y_scroll()
            .child(
                div()
                    .w_full()
                    .max_w(px(460.0))
                    .min_w_0()
                    .overflow_hidden()
                    .px(px(20.0))
                    .py(px(22.0))
                    .rounded(px(4.0))
                    .bg(rgb(ds.panel))
                    .border_1()
                    .border_color(rgba(if dark { 0xffffff12 } else { 0x0f172a16 }))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(12.0))
                    .child(pad_emblem)
                    .child(
                        div()
                            .text_center()
                            .text_size(px(14.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(ds.text))
                            .child(self.tr("drums.empty.title")),
                    )
                    .child(
                        div()
                            .text_center()
                            .text_size(px(11.5))
                            .text_color(rgb(ds.muted))
                            .child(self.tr("drums.empty.subtitle")),
                    )
                    .child(
                        div()
                            .w_full()
                            .pt(px(4.0))
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .justify_center()
                            .gap(px(6.0))
                            .child(
                                studio_tool_btn(ds, true, ds.accent)
                                    .id("empty-add-drum-sample")
                                    .h(px(28.0))
                                    .px(px(12.0))
                                    .text_size(px(11.5))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(ds.text))
                                    .child(self.tr("drums.empty.add_sample"))
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|this, _, _, cx| {
                                            this.choose_drum_sample(DrumSampleTarget::NewPiece, cx);
                                            cx.stop_propagation();
                                            cx.notify();
                                        }),
                                    ),
                            )
                            .child(
                                studio_tool_btn(ds, false, ds.warning)
                                    .id("empty-load-drum-kit")
                                    .h(px(28.0))
                                    .px(px(12.0))
                                    .text_size(px(11.5))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(rgb(ds.text))
                                    .child(self.tr("drums.empty.load_kit"))
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|this, _, _, cx| {
                                            this.load_drum_kit_dialog(cx);
                                            cx.stop_propagation();
                                            cx.notify();
                                        }),
                                    ),
                            )
                            .child(
                                studio_tool_btn(ds, false, ds.orange)
                                    .id("empty-open-mpc")
                                    .h(px(28.0))
                                    .px(px(12.0))
                                    .text_size(px(11.5))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(rgb(ds.text))
                                    .child(self.tr("drums.empty.mpc_pads"))
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|this, _, _, cx| {
                                            this.pattern_editor.view_mode = DrumViewMode::Pads;
                                            cx.stop_propagation();
                                            cx.notify();
                                        }),
                                    ),
                            )
                            .when(!self.explorer_visible(), |row| {
                                row.child(
                                    studio_tool_btn(ds, false, ds.cyan)
                                        .id("empty-open-explorer")
                                        .h(px(28.0))
                                        .px(px(12.0))
                                        .text_size(px(11.5))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(rgb(ds.text))
                                        .child(self.tr("drums.empty.open_explorer"))
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(|this, _, _, cx| {
                                                this.toggle_explorer();
                                                cx.stop_propagation();
                                                cx.notify();
                                            }),
                                        ),
                                )
                            }),
                    )
                    .when(self.midi_capture.has_notes(), |card| {
                        let n = self.midi_capture.note_count();
                        card.child(
                            div()
                                .px(px(10.0))
                                .py(px(4.0))
                                .rounded(px(3.0))
                                .bg(rgba((ds.cyan << 8) | 0x1a))
                                .border_1()
                                .border_color(rgba((ds.cyan << 8) | 0x44))
                                .text_size(px(10.5))
                                .text_color(rgb(ds.cyan))
                                .child(format!(
                                    "↶ MIDI captured ({n} notes) · Load sample(s) above, then click ↶ MIDI to sync Stepper & Arrangement"
                                )),
                        )
                    }),
            )
    }

    fn drum_action_chip(
        &self,
        label: impl Into<SharedString>,
        active: bool,
        action: PatternAction,
        cx: &mut Context<Self>,
    ) -> Div {
        studio_tool_btn(&self.ds, active, self.ds.accent)
            .text_size(px(10.5))
            .font_weight(if active {
                FontWeight::SEMIBOLD
            } else {
                FontWeight::MEDIUM
            })
            .text_color(rgb(if active { self.ds.text } else { self.ds.muted }))
            .child(label.into())
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| {
                    this.apply_pattern_action(action.clone());
                    cx.notify();
                }),
            )
    }
}
