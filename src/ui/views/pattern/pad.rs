//! Flat matte Live 13-style step tiles with proportional velocity bars and mini roll preview.
use super::steps::{beat_line, beat_surface};
use crate::ui::{DawApp, DesignSystem, design::blend_color, pattern_editor::PatternAction};
use elevate::musical::{
    model::NoteEvent,
    pitch::note_name,
    time::{Meter, PPQ},
};
use gpui::{
    Context, Div, FontWeight, IntoElement, MouseButton, canvas, component::tooltip::Tooltip, div,
    fill, point, prelude::*, px, relative, rgb, rgba, size,
};

fn velocity_fraction(velocity: u8) -> f32 {
    (f32::from(velocity) / 127.0).clamp(0.14, 1.0)
}

fn bar_divider_color(ds: &DesignSystem) -> u32 {
    blend_color(ds.border, ds.text, 28)
}

impl DawApp {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn render_drum_pad(
        &self,
        lane: usize,
        step: usize,
        notes: &[NoteEvent],
        color: u32,
        selected: bool,
        lead: Option<u8>,
        timing_delta: i64,
        page_start: i64,
        page_end: i64,
        visible_steps: usize,
        cx: &mut Context<Self>,
    ) -> Div {
        let ds = &self.ds;
        let dark = ds.is_dark();
        let occupied = !notes.is_empty();
        let hits = notes.len();
        let meter = self.timeline.meter;
        let step_ticks = self.pattern_editor.ticks_per_step().max(1);
        let at = step as i64 * step_ticks;
        let span = step_ticks.min(page_end - at).max(1);
        let page_span = (page_end - page_start).max(1);
        let frac = span as f32 / page_span as f32;
        let is_beat_start = at % meter.ticks_per_beat().max(1) == 0;
        let is_bar_divider = at > page_start && at % meter.ticks_per_bar().max(1) == 0;
        let aligned = notes.first().is_some_and(|note| note.start.0 == at);
        let offset_active = occupied && timing_delta != 0;

        let col_bg = beat_surface(ds, meter, at);
        let idle_bg = blend_color(col_bg, ds.panel_dark, if dark { 52 } else { 42 });
        let lead_1 = blend_color(ds.cyan, ds.accent, 45);
        let lead_2 = blend_color(ds.accent, ds.muted, 35);
        let playhead_tint = match lead {
            Some(0) => Some(ds.cyan),
            Some(1) => Some(lead_1),
            Some(2) => Some(lead_2),
            _ => None,
        };

        let tile_bg = if occupied {
            let base = blend_color(ds.panel_dark, color, if aligned { 18 } else { 12 });
            match lead {
                Some(0) => blend_color(base, ds.cyan, 26),
                Some(1) => blend_color(base, lead_1, 14),
                _ => base,
            }
        } else {
            match lead {
                Some(0) => blend_color(idle_bg, ds.cyan, 26),
                Some(1) => blend_color(idle_bg, lead_1, 14),
                Some(2) => blend_color(idle_bg, lead_2, 8),
                _ => idle_bg,
            }
        };
        let tile_hover = if occupied {
            blend_color(tile_bg, ds.text, 10)
        } else {
            blend_color(idle_bg, ds.text, if dark { 10 } else { 8 })
        };

        let border_color = match lead {
            Some(0) => rgb(ds.cyan),
            Some(1) if occupied => rgb(blend_color(ds.panel, lead_1, 60)),
            _ if selected && occupied => rgb(blend_color(color, ds.text, 48)),
            _ if selected => rgba((ds.text << 8) | 0x88),
            _ if occupied => rgb(blend_color(color, ds.panel_dark, 22)),
            _ => rgba(if dark { 0xffffff0b } else { 0x0f172a12 }),
        };

        let first_note = notes.first();
        let root_pitch = self
            .pattern_editor
            .session
            .kit
            .pieces
            .get(lane)
            .map_or(36, |p| p.base_note());
        let first_vel = first_note.map_or(100, |n| n.velocity);
        let first_prob = first_note.map_or(100, |n| n.expression.probability);
        let first_pitch_delta =
            first_note.map_or(0, |n| i16::from(n.pitch) - i16::from(root_pitch));
        let vel_frac = velocity_fraction(first_vel);
        let prob_opacity = if first_prob < 100 {
            0.38 + 0.62 * (f32::from(first_prob) / 100.0)
        } else {
            1.0
        };
        let fill_color = match lead {
            Some(0) => blend_color(color, ds.cyan, 34),
            _ if aligned => blend_color(color, ds.panel_dark, if dark { 14 } else { 8 }),
            _ => blend_color(color, ds.panel_dark, 26),
        };
        let cap_color = if dark {
            blend_color(color, 0xffffff, 34)
        } else {
            blend_color(color, 0x0f172a, 16)
        };

        // Never render 3-digit velocity text inside narrow cells where it clips (show at <= 8 steps).
        let center_badge = first_note.and_then(|note| {
            if hits > 1 && visible_steps <= 16 {
                Some((format!("×{hits}"), ds.text, true))
            } else if first_pitch_delta != 0 && visible_steps <= 16 {
                Some((format!("{first_pitch_delta:+}"), ds.warning, true))
            } else if visible_steps <= 8 {
                Some((note.velocity.to_string(), ds.text, false))
            } else {
                None
            }
        });
        let prob_text =
            (occupied && first_prob < 100 && visible_steps <= 8).then(|| format!("{first_prob}%"));

        let pad_tooltip = first_note.map(|note| {
            let pitch_txt = if first_pitch_delta == 0 {
                note_name(note.pitch)
            } else {
                format!("{} ({first_pitch_delta:+} st)", note_name(note.pitch))
            };
            let timing_txt = if timing_delta != 0 {
                let ms = (timing_delta as f64 * 60_000.0
                    / (self.timeline.tempo.bpm() * PPQ as f64))
                    .round() as i32;
                format!(" · Offset {ms:+} ms ({timing_delta:+}t)")
            } else {
                String::new()
            };
            format!(
                "Vel {} · Prob {}% · {}{} · Wheel: vel · Shift+wheel: prob · Alt+wheel: pitch · Right-click: roll",
                note.velocity, note.expression.probability, pitch_txt, timing_txt
            )
        });

        let tile = div()
            .id(("drum-step", lane * self.pattern_editor.step_count() + step))
            .relative()
            .w_full()
            .min_w_0()
            .h(px(30.0))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(2.0))
            .overflow_hidden()
            .bg(rgb(tile_bg))
            .border_1()
            .border_color(border_color)
            .hover(move |style| style.bg(rgb(tile_hover)))
            .cursor_pointer()
            .when(!occupied, |pad| {
                let pip_color = playhead_tint.unwrap_or(ds.muted);
                let pip_alpha = if lead.is_some() {
                    0x90
                } else if is_beat_start {
                    0x50
                } else {
                    0x24
                };
                pad.child(
                    div()
                        .w(px(if is_beat_start { 3.0 } else { 2.0 }))
                        .h(px(if is_beat_start { 3.0 } else { 2.0 }))
                        .rounded(px(1.0))
                        .bg(rgba((pip_color << 8) | pip_alpha)),
                )
            })
            .when(occupied, |pad| {
                pad.child(
                    div()
                        .absolute()
                        .bottom_0()
                        .left_0()
                        .right_0()
                        .h(relative(vel_frac))
                        .opacity(prob_opacity)
                        .bg(rgb(fill_color))
                        .child(div().w_full().h(px(1.5)).bg(rgb(cap_color))),
                )
            })
            .when(offset_active, |pad| {
                let edge = div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .w(px(2.0))
                    .bg(rgb(cap_color));
                pad.child(if timing_delta > 0 {
                    edge.left_0()
                } else {
                    edge.right_0()
                })
            })
            .when(occupied && first_prob < 100 && visible_steps > 8, |pad| {
                pad.child(
                    div()
                        .absolute()
                        .top(px(2.0))
                        .right(px(2.0))
                        .w(px(3.0))
                        .h(px(3.0))
                        .rounded(px(1.0))
                        .bg(rgb(ds.cyan)),
                )
            })
            .when_some(center_badge, |pad, (label, text_col, boxed)| {
                pad.child(
                    div()
                        .relative()
                        .px(px(2.0))
                        .rounded(px(2.0))
                        .when(boxed, |el| el.bg(rgba((ds.panel_dark << 8) | 0xc8)))
                        .font_family("monospace")
                        .text_size(px(if boxed { 8.5 } else { 9.5 }))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(text_col))
                        .child(label),
                )
            })
            .when_some(prob_text, |pad, label| {
                pad.child(
                    div()
                        .absolute()
                        .bottom(px(1.0))
                        .right(px(2.0))
                        .font_family("monospace")
                        .text_size(px(7.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(ds.cyan))
                        .child(label),
                )
            })
            .when_some(pad_tooltip, |pad, tip| {
                pad.tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
            })
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, event: &gpui::MouseDownEvent, _, cx| {
                    this.pattern_editor.cursor_lane = lane;
                    this.pattern_editor.cursor_step = step;
                    if occupied {
                        this.apply_pattern_action(PatternAction::SplitStep { lane, step });
                    } else {
                        this.pattern_editor.lane_menu =
                            Some(crate::ui::pattern_editor::DrumLaneMenu {
                                lane,
                                step: None,
                                position: event.position,
                            });
                    }
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| {
                    this.pattern_editor.cursor_lane = lane;
                    this.pattern_editor.cursor_step = step;
                    this.apply_pattern_action(PatternAction::Toggle { lane, step });
                    cx.notify();
                }),
            )
            .on_scroll(cx.listener(move |this, event: &gpui::ScrollEvent, _, cx| {
                let delta = f32::from(event.delta.pixel_delta(px(24.0)).y);
                if occupied && delta != 0.0 {
                    let dir = delta.signum();
                    let action = if event.modifiers.shift {
                        PatternAction::StepProbability {
                            lane,
                            step,
                            delta: dir as i16 * 5,
                        }
                    } else if event.modifiers.alt {
                        PatternAction::StepPitch {
                            lane,
                            step,
                            delta: dir as i8,
                        }
                    } else {
                        PatternAction::Velocity {
                            lane,
                            step,
                            delta: dir as i16 * 5,
                        }
                    };
                    this.apply_pattern_action(action);
                    cx.stop_propagation();
                    cx.notify();
                }
            }));

        div()
            .relative()
            .flex_grow(frac)
            .flex_basis(px(0.0))
            .min_w_0()
            .h_full()
            .flex()
            .items_center()
            .px(px(if visible_steps <= 16 { 1.5 } else { 0.5 }))
            .bg(rgb(col_bg))
            .when(is_bar_divider, |column| {
                column.border_l_2().border_color(rgb(bar_divider_color(ds)))
            })
            .when(!is_bar_divider && is_beat_start, |column| {
                column
                    .border_l_1()
                    .border_color(rgb(beat_line(ds, meter, at)))
            })
            .child(tile)
            .children(notes.iter().map(|note| {
                let rel =
                    ((note.start.0 - at + timing_delta) as f32 / span as f32).clamp(0.05, 0.92);
                div()
                    .absolute()
                    .bottom(px(3.0))
                    .left(relative(rel))
                    .w(px(2.0))
                    .h(px(3.0))
                    .bg(rgb(if offset_active { color } else { cap_color }))
            }))
    }
}

#[cfg(feature = "p2p")]
pub(super) fn paint_step_peer(
    area: gpui::Bounds<gpui::Pixels>,
    cell: gpui::Bounds<gpui::Pixels>,
    alias: &str,
    ds: &DesignSystem,
    window: &mut gpui::Window,
    cx: &mut gpui::App,
) {
    use gpui::{Bounds, ContentMask, TextAlign, TextRun};
    if cell.left() >= area.right()
        || cell.right() <= area.left()
        || cell.top() >= area.bottom()
        || cell.bottom() <= area.top()
    {
        return;
    }
    window.with_content_mask(Some(ContentMask { bounds: area }), |window| {
        window.paint_quad(
            fill(cell, rgba(0))
                .corner_radii(px(2.0))
                .border_widths(px(1.5))
                .border_color(rgb(ds.cyan)),
        );
        let run = TextRun {
            len: alias.len(),
            font: window.text_style().font(),
            color: rgb(ds.panel_dark).into(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let line = window.text_system().shape_line(
            alias.to_owned().into(),
            px(ds.font_size_xs),
            &[run],
            None,
        );
        let height = px(ds.font_size_xs + 3.0);
        let width = (line.width + px(6.0)).min(area.size.width);
        let x = cell.left().clamp(area.left(), area.right() - width);
        let y = (cell.top() - height).max(area.top());
        window.paint_quad(
            fill(Bounds::new(point(x, y), size(width, height)), rgb(ds.cyan)).corner_radii(px(2.0)),
        );
        let _ = line.paint(
            point(x + px(3.0), y),
            height,
            TextAlign::Left,
            None,
            window,
            cx,
        );
    });
}

pub(super) fn drum_mini_roll(
    ds: &DesignSystem,
    notes: Vec<NoteEvent>,
    root: u8,
    page_start: i64,
    page_end: i64,
    meter: Meter,
    color: u32,
) -> impl IntoElement + use<> {
    let ds = ds.clone();
    let background = ds.panel_dark;
    let guide = ds.border;
    let page_span = (page_end - page_start).max(1);
    let (low, high) = notes.iter().fold((root, root), |(low, high), note| {
        (low.min(note.pitch), high.max(note.pitch))
    });
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let width = f32::from(bounds.size.width);
            let x_at = |tick: i64| px(width * (tick - page_start) as f32 / page_span as f32);
            let beat = meter.ticks_per_beat().max(1);
            for at in (page_start..page_end).step_by(beat as usize) {
                let origin = point(bounds.left() + x_at(at), bounds.top());
                let w = px(width * beat.min(page_end - at) as f32 / page_span as f32);
                window.paint_quad(fill(
                    gpui::Bounds::new(origin, size(w, bounds.size.height)),
                    rgb(beat_surface(&ds, meter, at)),
                ));
                window.paint_quad(fill(
                    gpui::Bounds::new(origin, size(px(1.0), bounds.size.height)),
                    rgb(beat_line(&ds, meter, at)),
                ));
            }
            let row =
                (f32::from(bounds.size.height) - 8.0).max(2.0) / f32::from(high - low + 1).max(5.0);
            let mid = f32::from(high - low) / 2.0;
            let y = |pitch| {
                bounds.top()
                    + bounds.size.height * 0.5
                    + px((mid - f32::from(pitch - low) - 0.5) * row)
            };
            window.paint_quad(fill(
                gpui::Bounds::new(
                    point(bounds.left(), y(root) + px(row * 0.5)),
                    size(bounds.size.width, px(1.0)),
                ),
                rgb(guide),
            ));
            for note in &notes {
                if note.start.0 + note.duration.0 <= page_start || note.start.0 >= page_end {
                    continue;
                }
                let start = note.start.0.max(page_start);
                let end = (note.start.0 + note.duration.0).min(page_end);
                let x = x_at(start);
                let span = px(width * (end - start) as f32 / page_span as f32);
                let height = (row * 0.75).max(2.0);
                window.paint_quad(
                    fill(
                        gpui::Bounds::new(
                            point(bounds.left() + x, y(note.pitch)),
                            size(span.max(px(2.0)), px(height)),
                        ),
                        rgb(blend_color(
                            background,
                            color,
                            u32::from(note.velocity) / 2 + 30,
                        )),
                    )
                    .corner_radii(px(1.0)),
                );
            }
        },
    )
    .size_full()
}

#[cfg(test)]
mod tests {
    use super::velocity_fraction;

    #[test]
    fn velocity_fraction_scales_linearly_with_visible_floor() {
        assert!((velocity_fraction(0) - 0.14).abs() < 1e-4);
        assert!((velocity_fraction(127) - 1.0).abs() < 1e-4);
        assert!(velocity_fraction(100) > velocity_fraction(50));
    }
}
