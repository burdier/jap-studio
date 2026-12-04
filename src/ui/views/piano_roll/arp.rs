//! Visual Hay Arp panel in the Piano Roll: draggable bar sequence + parameters.
use crate::ui::{DawApp, DesignSystem, components::button::flat_control};
use elevate::musical::{
    arp::{ArpMode, ArpRate},
    midi::MidiMessage,
};
use gpui::{
    Context, Div, FontWeight, IntoElement, MouseButton, ScrollDelta, div, prelude::*, px, rgb, rgba,
};

/// Distinct colors per chord voice (matching the draggable bar visual flow).
fn voice_bar_colors(voice: u8, active: bool) -> (u32, u32) {
    if !active {
        return (0x262930, 0x4b5260);
    }
    match voice % 6 {
        0 => (0x18472b, 0x3b82f6), // forest green + soft blue border
        1 => (0x1c3f63, 0xd97777), // deep blue + soft coral border
        2 => (0x5c272c, 0xc26d6d), // warm crimson
        3 => (0x5e451b, 0xe0a44c), // golden amber
        4 => (0x412c63, 0xa78bfa), // violet
        _ => (0x184c57, 0x38bdf8), // deep cyan
    }
}

impl DawApp {
    pub(in crate::ui) fn audition_arp_step(&mut self, index: usize) {
        let Some(step) = self.piano_roll.arp.steps.get(index).copied() else {
            return;
        };
        if !step.active {
            return;
        }
        let base = 48 + (self.piano_roll.scale_root % 12);
        let intervals: [u8; 4] = if self.piano_roll.scale_minor {
            [0, 3, 7, 10]
        } else {
            [0, 4, 7, 11]
        };
        let chord: Vec<(u8, u8)> = intervals.iter().map(|&s| (base + s, 100)).collect();
        let Some((pitch, vel)) = self.piano_roll.arp.resolve_step(&chord, index) else {
            return;
        };
        self.sync_midi_focus();
        if let Some(prev) = self.piano_roll.audition_note.take() {
            self.apply_midi([MidiMessage::NoteOff { note: prev }]);
        }
        self.apply_midi([MidiMessage::NoteOn {
            note: pitch,
            velocity: vel,
        }]);
        self.piano_roll.audition_note = Some(pitch);
    }

    pub(in crate::ui) fn stop_arp_audition_note(&mut self) {
        if let Some(prev) = self.piano_roll.audition_note.take() {
            self.apply_midi([MidiMessage::NoteOff { note: prev }]);
        }
    }

    pub(in crate::ui) fn sync_live_clip_arp(&mut self) {
        let Some(clip) = self.timeline.midi_clip.as_mut() else {
            return;
        };
        if clip.arp.is_none() {
            return;
        }
        clip.arp = Some(self.piano_roll.arp.clone());
        self.publish_clip_edit();
        self.refresh_project_dirty();
    }

    pub(in crate::ui) fn toggle_clip_arp(&mut self, cx: &mut Context<Self>) {
        let Some(clip) = self.timeline.midi_clip.as_mut() else {
            self.status_message = "Open a MIDI clip to enable Hay Arp".into();
            return;
        };
        if clip.props.locked {
            self.status_message = "Clip locked".into();
            self.piano_roll.hint = self.status_message.clone();
            return;
        }
        let activating = clip.arp.is_none();
        clip.arp = if activating {
            Some(self.piano_roll.arp.clone())
        } else {
            None
        };
        let has_notes = !clip.pattern.notes().is_empty();
        let preview_count = if activating && has_notes {
            clip.playback_pattern().notes().len()
        } else {
            0
        };
        self.publish_clip_edit();
        self.refresh_project_dirty();
        self.commit_history_now(if activating {
            "Enable Hay Arp"
        } else {
            "Disable Hay Arp"
        });
        self.status_message = if activating {
            if has_notes {
                format!(
                    "⚡ Hay Arp ON (read-only · {preview_count} notes · {})",
                    self.piano_roll.arp.rate.label()
                )
            } else {
                "⚡ Hay Arp ON (draw chords or notes for Arp to read live)".into()
            }
        } else {
            "Hay Arp OFF · playing original notes".into()
        };
        self.piano_roll.hint = self.status_message.clone();
        cx.notify();
    }

    pub(in crate::ui) fn bake_arp_to_active_clip(&mut self, cx: &mut Context<Self>) {
        let Some(clip) = self.timeline.midi_clip.as_ref() else {
            return;
        };
        if clip.props.locked {
            self.status_message = "Clip locked".into();
            self.piano_roll.hint = self.status_message.clone();
            return;
        }
        let Ok(pattern) = clip.bake_arp(&self.piano_roll.arp) else {
            return;
        };
        let count = pattern.notes().len();
        let selected: Vec<_> = pattern.notes().iter().map(|n| n.id).collect();
        if let Some(clip) = self.timeline.midi_clip.as_mut() {
            clip.replace_pattern(pattern);
            clip.arp = None;
        }
        self.piano_roll.selected = selected.first().copied();
        self.piano_roll.selected_notes = selected;
        self.publish_clip_edit();
        self.refresh_project_dirty();
        self.commit_history_now("Bake arpeggio to notes");
        self.status_message = format!("⬇ Baked {count} arpeggio notes into clip");
        self.piano_roll.hint = self.status_message.clone();
        cx.notify();
    }

    pub(super) fn render_roll_arp_panel(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let ds = &self.ds;
        let arp_active = self
            .timeline
            .midi_clip
            .as_ref()
            .is_some_and(|c| c.arp.is_some());
        let has_notes = self
            .timeline
            .midi_clip
            .as_ref()
            .is_some_and(|c| !c.pattern.notes().is_empty());
        let arp = &self.piano_roll.arp;
        let drag_from = self.piano_roll.arp_drag_from;
        let drag_over = self.piano_roll.arp_drag_over;

        // Left box: visual sequence of draggable horizontal bars (Arp).
        let mut sequence_rows = div()
            .flex()
            .flex_col()
            .gap(px(5.0))
            .w_full()
            .min_w_0()
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    if let (Some(from), Some(to)) = (
                        this.piano_roll.arp_drag_from.take(),
                        this.piano_roll.arp_drag_over.take(),
                    ) && this.piano_roll.arp.move_step(from, to)
                    {
                        this.sync_live_clip_arp();
                        this.piano_roll.hint =
                            format!("Hay Arp · step {} moved to position {}", from + 1, to + 1);
                    }
                    this.stop_arp_audition_note();
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.piano_roll.arp_drag_from = None;
                    this.piano_roll.arp_drag_over = None;
                    this.stop_arp_audition_note();
                    cx.notify();
                }),
            );

        for (index, step) in arp.steps.iter().copied().enumerate() {
            let (bg_col, border_col) = voice_bar_colors(step.voice, step.active);
            let is_dragging = drag_from == Some(index);
            let is_target = drag_from.is_some() && drag_over == Some(index) && !is_dragging;
            // Subtle horizontal offset by voice so the visual contour is readable at a glance.
            let indent_px = f32::from(step.voice.min(4)) * 7.0;
            let oct_tag = if step.octave_offset > 0 {
                format!(" +{}o", step.octave_offset)
            } else if step.octave_offset < 0 {
                format!(" {}o", step.octave_offset)
            } else {
                String::new()
            };
            let center_label = if step.active {
                format!("{}{oct_tag}", step.voice + 1)
            } else {
                format!("{} (rest)", step.voice + 1)
            };
            let can_remove = arp.steps.len() > 1;

            sequence_rows = sequence_rows.child(
                div()
                    .id(("arp-seq-slot", index))
                    .w_full()
                    .pl(px(indent_px))
                    .pr(px((28.0 - indent_px).max(0.0)))
                    .on_mouse_move(cx.listener(move |this, _, _, cx| {
                        if this.piano_roll.arp_drag_from.is_some()
                            && this.piano_roll.arp_drag_over != Some(index)
                        {
                            this.piano_roll.arp_drag_over = Some(index);
                            cx.notify();
                        }
                    }))
                    .child(
                        div()
                            .id(("arp-seq-bar", index))
                            .h(px(26.0))
                            .w_full()
                            .px(px(7.0))
                            .rounded(px(5.0))
                            .bg(rgb(bg_col))
                            .border_1()
                            .border_color(rgb(if is_target {
                                ds.accent
                            } else if is_dragging {
                                ds.text
                            } else {
                                border_col
                            }))
                            .cursor_grab()
                            .flex()
                            .items_center()
                            .justify_between()
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, _, cx| {
                                    this.piano_roll.arp_drag_from = Some(index);
                                    this.piano_roll.arp_drag_over = Some(index);
                                    this.audition_arp_step(index);
                                    cx.stop_propagation();
                                    cx.notify();
                                }),
                            )
                            .on_mouse_down(
                                MouseButton::Right,
                                cx.listener(move |this, _, _, cx| {
                                    this.piano_roll.arp.toggle_step(index);
                                    this.sync_live_clip_arp();
                                    cx.stop_propagation();
                                    cx.notify();
                                }),
                            )
                            .on_scroll(cx.listener(
                                move |this, event: &gpui::ScrollEvent, _, cx| {
                                    let dy = match event.delta {
                                        ScrollDelta::Lines(p) => p.y,
                                        ScrollDelta::Pixels(p) => f32::from(p.y) / 16.0,
                                    };
                                    if dy.abs() > 0.05 {
                                        let delta = if dy > 0.0 { 1 } else { -1 };
                                        if event.modifiers.shift {
                                            this.piano_roll.arp.cycle_step_voice(index, delta);
                                        } else {
                                            this.piano_roll.arp.shift_step_octave(index, delta);
                                        }
                                        this.sync_live_clip_arp();
                                        this.audition_arp_step(index);
                                        cx.stop_propagation();
                                        cx.notify();
                                    }
                                },
                            ))
                            .child(
                                div()
                                    .text_size(px(9.5))
                                    .text_color(rgba((ds.text << 8) | 0x88))
                                    .child(format!("⋮ {}", index + 1)),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(rgb(if step.active { ds.text } else { ds.muted }))
                                    .child(center_label),
                            )
                            .child(div().flex().items_center().gap(px(3.0)).when(
                                can_remove,
                                |el| {
                                    el.child(
                                        div()
                                            .id(("arp-del-step", index))
                                            .px(px(3.0))
                                            .text_size(px(9.5))
                                            .text_color(rgba((ds.text << 8) | 0x99))
                                            .cursor_pointer()
                                            .hover(|h| h.text_color(rgb(ds.danger)))
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(move |this, _, _, cx| {
                                                    this.piano_roll.arp.remove_step(index);
                                                    this.sync_live_clip_arp();
                                                    cx.stop_propagation();
                                                    cx.notify();
                                                }),
                                            )
                                            .child("✕"),
                                    )
                                },
                            )),
                    ),
            );
        }

        let left_sequence_box =
            div()
                .flex_1()
                .min_w_0()
                .p(px(8.0))
                .rounded(px(9.0))
                .bg(rgb(ds.panel))
                .border_1()
                .border_color(rgba((ds.warning << 8) | 0x80))
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_size(px(11.0))
                                .font_weight(FontWeight::BOLD)
                                .text_color(rgb(ds.cyan))
                                .child("Arp"),
                        )
                        .child(
                            flat_control(ds, false, ds.accent)
                                .id("arp-add-step")
                                .h(px(19.0))
                                .px(px(6.0))
                                .rounded(px(ds.radius_sm))
                                .text_size(px(9.5))
                                .text_color(rgb(ds.text))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, _, cx| {
                                        this.piano_roll.arp.add_step();
                                        this.sync_live_clip_arp();
                                        cx.stop_propagation();
                                        cx.notify();
                                    }),
                                )
                                .child("+ Step"),
                        ),
                )
                .child(sequence_rows)
                .child(div().text_size(px(9.0)).text_color(rgb(ds.muted)).child(
                    "Drag to reorder · Wheel: octave · Shift+wheel: voice · Right-click: rest",
                ));

        // Right box: arpeggiator parameters.
        let rate_row =
            div()
                .flex()
                .flex_wrap()
                .gap(px(3.0))
                .children(ArpRate::ALL.into_iter().map(|rate| {
                    let active = arp.rate == rate;
                    flat_control(ds, active, ds.cyan)
                        .id(("arp-rate", rate as usize))
                        .h(px(20.0))
                        .px(px(5.0))
                        .rounded(px(ds.radius_sm))
                        .text_size(px(9.5))
                        .text_color(rgb(if active { ds.text } else { ds.muted }))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                this.piano_roll.arp.rate = rate;
                                this.sync_live_clip_arp();
                                cx.stop_propagation();
                                cx.notify();
                            }),
                        )
                        .child(rate.label())
                }));

        let mode_row =
            div()
                .flex()
                .flex_wrap()
                .gap(px(3.0))
                .children(ArpMode::ALL.into_iter().map(|mode| {
                    let active = arp.mode == mode;
                    flat_control(ds, active, ds.accent)
                        .id(("arp-mode", mode as usize))
                        .h(px(20.0))
                        .px(px(5.0))
                        .rounded(px(ds.radius_sm))
                        .text_size(px(9.5))
                        .text_color(rgb(if active { ds.text } else { ds.muted }))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                this.piano_roll.arp.apply_mode(mode);
                                this.sync_live_clip_arp();
                                cx.stop_propagation();
                                cx.notify();
                            }),
                        )
                        .child(mode.label())
                }));

        let oct_row = div()
            .flex()
            .items_center()
            .gap(px(3.0))
            .children((1u8..=4).map(|oct| {
                let active = arp.octaves == oct;
                flat_control(ds, active, ds.cyan)
                    .id(("arp-oct", usize::from(oct)))
                    .h(px(20.0))
                    .px(px(7.0))
                    .rounded(px(ds.radius_sm))
                    .text_size(px(9.5))
                    .text_color(rgb(if active { ds.text } else { ds.muted }))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.piano_roll.arp.set_octaves(oct);
                            this.sync_live_clip_arp();
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    )
                    .child(format!("{oct}x"))
            }));

        let gate_pct = arp.gate_pct;
        let swing_pct = arp.swing_pct;

        let right_params_box = div()
            .w(px(154.0))
            .flex_shrink_0()
            .p(px(8.0))
            .rounded(px(9.0))
            .bg(rgb(ds.panel))
            .border_1()
            .border_color(rgba((ds.cyan << 8) | 0x77))
            .flex()
            .flex_col()
            .gap(px(7.0))
            .child(
                div()
                    .text_size(px(10.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(ds.cyan))
                    .child("Parameters"),
            )
            .child(param_group(ds, "RATE", rate_row))
            .child(param_group(ds, "ORDER", mode_row))
            .child(param_group(ds, "OCTAVES", oct_row))
            .child(stepper_row(
                ds,
                "Gate",
                format!("{gate_pct}%"),
                "arp-gate-dec",
                "arp-gate-inc",
                cx.listener(move |this, _, _, cx| {
                    this.piano_roll.arp.set_gate(gate_pct.saturating_sub(10));
                    this.sync_live_clip_arp();
                    cx.stop_propagation();
                    cx.notify();
                }),
                cx.listener(move |this, _, _, cx| {
                    this.piano_roll.arp.set_gate(gate_pct.saturating_add(10));
                    this.sync_live_clip_arp();
                    cx.stop_propagation();
                    cx.notify();
                }),
            ))
            .child(stepper_row(
                ds,
                "Swing",
                format!("{swing_pct}%"),
                "arp-swing-dec",
                "arp-swing-inc",
                cx.listener(move |this, _, _, cx| {
                    this.piano_roll.arp.set_swing(swing_pct.saturating_sub(5));
                    this.sync_live_clip_arp();
                    cx.stop_propagation();
                    cx.notify();
                }),
                cx.listener(move |this, _, _, cx| {
                    this.piano_roll.arp.set_swing(swing_pct.saturating_add(5));
                    this.sync_live_clip_arp();
                    cx.stop_propagation();
                    cx.notify();
                }),
            ));

        // Bottom action bar: non-destructive read-only toggle + optional Bake to notes.
        let action_bar = div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .child(
                flat_control(
                    ds,
                    arp_active,
                    if arp_active { ds.success } else { ds.accent },
                )
                .id("arp-apply-clip")
                .flex_1()
                .h(px(26.0))
                .rounded(px(ds.radius_sm))
                .justify_center()
                .text_size(px(10.5))
                .font_weight(FontWeight::BOLD)
                .text_color(rgb(ds.text))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        this.toggle_clip_arp(cx);
                        cx.stop_propagation();
                    }),
                )
                .child(if arp_active {
                    "● Arp ON (Read-Only)"
                } else {
                    "⚡ Enable Arp"
                }),
            )
            .when(arp_active && has_notes, |row| {
                row.child(
                    flat_control(ds, false, ds.cyan)
                        .id("arp-bake-notes")
                        .h(px(26.0))
                        .px(px(8.0))
                        .rounded(px(ds.radius_sm))
                        .text_size(px(10.0))
                        .text_color(rgb(ds.cyan))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                this.bake_arp_to_active_clip(cx);
                                cx.stop_propagation();
                            }),
                        )
                        .child("⬇ Bake"),
                )
            });

        div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .w_full()
            .min_w_0()
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap(px(8.0))
                    .w_full()
                    .min_w_0()
                    .child(left_sequence_box)
                    .child(right_params_box),
            )
            .child(action_bar)
    }
}

fn param_group(ds: &DesignSystem, label: &'static str, content: Div) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(3.0))
        .child(
            div()
                .text_size(px(8.5))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(ds.muted))
                .child(label),
        )
        .child(content)
}

#[allow(clippy::too_many_arguments)]
fn stepper_row(
    ds: &DesignSystem,
    label: &'static str,
    value: String,
    dec_id: &'static str,
    inc_id: &'static str,
    on_dec: impl Fn(&gpui::MouseDownEvent, &mut gpui::Window, &mut gpui::App) + 'static,
    on_inc: impl Fn(&gpui::MouseDownEvent, &mut gpui::Window, &mut gpui::App) + 'static,
) -> Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .child(
            div()
                .text_size(px(9.5))
                .text_color(rgb(ds.muted))
                .child(label),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(4.0))
                .child(
                    flat_control(ds, false, ds.accent)
                        .id(dec_id)
                        .size(px(19.0))
                        .justify_center()
                        .rounded(px(ds.radius_sm))
                        .text_size(px(10.0))
                        .text_color(rgb(ds.text))
                        .on_mouse_down(MouseButton::Left, on_dec)
                        .child("−"),
                )
                .child(
                    div()
                        .w(px(34.0))
                        .text_center()
                        .text_size(px(10.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(ds.text))
                        .child(value),
                )
                .child(
                    flat_control(ds, false, ds.accent)
                        .id(inc_id)
                        .size(px(19.0))
                        .justify_center()
                        .rounded(px(ds.radius_sm))
                        .text_size(px(10.0))
                        .text_color(rgb(ds.text))
                        .on_mouse_down(MouseButton::Left, on_inc)
                        .child("+"),
                ),
        )
}
