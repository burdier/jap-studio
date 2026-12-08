//! Ableton Live 13-inspired flat segmented toolbar and strip primitives for Drums.
use crate::ui::{
    DawApp, DesignSystem,
    components::{
        button::{machined_bevel, machined_fill, recessed_fill},
        meter::track_peak_meter,
    },
    design::blend_color,
    pattern_editor::{DrumSampleTarget, DrumViewMode, PatternAction, PatternOptions},
};
use elevate::musical::drums::DrumPlaybackSource;
use gpui::{
    Context, Div, FontWeight, MouseButton, Stateful, component::tooltip::Tooltip, div, prelude::*,
    px, rgb, rgba,
};

pub(super) fn hairline(ds: &DesignSystem) -> u32 {
    if ds.is_dark() { 0xffffff14 } else { 0x0f172a1c }
}

/// Matte bordered container for joined segmented tabs or controls.
pub(super) fn studio_segmented_group(ds: &DesignSystem) -> Div {
    div()
        .h(px(22.0))
        .flex_shrink_0()
        .flex()
        .items_center()
        .rounded(px(2.5))
        .bg(recessed_fill(ds, ds.panel_dark))
        .border_1()
        .border_color(rgba(hairline(ds)))
        .overflow_hidden()
}

/// Segment inside a `studio_segmented_group` with a bottom indicator bar when active.
pub(super) fn studio_segment(ds: &DesignSystem, active: bool, first: bool, accent: u32) -> Div {
    let dark = ds.is_dark();
    let active_bg = if dark {
        blend_color(ds.panel_hover, ds.text, 8)
    } else {
        blend_color(ds.panel, 0xffffff, 48)
    };
    let hover_bg = if dark {
        blend_color(ds.panel_hover, ds.text, 4)
    } else {
        blend_color(ds.panel_hover, 0xffffff, 24)
    };
    div()
        .relative()
        .h_full()
        .px(px(8.0))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .gap(px(4.0))
        .text_size(px(10.5))
        .font_weight(if active {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::MEDIUM
        })
        .text_color(rgb(if active { ds.text } else { ds.muted }))
        .when(!first, |el| {
            el.border_l_1().border_color(rgba(hairline(ds)))
        })
        .when(active, |el| el.bg(rgb(active_bg)))
        .hover(move |style| style.bg(rgb(hover_bg)))
        .cursor_pointer()
        .when(active, |el| {
            el.child(
                div()
                    .absolute()
                    .bottom_0()
                    .left_0()
                    .right_0()
                    .h(px(2.0))
                    .bg(rgb(accent)),
            )
        })
}

/// Standalone flat studio control button aligned to the 22px strip height.
pub(super) fn studio_tool_btn(ds: &DesignSystem, active: bool, accent: u32) -> Div {
    let dark = ds.is_dark();
    let bg = if active {
        blend_color(ds.panel_hover, accent, if dark { 16 } else { 12 })
    } else if dark {
        ds.panel_dark
    } else {
        blend_color(ds.panel_hover, 0xffffff, 35)
    };
    let hover_bg = machined_fill(
        ds,
        blend_color(ds.panel_hover, accent, if dark { 12 } else { 8 }),
    );
    let border = if active {
        rgba((accent << 8) | if dark { 0x62 } else { 0x54 })
    } else {
        rgba(hairline(ds))
    };
    div()
        .h(px(22.0))
        .px(px(8.0))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .gap(px(4.0))
        .rounded(px(2.5))
        .text_size(px(10.5))
        .font_weight(if active {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::MEDIUM
        })
        .text_color(rgb(if active { ds.text } else { ds.muted }))
        .bg(machined_fill(ds, bg))
        .border_1()
        .border_color(border)
        .shadow(machined_bevel(ds, active))
        .hover(move |style| style.bg(hover_bg))
        .cursor_pointer()
}

pub(super) fn studio_divider(ds: &DesignSystem) -> Div {
    div()
        .w(px(1.0))
        .h(px(14.0))
        .mx(px(2.0))
        .flex_shrink_0()
        .bg(rgba(hairline(ds)))
}

impl DawApp {
    /// Two-tier flat segmented studio toolbar matching modern Live clip/sequencer bars.
    pub(super) fn render_drum_toolbar(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let ds = &self.ds;
        let editor = &self.pattern_editor;
        let session = &editor.session;
        let peak = self.mpc_bus_peak();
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

        let tip_add_sample = self.tr("drums.toolbar.add_sample_tooltip");
        let tip_import_midi = self.tr("drums.toolbar.import_midi_tooltip");
        let tip_sync_arr = self.tr("drums.toolbar.sync_arr_tooltip");
        let tip_recover_midi = self.tr("drums.toolbar.recover_midi_tooltip");
        let tip_inspector = self.tr("drums.toolbar.inspector_tooltip");
        let tip_mixer = self.tr("drums.toolbar.mixer_tooltip");
        let tip_bus_peak = self.tr("drums.toolbar.bus_peak_tooltip");

        // 0. Main view segmented strip (Steps | MPC Pads | Mixer | optional Roll tab)
        let mut view_group = studio_segmented_group(ds).children(
            [
                (
                    "drum-view-steps",
                    self.tr("drums.toolbar.steps"),
                    self.tr("drums.toolbar.steps_tooltip"),
                    DrumViewMode::Steps,
                    ds.accent,
                    true,
                ),
                (
                    "drum-view-pads",
                    self.tr("drums.toolbar.mpc_pads"),
                    self.tr("drums.toolbar.mpc_pads_tooltip"),
                    DrumViewMode::Pads,
                    ds.orange,
                    false,
                ),
            ]
            .into_iter()
            .map(|(id, label, tip, mode, color, first)| {
                let active = !in_mixer && !in_roll && editor.view_mode == mode;
                studio_segment(ds, active, first, color)
                    .id(id)
                    .tooltip(move |window, cx| Tooltip::new(tip).build(window, cx))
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
        view_group = view_group.child(
            studio_segment(ds, in_mixer, false, ds.cyan)
                .id("drums-mixer-toggle")
                .tooltip(move |window, cx| Tooltip::new(tip_mixer).build(window, cx))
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
            view_group = view_group.child(
                studio_segment(ds, true, false, ds.cyan)
                    .id("drum-roll-tab")
                    .tooltip(|window, cx| Tooltip::new("Close Drum Roll").build(window, cx))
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

        // 1. Playback source segmented strip (Pattern | Song | Timeline)
        let mode_group = studio_segmented_group(ds).children(
            [
                (
                    "drum-mode-pattern",
                    self.tr("drums.toolbar.mode_pattern"),
                    self.tr("drums.toolbar.mode_pattern_tooltip"),
                    DrumPlaybackSource::Pattern,
                    true,
                ),
                (
                    "drum-mode-song",
                    self.tr("drums.toolbar.mode_song"),
                    self.tr("drums.toolbar.mode_song_tooltip"),
                    DrumPlaybackSource::Song,
                    false,
                ),
                (
                    "drum-mode-timeline",
                    self.tr("drums.toolbar.mode_timeline"),
                    self.tr("drums.toolbar.mode_timeline_tooltip"),
                    DrumPlaybackSource::Arrangement,
                    false,
                ),
            ]
            .into_iter()
            .map(|(id, label, tip, source, first)| {
                let active = session.source == source;
                studio_segment(ds, active, first, ds.accent)
                    .id(id)
                    .tooltip(move |window, cx| Tooltip::new(tip).build(window, cx))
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

        // 2. Kit & sync actions cluster (flat studio controls)
        let kit_open = editor.options == Some(PatternOptions::Kit);
        let arr_synced = self.has_linked_drum_clips(session.active);
        let has_captured_midi = self.midi_capture.has_notes();
        let captured_midi_count = self.midi_capture.note_count();
        let sync_color = if arr_synced { ds.success } else { ds.accent };
        let kit_controls = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(4.0))
            .child(
                studio_tool_btn(ds, false, ds.cyan)
                    .id("add-drum-sample")
                    .text_color(rgb(ds.text))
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
                studio_tool_btn(ds, false, ds.orange)
                    .id("import-drum-midi")
                    .text_color(rgb(ds.text))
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
                studio_tool_btn(ds, arr_synced, sync_color)
                    .id("drums-sync-arrangement")
                    .text_color(rgb(if arr_synced { ds.success } else { ds.text }))
                    .tooltip(move |window, cx| Tooltip::new(tip_sync_arr).build(window, cx))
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
            .when(has_captured_midi, |bar| {
                bar.child(
                    studio_tool_btn(ds, true, ds.cyan)
                        .id("drums-recover-midi-pill")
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
            .child(studio_divider(ds))
            .when(!in_mixer, |bar| {
                bar.child(
                    studio_tool_btn(ds, editor.inspector_open, ds.accent)
                        .id("drum-inspector-toggle")
                        .tooltip(move |window, cx| Tooltip::new(tip_inspector).build(window, cx))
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
                studio_tool_btn(ds, kit_open, ds.cyan)
                    .id("drum-kit-actions-toggle")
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
                    .h(px(18.0))
                    .w(px(10.0))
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
                            .px(px(6.0))
                            .rounded(px(2.0))
                            .bg(rgb(blend_color(ds.panel_dark, ds.success, 14)))
                            .border_1()
                            .border_color(rgba((ds.success << 8) | 0x44))
                            .flex()
                            .items_center()
                            .gap(px(4.0))
                            .text_size(px(9.5))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(ds.success))
                            .tooltip(|window, cx| {
                                Tooltip::new(
                                    "MIDI focused on sequencer pads (C1/C3/C4 · does not trigger Piano Roll or tracks)",
                                )
                                .build(window, cx)
                            })
                            .child(
                                div()
                                    .w(px(4.0))
                                    .h(px(4.0))
                                    .rounded_full()
                                    .bg(rgb(ds.success)),
                            )
                            .child("MIDI → Pads"),
                    )
                },
            );

        let top_row = div()
            .flex()
            .flex_wrap()
            .w_full()
            .min_w_0()
            .items_center()
            .justify_between()
            .gap(px(6.0))
            .px(px(8.0))
            .py(px(5.0))
            .bg(machined_fill(ds, ds.panel))
            .border_b_1()
            .border_color(rgba(hairline(ds)))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(6.0))
                    .child(view_group)
                    .child(mode_group),
            )
            .child(kit_controls);

        let context_row =
            (in_steps || in_pads || in_roll).then(|| self.render_drum_context_bar(in_steps, cx));

        div()
            .id("drum-pattern-controls")
            .flex()
            .flex_col()
            .flex_shrink_0()
            .w_full()
            .min_w_0()
            .child(top_row)
            .when_some(context_row, |panel, row| panel.child(row))
    }
}
