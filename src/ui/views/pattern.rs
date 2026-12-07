//! Drums Latex: Song matrix on top, step switching, MPC Pads, and Piano Roll Light below.
mod inspector;
mod mpc;
mod roll;
mod song;
mod steps;

use crate::ui::{
    CenterView, DawApp, DesignSystem,
    components::{
        button::{flat_control, led_dot, panel_shadow},
        meter::track_peak_meter,
        window_frame::{module_titlebar, window_caption_button, window_controls_group},
    },
    detached::DetachedModuleKind,
    explorer::ExplorerSampleDrag,
    pattern_editor::{DrumSampleTarget, DrumViewMode, PatternAction, PatternOptions},
    workspace_focus::Panel,
};
use elevate::musical::{drums::DrumPlaybackSource, grid::NoteGrid};
use gpui::{
    Context, Div, FontWeight, MouseButton, SharedString, Stateful, component::tooltip::Tooltip,
    div, prelude::*, px, rgb, rgba,
};

fn grid_note_name(denominator: u16) -> &'static str {
    match denominator {
        1 => "Whole",
        2 => "Half",
        4 => "Quarter",
        8 => "Eighth",
        16 => "Sixteenth",
        32 => "Thirty-second",
        64 => "Sixty-fourth",
        _ => "128th",
    }
}

fn drum_capsule(ds: &DesignSystem) -> Div {
    div()
        .h(px(30.0))
        .px(px(4.0))
        .flex_shrink_0()
        .flex()
        .items_center()
        .gap(px(4.0))
        .rounded(px(9.0))
        .bg(rgb(ds.panel))
        .border_1()
        .border_color(rgba(if ds.is_dark() { 0xffffff0e } else { 0x0f172a14 }))
        .shadow(panel_shadow(ds))
}

fn duration_label(lang: crate::ui::i18n::Language, length: i64, bar: i64, beat: i64) -> String {
    use crate::ui::i18n::{tr, tr_fmt};
    let bars = length / bar;
    let remainder = length % bar;
    let pulses = remainder / beat;
    let measures = if bars == 1 {
        tr(lang, "drums.toolbar.bar_singular").into()
    } else {
        tr_fmt(
            lang,
            "drums.toolbar.bar_plural",
            &[("count", &bars.to_string())],
        )
    };
    if remainder == 0 {
        measures
    } else if remainder % beat != 0 {
        if bars == 0 {
            tr(lang, "drums.toolbar.partial").into()
        } else {
            format!("{measures}+")
        }
    } else {
        let beats = if pulses == 1 {
            tr(lang, "drums.toolbar.beat_singular").into()
        } else {
            tr_fmt(
                lang,
                "drums.toolbar.beat_plural",
                &[("count", &pulses.to_string())],
            )
        };
        if bars == 0 {
            beats
        } else {
            format!("{measures} + {beats}")
        }
    }
}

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
        div()
            .id("drums-latex")
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .overflow_hidden()
            .rounded(px(self.ds.radius_lg))
            .border_1()
            .border_color(rgb(if focused {
                self.ds.accent
            } else {
                self.ds.module_border()
            }))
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
                .rounded(px(4.0))
                .bg(rgb(if lit { ds.accent } else { ds.panel_dark }))
                .border_1()
                .border_color(rgba(if lit {
                    (ds.accent << 8) | 0x99
                } else if dark {
                    0xffffff12
                } else {
                    0x0f172a18
                }))
        };
        let pad_emblem = div()
            .p(px(8.0))
            .rounded(px(12.0))
            .bg(rgb(ds.bg))
            .border_1()
            .border_color(rgba(if dark { 0xffffff10 } else { 0x0f172a14 }))
            .flex()
            .flex_col()
            .gap(px(4.0))
            .child(div().flex().gap(px(4.0)).child(pad(true)).child(pad(false)))
            .child(
                div()
                    .flex()
                    .gap(px(4.0))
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
                    .rounded(px(14.0))
                    .bg(rgb(ds.panel))
                    .border_1()
                    .border_color(rgba(if dark { 0xffffff12 } else { 0x0f172a16 }))
                    .shadow(panel_shadow(ds))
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
                            .gap(px(8.0))
                            .child(
                                flat_control(ds, true, ds.accent)
                                    .id("empty-add-drum-sample")
                                    .h(px(30.0))
                                    .px(px(14.0))
                                    .rounded(px(ds.radius_md))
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
                                flat_control(ds, false, ds.warning)
                                    .id("empty-load-drum-kit")
                                    .h(px(30.0))
                                    .px(px(14.0))
                                    .rounded(px(ds.radius_md))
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
                                flat_control(ds, false, ds.orange)
                                    .id("empty-open-mpc")
                                    .h(px(30.0))
                                    .px(px(14.0))
                                    .rounded(px(ds.radius_md))
                                    .text_size(px(11.5))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(ds.orange))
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
                                    flat_control(ds, false, ds.cyan)
                                        .id("empty-open-explorer")
                                        .h(px(30.0))
                                        .px(px(14.0))
                                        .rounded(px(ds.radius_md))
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
                                .rounded(px(ds.radius_sm))
                                .bg(rgba((ds.cyan << 8) | 0x1a))
                                .border_1()
                                .border_color(rgba((ds.cyan << 8) | 0x55))
                                .text_size(px(10.5))
                                .text_color(rgb(ds.cyan))
                                .child(format!(
                                    "↶ MIDI captured ({n} notes) · Load sample(s) above, then click ↶ MIDI to sync Stepper & Arrangement"
                                )),
                        )
                    }),
            )
    }

    /// Unified toolbar organized into 4 clean capsules (Pattern · Rhythm · Mode · Kit).
    fn render_drum_toolbar(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let ds = &self.ds;
        let editor = &self.pattern_editor;
        let session = &editor.session;
        let pattern = session.active_pattern();
        let meter = self.timeline.meter;
        let bar_ticks = meter.ticks_per_bar();
        let beat_ticks = meter.ticks_per_beat();
        let length = pattern.notes.length().0;
        let can_shrink = length > bar_ticks;
        let peak = self.mpc_bus_peak();
        let multiple_patterns = session.patterns.len() > 1;
        let in_mixer = editor.mixer_open;
        let roll_piece_name = editor.roll.piece.and_then(|id| {
            session
                .kit
                .pieces
                .iter()
                .find(|piece| piece.id == id)
                .map(|piece| piece.name.clone())
        });
        let in_roll = !in_mixer && roll_piece_name.is_some();
        let in_pads = !in_mixer && !in_roll && editor.view_mode == DrumViewMode::Pads;
        let in_steps = !in_mixer && !in_roll && editor.view_mode == DrumViewMode::Steps;

        // 1. Pattern capsule (quick selector + create; secondary actions in Kit ▾)
        let mut pattern_capsule = drum_capsule(ds);
        for (idx, pat) in session.patterns.iter().enumerate() {
            let active = pat.id == session.active;
            let short = if multiple_patterns {
                format!("P{}", idx + 1)
            } else {
                pat.name.clone()
            };
            let full_name = pat.name.clone();
            let id = pat.id;
            pattern_capsule = pattern_capsule.child(
                flat_control(ds, active, ds.accent)
                    .id(("drum-pat-tab", idx))
                    .h(px(22.0))
                    .px(px(8.0))
                    .gap(px(5.0))
                    .rounded(px(ds.radius_sm))
                    .text_size(px(11.0))
                    .font_weight(if active {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::MEDIUM
                    })
                    .text_color(rgb(if active { ds.text } else { ds.muted }))
                    .tooltip(move |window, cx| Tooltip::new(full_name.clone()).build(window, cx))
                    .when(active, |el| el.child(led_dot(ds.accent, 4.5, true)))
                    .child(short)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.apply_pattern_action(PatternAction::Select(id));
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            );
        }
        let lang = self.settings.language;
        let tip_new_pat = self.tr("drums.toolbar.new_pattern_tooltip");
        let tip_rem_bar = self.tr("drums.toolbar.remove_bar_tooltip");
        let tip_add_bar = self.tr("drums.toolbar.add_bar_tooltip");
        let tip_swing = self.tr("drums.toolbar.swing_tooltip");
        let tip_view_1bar = self.tr("drums.toolbar.view_1bar_tooltip");
        let tip_view_2bars = self.tr("drums.toolbar.view_2bars_tooltip");
        let tip_follow = self.tr("drums.toolbar.follow_tooltip");
        let tip_add_sample = self.tr("drums.toolbar.add_sample_tooltip");
        let tip_import_midi = self.tr("drums.toolbar.import_midi_tooltip");
        let tip_sync_arr = self.tr("drums.toolbar.sync_arr_tooltip");
        let tip_recover_midi = self.tr("drums.toolbar.recover_midi_tooltip");
        let tip_inspector = self.tr("drums.toolbar.inspector_tooltip");
        let tip_mixer = self.tr("drums.toolbar.mixer_tooltip");
        let tip_bus_peak = self.tr("drums.toolbar.bus_peak_tooltip");
        pattern_capsule = pattern_capsule.child(
            flat_control(ds, false, ds.accent)
                .id("drum-new-pattern")
                .w(px(22.0))
                .h(px(22.0))
                .rounded(px(ds.radius_sm))
                .text_size(px(12.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(ds.text))
                .tooltip(move |window, cx| Tooltip::new(tip_new_pat).build(window, cx))
                .child("+")
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        this.apply_pattern_action(PatternAction::NewPattern);
                        cx.stop_propagation();
                        cx.notify();
                    }),
                ),
        );

        // 2. Contextual length / rhythm capsule per tab
        let bars_capsule = drum_capsule(ds)
            .child(
                flat_control(ds, false, ds.accent)
                    .id("drum-bars-dec")
                    .w(px(22.0))
                    .h(px(22.0))
                    .rounded(px(ds.radius_sm))
                    .text_size(px(11.5))
                    .text_color(rgb(if can_shrink { ds.text } else { ds.muted }))
                    .when(!can_shrink, |el| el.opacity(0.45))
                    .tooltip(move |window, cx| Tooltip::new(tip_rem_bar).build(window, cx))
                    .child("−")
                    .when(can_shrink, |el| {
                        el.on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                this.apply_pattern_action(PatternAction::Bars(-1));
                                cx.stop_propagation();
                                cx.notify();
                            }),
                        )
                    }),
            )
            .child(
                div()
                    .px(px(4.0))
                    .font_family("monospace")
                    .text_size(px(10.5))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(ds.text))
                    .child(duration_label(lang, length, bar_ticks, beat_ticks)),
            )
            .child(
                flat_control(ds, false, ds.accent)
                    .id("drum-bars-inc")
                    .w(px(22.0))
                    .h(px(22.0))
                    .rounded(px(ds.radius_sm))
                    .text_size(px(11.5))
                    .text_color(rgb(ds.text))
                    .tooltip(move |window, cx| Tooltip::new(tip_add_bar).build(window, cx))
                    .child("+")
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.apply_pattern_action(PatternAction::Bars(1));
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            )
            .when(in_steps || in_pads || in_roll, |cap| {
                cap.child(
                    div()
                        .w(px(1.0))
                        .h(px(14.0))
                        .mx(px(2.0))
                        .bg(rgba(if ds.is_dark() { 0xffffff14 } else { 0x0f172a18 })),
                )
                .child(
                    flat_control(ds, editor.options == Some(PatternOptions::Grid), ds.cyan)
                        .id("drum-grid-menu")
                        .h(px(22.0))
                        .px(px(8.0))
                        .gap(px(5.0))
                        .rounded(px(ds.radius_sm))
                        .font_family("monospace")
                        .text_size(px(10.5))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(if editor.options == Some(PatternOptions::Grid) {
                            ds.text
                        } else {
                            ds.muted
                        }))
                        .tooltip({
                            let tip = self.tr_fmt(
                                "drums.toolbar.grid_tooltip",
                                &[
                                    ("name", grid_note_name(pattern.grid.denominator())),
                                    ("steps", &pattern.step_count().to_string()),
                                ],
                            );
                            move |window, cx| Tooltip::new(tip.clone()).build(window, cx)
                        })
                        .when(editor.options == Some(PatternOptions::Grid), |el| {
                            el.child(led_dot(ds.cyan, 4.5, true))
                        })
                        .child(format!(
                            "1/{} · {}s",
                            pattern.grid.denominator(),
                            pattern.step_count()
                        ))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                let options = &mut this.pattern_editor.options;
                                *options = (*options != Some(PatternOptions::Grid))
                                    .then_some(PatternOptions::Grid);
                                cx.stop_propagation();
                                cx.notify();
                            }),
                        ),
                )
                .child({
                    let swing = pattern.swing;
                    let has_swing = swing > 0;
                    flat_control(ds, has_swing, ds.warning)
                        .id("drum-pattern-swing")
                        .h(px(22.0))
                        .px(px(8.0))
                        .gap(px(4.0))
                        .rounded(px(ds.radius_sm))
                        .font_family("monospace")
                        .text_size(px(10.0))
                        .font_weight(if has_swing {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::MEDIUM
                        })
                        .text_color(rgb(if has_swing { ds.text } else { ds.muted }))
                        .tooltip(move |window, cx| Tooltip::new(tip_swing).build(window, cx))
                        .when(has_swing, |el| el.child(led_dot(ds.warning, 4.5, true)))
                        .child(format!("Swing {swing}%"))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, event: &gpui::MouseDownEvent, _, cx| {
                                let delta = if event.click_count >= 2 || event.modifiers.alt {
                                    i16::MIN
                                } else {
                                    5
                                };
                                this.apply_pattern_action(PatternAction::Swing(delta));
                                cx.stop_propagation();
                                cx.notify();
                            }),
                        )
                        .on_mouse_down(
                            MouseButton::Right,
                            cx.listener(|this, _, _, cx| {
                                this.apply_pattern_action(PatternAction::Swing(-5));
                                cx.stop_propagation();
                                cx.notify();
                            }),
                        )
                        .on_scroll(cx.listener(|this, event: &gpui::ScrollEvent, _, cx| {
                            let delta = f32::from(event.delta.pixel_delta(px(24.0)).y);
                            if delta != 0.0 {
                                this.apply_pattern_action(PatternAction::Swing(
                                    delta.signum() as i16 * 5,
                                ));
                                cx.stop_propagation();
                                cx.notify();
                            }
                        }))
                })
            });

        let total_bars = editor.step_total_bars(meter);
        let bars_per_page = editor.step_bars_per_page();
        let page_count = editor.step_page_count(meter);
        let play_tick = self
            .drum_pattern_playhead()
            .map(|beat| (beat * elevate::musical::time::PPQ as f64) as i64);
        let (visible_page, _, _) = editor.visible_step_window(meter, play_tick);
        let playing_page = play_tick.map(|t| {
            let page_ticks = bars_per_page as i64 * bar_ticks.max(1);
            ((t.max(0) / page_ticks) as usize).min(page_count - 1)
        });
        let page_capsule = (in_steps && total_bars > 1).then(|| {
            let mut cap = drum_capsule(ds);
            for (bars, label) in [(1usize, "1b"), (2usize, "2b")] {
                let active = bars_per_page == bars;
                cap = cap.child(
                    flat_control(ds, active, ds.cyan)
                        .id(("drum-view-bars", bars))
                        .h(px(22.0))
                        .px(px(6.0))
                        .rounded(px(ds.radius_sm))
                        .font_family("monospace")
                        .text_size(px(10.0))
                        .font_weight(if active {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::MEDIUM
                        })
                        .text_color(rgb(if active { ds.text } else { ds.muted }))
                        .tooltip(move |window, cx| {
                            Tooltip::new(if bars == 1 {
                                tip_view_1bar
                            } else {
                                tip_view_2bars
                            })
                            .build(window, cx)
                        })
                        .child(label)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                let meter = this.timeline.meter;
                                this.pattern_editor.set_bars_per_page(bars, meter);
                                cx.stop_propagation();
                                cx.notify();
                            }),
                        ),
                );
            }
            cap = cap.child(
                div()
                    .w(px(1.0))
                    .h(px(14.0))
                    .mx(px(1.0))
                    .bg(rgba(if ds.is_dark() { 0xffffff14 } else { 0x0f172a18 })),
            );
            for page in 0..page_count {
                let first_bar = page * bars_per_page + 1;
                let last_bar = (first_bar + bars_per_page - 1).min(total_bars);
                let label = if first_bar == last_bar {
                    format!("{first_bar}")
                } else {
                    format!("{first_bar}–{last_bar}")
                };
                let start_tick = (first_bar - 1) as i64 * bar_ticks;
                let end_tick = (last_bar as i64 * bar_ticks).min(length);
                let has_notes = editor.page_has_notes(start_tick, end_tick);
                let is_visible = page == visible_page;
                let is_playing = playing_page == Some(page);
                let tip_goto = self.tr_fmt("drums.toolbar.goto_bar_tooltip", &[("bar", &label)]);
                cap = cap.child(
                    flat_control(ds, is_visible, if is_playing { ds.cyan } else { ds.accent })
                        .id(("drum-step-page", page))
                        .min_w(px(24.0))
                        .h(px(22.0))
                        .px(px(6.0))
                        .gap(px(4.0))
                        .rounded(px(ds.radius_sm))
                        .font_family("monospace")
                        .text_size(px(10.0))
                        .font_weight(if is_visible {
                            FontWeight::BOLD
                        } else {
                            FontWeight::MEDIUM
                        })
                        .text_color(rgb(if is_visible {
                            ds.text
                        } else if has_notes {
                            ds.accent
                        } else {
                            ds.muted
                        }))
                        .tooltip(move |window, cx| Tooltip::new(tip_goto.clone()).build(window, cx))
                        .when(is_playing, |el| el.child(led_dot(ds.cyan, 4.5, true)))
                        .when(!is_playing && has_notes, |el| {
                            el.child(led_dot(
                                if is_visible { ds.accent } else { ds.muted },
                                3.5,
                                false,
                            ))
                        })
                        .child(label)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                this.pattern_editor.step_page = page;
                                if this.player.is_some() {
                                    this.pattern_editor.follow_playhead = false;
                                }
                                cx.stop_propagation();
                                cx.notify();
                            }),
                        ),
                );
            }
            let follow = editor.follow_playhead;
            cap.child(
                flat_control(ds, follow, ds.cyan)
                    .id("drum-page-follow")
                    .h(px(22.0))
                    .px(px(7.0))
                    .gap(px(4.0))
                    .rounded(px(ds.radius_sm))
                    .text_size(px(10.0))
                    .font_weight(if follow {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::MEDIUM
                    })
                    .text_color(rgb(if follow { ds.text } else { ds.muted }))
                    .tooltip(move |window, cx| Tooltip::new(tip_follow).build(window, cx))
                    .when(follow, |el| el.child(led_dot(ds.cyan, 4.5, true)))
                    .child(self.tr("drums.toolbar.follow"))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.pattern_editor.follow_playhead =
                                !this.pattern_editor.follow_playhead;
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            )
        });

        // 3. Playback mode capsule (Pattern · Song · Timeline)
        let mode_capsule = drum_capsule(ds).children(
            [
                (
                    "drum-mode-pattern",
                    self.tr("drums.toolbar.mode_pattern"),
                    self.tr("drums.toolbar.mode_pattern_tooltip"),
                    DrumPlaybackSource::Pattern,
                ),
                (
                    "drum-mode-song",
                    self.tr("drums.toolbar.mode_song"),
                    self.tr("drums.toolbar.mode_song_tooltip"),
                    DrumPlaybackSource::Song,
                ),
                (
                    "drum-mode-timeline",
                    self.tr("drums.toolbar.mode_timeline"),
                    self.tr("drums.toolbar.mode_timeline_tooltip"),
                    DrumPlaybackSource::Arrangement,
                ),
            ]
            .into_iter()
            .map(|(id, label, tip, source)| {
                let active = session.source == source;
                flat_control(ds, active, ds.accent)
                    .id(id)
                    .h(px(22.0))
                    .px(px(8.0))
                    .gap(px(5.0))
                    .rounded(px(ds.radius_sm))
                    .text_size(px(10.5))
                    .font_weight(if active {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::MEDIUM
                    })
                    .text_color(rgb(if active { ds.text } else { ds.muted }))
                    .tooltip(move |window, cx| Tooltip::new(tip).build(window, cx))
                    .when(active, |el| el.child(led_dot(ds.accent, 4.5, true)))
                    .child(label)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.apply_pattern_action(PatternAction::UseSource(source));
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    )
            }),
        );

        // 4. Compact Kit & sync capsule (+ Sample · + MIDI · Sync Arr · [↶ MIDI] · Settings · Kit ▾ · Peak)
        let kit_open = editor.options == Some(PatternOptions::Kit);
        let arr_synced = self.has_linked_drum_clips(session.active);
        let has_captured_midi = self.midi_capture.has_notes();
        let captured_midi_count = self.midi_capture.note_count();
        let sync_color = if arr_synced { ds.success } else { ds.accent };
        let kit_capsule = drum_capsule(ds)
            .child(
                flat_control(ds, false, ds.cyan)
                    .id("add-drum-sample")
                    .h(px(22.0))
                    .px(px(8.0))
                    .rounded(px(ds.radius_sm))
                    .text_size(px(10.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(ds.cyan))
                    .tooltip(move |window, cx| Tooltip::new(tip_add_sample).build(window, cx))
                    .child(self.tr("drums.toolbar.add_sample"))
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
                flat_control(ds, false, ds.orange)
                    .id("import-drum-midi")
                    .h(px(22.0))
                    .px(px(8.0))
                    .rounded(px(ds.radius_sm))
                    .text_size(px(10.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(ds.orange))
                    .tooltip(move |window, cx| Tooltip::new(tip_import_midi).build(window, cx))
                    .child(self.tr("drums.toolbar.import_midi"))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.choose_drum_midi_dialog(cx);
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            )
            .child(
                flat_control(ds, arr_synced, sync_color)
                    .id("drums-sync-arrangement")
                    .h(px(22.0))
                    .px(px(8.0))
                    .gap(px(4.0))
                    .rounded(px(ds.radius_sm))
                    .text_size(px(10.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(ds.text))
                    .tooltip(move |window, cx| Tooltip::new(tip_sync_arr).build(window, cx))
                    .when(arr_synced, |el| el.child(led_dot(ds.success, 4.5, true)))
                    .child(if arr_synced {
                        self.tr("drums.toolbar.synced_arr")
                    } else {
                        self.tr("drums.toolbar.send_arr")
                    })
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.send_drums_to_arrangement();
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            )
            .when(has_captured_midi, |cap| {
                cap.child(
                    flat_control(ds, true, ds.cyan)
                        .id("drums-recover-midi-pill")
                        .h(px(22.0))
                        .px(px(8.0))
                        .gap(px(4.0))
                        .rounded(px(ds.radius_sm))
                        .text_size(px(10.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(ds.text))
                        .tooltip(move |window, cx| {
                            Tooltip::new(tip_recover_midi).build(window, cx)
                        })
                        .child(format!("↶ MIDI ({captured_midi_count})"))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                this.capture_midi_to_track();
                                cx.stop_propagation();
                                cx.notify();
                            }),
                        )
                        .on_mouse_down(
                            MouseButton::Right,
                            cx.listener(|this, _, _, cx| {
                                this.clear_midi_capture_buffer();
                                cx.stop_propagation();
                                cx.notify();
                            }),
                        ),
                )
            })
            .when(!in_mixer, |cap| {
                cap.child(
                    flat_control(ds, editor.inspector_open, ds.accent)
                        .id("drum-inspector-toggle")
                        .h(px(22.0))
                        .px(px(8.0))
                        .gap(px(5.0))
                        .rounded(px(ds.radius_sm))
                        .text_size(px(10.5))
                        .font_weight(if editor.inspector_open {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::MEDIUM
                        })
                        .text_color(rgb(if editor.inspector_open {
                            ds.text
                        } else {
                            ds.muted
                        }))
                        .tooltip(move |window, cx| Tooltip::new(tip_inspector).build(window, cx))
                        .when(editor.inspector_open, |el| {
                            el.child(led_dot(ds.accent, 4.5, true))
                        })
                        .child(self.tr("drums.toolbar.inspector"))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                this.pattern_editor.inspector_open =
                                    !this.pattern_editor.inspector_open;
                                cx.stop_propagation();
                                cx.notify();
                            }),
                        ),
                )
            })
            .child(
                flat_control(ds, kit_open, ds.cyan)
                    .id("drum-kit-actions-toggle")
                    .h(px(22.0))
                    .px(px(8.0))
                    .gap(px(4.0))
                    .rounded(px(ds.radius_sm))
                    .text_size(px(10.5))
                    .font_weight(if kit_open {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::MEDIUM
                    })
                    .text_color(rgb(if kit_open { ds.text } else { ds.muted }))
                    .when(kit_open, |el| el.child(led_dot(ds.cyan, 4.5, true)))
                    .child("Kit ▾")
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            let options = &mut this.pattern_editor.options;
                            *options = (*options != Some(PatternOptions::Kit))
                                .then_some(PatternOptions::Kit);
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            )
            .child(
                div()
                    .relative()
                    .id("drums-bus-peak")
                    .h(px(20.0))
                    .w(px(11.0))
                    .flex_shrink_0()
                    .tooltip(move |window, cx| Tooltip::new(tip_bus_peak).build(window, cx))
                    .child(track_peak_meter(ds, peak)),
            )
            .when(
                self.midi_server.active_target()
                    == Some(elevate::musical::midi::MidiTarget::Sequencer),
                |bar| {
                    bar.child(
                        div()
                            .id("drums-midi-focus-pill")
                            .h(px(20.0))
                            .px(px(7.0))
                            .rounded(px(ds.radius_sm))
                            .bg(rgba((ds.success << 8) | 0x22))
                            .border_1()
                            .border_color(rgba((ds.success << 8) | 0x66))
                            .flex()
                            .items_center()
                            .gap(px(4.0))
                            .text_size(px(9.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(ds.success))
                            .tooltip(|window, cx| {
                                Tooltip::new(
                                    "MIDI focused on sequencer pads (C1/C3/C4 · does not trigger Piano Roll or tracks)",
                                )
                                .build(window, cx)
                            })
                            .child("● MIDI → Pads"),
                    )
                },
            );

        // 0. Main tabs (Steps · MPC Pads · Mixer [+ active Roll])
        let mut view_capsule = drum_capsule(ds).children(
            [
                (
                    "drum-view-steps",
                    self.tr("drums.toolbar.steps"),
                    self.tr("drums.toolbar.steps_tooltip"),
                    DrumViewMode::Steps,
                    ds.accent,
                ),
                (
                    "drum-view-pads",
                    self.tr("drums.toolbar.mpc_pads"),
                    self.tr("drums.toolbar.mpc_pads_tooltip"),
                    DrumViewMode::Pads,
                    ds.orange,
                ),
            ]
            .into_iter()
            .map(|(id, label, tip, mode, color)| {
                let active = !in_mixer && !in_roll && editor.view_mode == mode;
                flat_control(ds, active, color)
                    .id(id)
                    .h(px(22.0))
                    .px(px(8.0))
                    .gap(px(5.0))
                    .rounded(px(ds.radius_sm))
                    .text_size(px(10.5))
                    .font_weight(if active {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::MEDIUM
                    })
                    .text_color(rgb(if active { ds.text } else { ds.muted }))
                    .tooltip(move |window, cx| Tooltip::new(tip).build(window, cx))
                    .when(active, |el| el.child(led_dot(color, 4.5, true)))
                    .child(label)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.pattern_editor.mixer_open = false;
                            this.pattern_editor.roll.piece = None;
                            this.pattern_editor.view_mode = mode;
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    )
            }),
        );
        view_capsule = view_capsule.child(
            flat_control(ds, in_mixer, ds.cyan)
                .id("drums-mixer-toggle")
                .h(px(22.0))
                .px(px(8.0))
                .gap(px(5.0))
                .rounded(px(ds.radius_sm))
                .text_size(px(10.5))
                .font_weight(if in_mixer {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::MEDIUM
                })
                .text_color(rgb(if in_mixer { ds.text } else { ds.muted }))
                .tooltip(move |window, cx| Tooltip::new(tip_mixer).build(window, cx))
                .when(in_mixer, |el| el.child(led_dot(ds.cyan, 4.5, true)))
                .child(self.tr("drums.toolbar.mixer"))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        this.pattern_editor.mixer_open = !this.pattern_editor.mixer_open;
                        this.mixer_drag = None;
                        cx.stop_propagation();
                        cx.notify();
                    }),
                ),
        );
        if let Some(piece_name) = roll_piece_name.filter(|_| in_roll) {
            view_capsule = view_capsule.child(
                flat_control(ds, true, ds.cyan)
                    .id("drum-roll-tab")
                    .h(px(22.0))
                    .px(px(8.0))
                    .gap(px(4.0))
                    .rounded(px(ds.radius_sm))
                    .text_size(px(10.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(ds.text))
                    .tooltip(|window, cx| Tooltip::new("Close Drum Roll").build(window, cx))
                    .child(led_dot(ds.cyan, 4.5, true))
                    .child(format!("Roll · {piece_name} ×"))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.pattern_editor.roll.piece = None;
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            );
        }

        let top_row = div()
            .flex()
            .flex_wrap()
            .w_full()
            .min_w_0()
            .items_center()
            .justify_between()
            .gap(px(6.0))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(6.0))
                    .child(view_capsule)
                    .child(mode_capsule),
            )
            .child(kit_capsule);

        let context_row = (in_steps || in_pads || in_roll).then(|| {
            div()
                .flex()
                .flex_wrap()
                .w_full()
                .min_w_0()
                .items_center()
                .gap(px(6.0))
                .child(pattern_capsule)
                .child(bars_capsule)
                .when_some(page_capsule, |row, cap| row.child(cap))
        });

        div()
            .id("drum-pattern-controls")
            .flex()
            .flex_col()
            .flex_shrink_0()
            .w_full()
            .min_w_0()
            .gap(px(5.0))
            .px(px(8.0))
            .py(px(6.0))
            .bg(rgb(ds.bg))
            .border_b_1()
            .border_color(rgba(if ds.is_dark() { 0xffffff0d } else { 0x0f172a12 }))
            .child(top_row)
            .when_some(context_row, |panel, row| panel.child(row))
    }

    fn render_kit_actions_drawer(&self, cx: &mut Context<Self>) -> Div {
        let ds = &self.ds;
        let session = &self.pattern_editor.session;
        let pattern = session.active_pattern();
        let has_notes = !pattern.notes.notes().is_empty();
        let multiple_patterns = session.patterns.len() > 1;
        let active_id = session.active;
        let tip_dup_pat = self.tr("drums.toolbar.duplicate_tooltip");
        let tip_clear_pat = self.tr("drums.toolbar.clear_tooltip");
        let tip_del_pat = self.tr("drums.toolbar.delete_pattern_tooltip");
        let tip_place_copy = self.tr("drums.toolbar.place_copy_tooltip");
        let tip_save_kit = self.tr("drums.toolbar.save_kit_tooltip");
        let tip_load_kit = self.tr("drums.toolbar.load_kit_tooltip");

        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(6.0))
            .px(px(10.0))
            .py(px(5.0))
            .flex_shrink_0()
            .bg(rgb(ds.panel))
            .border_b_1()
            .border_color(rgba(if ds.is_dark() { 0xffffff0d } else { 0x0f172a12 }))
            .child(
                flat_control(ds, false, ds.accent)
                    .id("drum-dup-pattern")
                    .h(px(22.0))
                    .px(px(8.0))
                    .rounded(px(ds.radius_sm))
                    .text_size(px(10.5))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(ds.text))
                    .tooltip(move |window, cx| Tooltip::new(tip_dup_pat).build(window, cx))
                    .child(self.tr("drums.toolbar.duplicate"))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.apply_pattern_action(PatternAction::Duplicate);
                            this.pattern_editor.options = None;
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            )
            .child(
                flat_control(ds, false, ds.warning)
                    .id("drum-clear-pattern")
                    .h(px(22.0))
                    .px(px(8.0))
                    .rounded(px(ds.radius_sm))
                    .text_size(px(10.5))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(ds.muted))
                    .when(!has_notes, |el| el.opacity(0.45))
                    .tooltip(move |window, cx| Tooltip::new(tip_clear_pat).build(window, cx))
                    .child(self.tr("drums.toolbar.clear"))
                    .when(has_notes, |el| {
                        el.on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                this.apply_pattern_action(PatternAction::ClearPattern);
                                this.pattern_editor.options = None;
                                cx.stop_propagation();
                                cx.notify();
                            }),
                        )
                    }),
            )
            .when(multiple_patterns, |drawer| {
                drawer.child(
                    flat_control(ds, false, ds.danger)
                        .id("drum-delete-pattern")
                        .h(px(22.0))
                        .px(px(8.0))
                        .rounded(px(ds.radius_sm))
                        .text_size(px(10.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(ds.danger))
                        .tooltip(move |window, cx| Tooltip::new(tip_del_pat).build(window, cx))
                        .child("×")
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                this.apply_pattern_action(PatternAction::DeletePattern(active_id));
                                this.pattern_editor.options = None;
                                cx.stop_propagation();
                                cx.notify();
                            }),
                        ),
                )
            })
            .child(
                div()
                    .w(px(1.0))
                    .h(px(14.0))
                    .mx(px(2.0))
                    .bg(rgba(if ds.is_dark() { 0xffffff14 } else { 0x0f172a18 })),
            )
            .child(
                flat_control(ds, false, ds.accent)
                    .id("send-drums-to-arrangement")
                    .h(px(22.0))
                    .px(px(8.0))
                    .rounded(px(ds.radius_sm))
                    .text_size(px(10.5))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(ds.text))
                    .tooltip(move |window, cx| Tooltip::new(tip_place_copy).build(window, cx))
                    .child(self.tr("drums.toolbar.place_copy"))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.place_drum_copy_at_cursor();
                            this.pattern_editor.options = None;
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            )
            .child(
                flat_control(ds, false, ds.cyan)
                    .id("drum-save-kit")
                    .h(px(22.0))
                    .px(px(8.0))
                    .rounded(px(ds.radius_sm))
                    .text_size(px(10.5))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(ds.muted))
                    .tooltip(move |window, cx| Tooltip::new(tip_save_kit).build(window, cx))
                    .child(self.tr("drums.toolbar.save_kit"))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.pattern_editor.options = None;
                            this.save_drum_kit_dialog(cx);
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            )
            .child(
                flat_control(ds, false, ds.cyan)
                    .id("drum-load-kit")
                    .h(px(22.0))
                    .px(px(8.0))
                    .rounded(px(ds.radius_sm))
                    .text_size(px(10.5))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(ds.muted))
                    .tooltip(move |window, cx| Tooltip::new(tip_load_kit).build(window, cx))
                    .child(self.tr("drums.toolbar.load_kit"))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.pattern_editor.options = None;
                            this.load_drum_kit_dialog(cx);
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            )
    }

    fn render_grid_picker_drawer(&self, cx: &mut Context<Self>) -> Div {
        let ds = &self.ds;
        let pattern = self.pattern_editor.session.active_pattern();
        div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .px(px(10.0))
            .py(px(5.0))
            .flex_shrink_0()
            .bg(rgb(ds.panel))
            .border_b_1()
            .border_color(rgba(if ds.is_dark() { 0xffffff0d } else { 0x0f172a12 }))
            .child(
                div()
                    .text_size(px(10.5))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(ds.muted))
                    .child(self.tr("drums.toolbar.step_subdivision")),
            )
            .children([8u16, 16, 32, 64].into_iter().map(|denominator| {
                let grid = NoteGrid::new(denominator).expect("predefined subdivision");
                let active = grid == pattern.grid;
                flat_control(ds, active, ds.cyan)
                    .h(px(22.0))
                    .px(px(9.0))
                    .gap(px(5.0))
                    .rounded(px(ds.radius_sm))
                    .text_size(px(10.5))
                    .font_weight(if active {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::MEDIUM
                    })
                    .text_color(rgb(if active { ds.text } else { ds.muted }))
                    .when(active, |el| el.child(led_dot(ds.cyan, 4.5, true)))
                    .child(format!("1/{denominator} · {}", grid_note_name(denominator)))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.apply_pattern_action(PatternAction::Grid(grid));
                            this.pattern_editor.options = None;
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    )
            }))
    }

    fn drum_action_chip(
        &self,
        label: impl Into<SharedString>,
        active: bool,
        action: PatternAction,
        cx: &mut Context<Self>,
    ) -> Div {
        flat_control(&self.ds, active, self.ds.accent)
            .h(px(22.0))
            .px(px(8.0))
            .rounded(px(self.ds.radius_sm))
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

    pub(in crate::ui) fn render_drum_lane_menu(
        &self,
        window: &gpui::Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        use crate::ui::components::context_menu::{
            context_menu, menu_panel, menu_row, menu_separator,
        };
        let ds = &self.ds;
        let menu = self.pattern_editor.lane_menu.expect("lane menu open");
        let lane = menu.lane;
        let piece_info = self
            .pattern_editor
            .session
            .kit
            .pieces
            .get(lane)
            .map(|piece| {
                (
                    piece.id,
                    piece.name.clone(),
                    piece.layers.first().map(|layer| layer.source.clone()),
                )
            });
        let piece_name = piece_info
            .as_ref()
            .map(|(_, name, _)| name.clone())
            .unwrap_or_else(|| "Lane".into());
        let has_copied = self.pattern_editor.copied_lane.is_some();

        let action_row = |label: &'static str, action: PatternAction, cx: &mut Context<Self>| {
            menu_row(ds, label, false, false)
                .hover(|row| row.bg(rgb(ds.selection_background())))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        this.apply_pattern_action(action.clone());
                        cx.stop_propagation();
                        cx.notify();
                    }),
                )
        };

        let section = |title: &'static str| {
            div()
                .flex_shrink_0()
                .px_2()
                .pt(px(4.0))
                .pb(px(2.0))
                .text_size(px(ds.font_size_xs - 1.0))
                .text_color(rgb(ds.accent))
                .child(title)
        };

        let mut panel = menu_panel(ds, 248.0)
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .flex_shrink_0()
                    .px_2()
                    .py(px(3.0))
                    .text_xs()
                    .text_color(rgb(ds.text))
                    .truncate()
                    .child(piece_name),
            )
            .child(menu_separator(ds));

        let has_piece = piece_info.is_some();
        if let Some((piece_id, _, first_source)) = piece_info {
            panel = panel
                .child(section("Sample"))
                .child(
                    menu_row(ds, "Replace sample…", false, false)
                        .hover(|row| row.bg(rgb(ds.selection_background())))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                this.pattern_editor.lane_menu = None;
                                let target = match &first_source {
                                    Some(prev) => {
                                        DrumSampleTarget::ReplaceLayer(piece_id, 0, prev.clone())
                                    }
                                    None => DrumSampleTarget::AddLayer(piece_id),
                                };
                                this.choose_drum_sample(target, cx);
                                cx.stop_propagation();
                                cx.notify();
                            }),
                        ),
                )
                .child(
                    menu_row(ds, "+ Add velocity layer…", false, false)
                        .hover(|row| row.bg(rgb(ds.selection_background())))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                this.pattern_editor.lane_menu = None;
                                this.choose_drum_sample(DrumSampleTarget::AddLayer(piece_id), cx);
                                cx.stop_propagation();
                                cx.notify();
                            }),
                        ),
                )
                .child(menu_separator(ds));
        }

        if let Some(step) = menu.step {
            panel = panel
                .child(action_row(
                    "Split hit (Roll)",
                    PatternAction::SplitStep { lane, step },
                    cx,
                ))
                .child(menu_separator(ds));
        }

        panel = panel
            .child(section("Fill"))
            .child(action_row(
                "Fill every 2 steps",
                PatternAction::FillLane { lane, every: 2 },
                cx,
            ))
            .child(action_row(
                "Fill every 4 steps",
                PatternAction::FillLane { lane, every: 4 },
                cx,
            ))
            .child(action_row(
                "Fill every 8 steps",
                PatternAction::FillLane { lane, every: 8 },
                cx,
            ))
            .child(action_row(
                "Fill every 16 steps",
                PatternAction::FillLane { lane, every: 16 },
                cx,
            ))
            .child(menu_separator(ds))
            .child(section("Clone & MIDI"))
            .child(action_row(
                "Shadow Clone (MIDI only)",
                PatternAction::CloneLane {
                    lane,
                    keep_layers: false,
                    copy_midi: true,
                },
                cx,
            ))
            .child(action_row(
                "Clone (piece + pattern)",
                PatternAction::CloneLane {
                    lane,
                    keep_layers: true,
                    copy_midi: true,
                },
                cx,
            ))
            .child(action_row(
                "Clone instrument (empty)",
                PatternAction::CloneLane {
                    lane,
                    keep_layers: true,
                    copy_midi: false,
                },
                cx,
            ))
            .child(action_row(
                "Copy lane MIDI",
                PatternAction::CopyLaneMidi(lane),
                cx,
            ));

        if has_copied {
            panel = panel.child(action_row(
                "Paste MIDI into this lane",
                PatternAction::PasteLaneMidi(lane),
                cx,
            ));
        }

        let can_delete_pattern = self.pattern_editor.session.patterns.len() > 1;
        let active_pattern = self.pattern_editor.session.active;
        panel = panel
            .child(menu_separator(ds))
            .child(section("Step editing"))
            .child(action_row(
                "Shift ← 1 step",
                PatternAction::ShiftLane { lane, steps: -1 },
                cx,
            ))
            .child(action_row(
                "Shift → 1 step",
                PatternAction::ShiftLane { lane, steps: 1 },
                cx,
            ))
            .child(action_row(
                "Invert steps",
                PatternAction::InvertLane(lane),
                cx,
            ))
            .child(action_row("Clear lane", PatternAction::ClearLane(lane), cx))
            .child(menu_separator(ds))
            .child(action_row(
                "Duplicate full pattern",
                PatternAction::Duplicate,
                cx,
            ))
            .child(action_row(
                "Clear full pattern",
                PatternAction::ClearPattern,
                cx,
            ))
            .when(can_delete_pattern, |panel| {
                panel.child(action_row(
                    "Delete current pattern",
                    PatternAction::DeletePattern(active_pattern),
                    cx,
                ))
            })
            .child(menu_separator(ds))
            .child(
                menu_row(ds, "Remove kit piece", false, false)
                    .text_color(rgb(ds.danger))
                    .hover({
                        let danger = ds.danger;
                        move |row| row.bg(rgba((danger << 8) | 0x26))
                    })
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.apply_pattern_action(PatternAction::RemovePiece(lane));
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            );

        let close = std::rc::Rc::new(cx.listener(|this, _, _, cx| {
            this.pattern_editor.lane_menu = None;
            cx.notify();
        }));
        let row_count = 15
            + usize::from(has_piece) * 2
            + usize::from(menu.step.is_some())
            + usize::from(has_copied)
            + usize::from(can_delete_pattern);
        let section_count = 3 + usize::from(has_piece);
        let sep_count = 4 + usize::from(has_piece) + usize::from(menu.step.is_some());
        let estimated_h = px(row_count as f32 * 24.0
            + section_count as f32 * 20.0
            + sep_count as f32 * 9.0
            + 36.0);
        let viewport = window.viewport_size();
        let margin = px(8.0);
        // Reserve space for the bottom status bar so the menu stays clear of it and scrolls inside small viewports.
        let bottom_reserve = px(32.0);
        let max_height = (viewport.height - margin - bottom_reserve).max(px(140.0));
        let fitted_height = estimated_h.min(max_height);
        let x = menu
            .position
            .x
            .min((viewport.width - px(256.0)).max(margin))
            .max(margin);
        let y = menu
            .position
            .y
            .min((viewport.height - bottom_reserve - fitted_height).max(margin))
            .max(margin);
        let panel_max_h = (viewport.height - bottom_reserve - y).max(px(140.0));
        context_menu(
            gpui::point(x, y),
            close,
            panel
                .id("drum-lane-context-menu")
                .max_h(panel_max_h)
                .overflow_y_scroll(),
        )
    }
}
