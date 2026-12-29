//! Secondary pattern, bar/grid/swing, and multi-bar page context strip for Drums.
use super::toolbar::{
    hairline, studio_divider, studio_segment, studio_segmented_group, studio_tool_btn,
};
use crate::ui::{
    DawApp,
    components::button::recessed_fill,
    pattern_editor::{PatternAction, PatternOptions},
};
use gpui::{
    Context, Div, FontWeight, MouseButton, component::tooltip::Tooltip, div, prelude::*, px, rgb,
    rgba,
};

pub(super) fn grid_note_name(denominator: u16) -> &'static str {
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
    pub(super) fn render_drum_context_bar(&self, in_steps: bool, cx: &mut Context<Self>) -> Div {
        let ds = &self.ds;
        let editor = &self.pattern_editor;
        let session = &editor.session;
        let pattern = session.active_pattern();
        let meter = self.timeline.meter;
        let bar_ticks = meter.ticks_per_bar();
        let beat_ticks = meter.ticks_per_beat();
        let length = pattern.notes.length().0;
        let can_shrink = length > bar_ticks;
        let multiple_patterns = session.patterns.len() > 1;
        let lang = self.settings.language;

        let tip_new_pat = self.tr("drums.toolbar.new_pattern_tooltip");
        let tip_rem_bar = self.tr("drums.toolbar.remove_bar_tooltip");
        let tip_add_bar = self.tr("drums.toolbar.add_bar_tooltip");
        let tip_swing = self.tr("drums.toolbar.swing_tooltip");
        let tip_view_1bar = self.tr("drums.toolbar.view_1bar_tooltip");
        let tip_view_2bars = self.tr("drums.toolbar.view_2bars_tooltip");
        let tip_follow = self.tr("drums.toolbar.follow_tooltip");

        let mut pattern_group = studio_segmented_group(ds);
        for (idx, pat) in session.patterns.iter().enumerate() {
            let active = pat.id == session.active;
            let short = if multiple_patterns {
                format!("P{}", idx + 1)
            } else {
                pat.name.clone()
            };
            let full_name = pat.name.clone();
            let id = pat.id;
            pattern_group = pattern_group.child(
                studio_segment(ds, active, idx == 0, ds.accent)
                    .id(("drum-pat-tab", idx))
                    .tooltip(move |window, cx| Tooltip::new(full_name.clone()).build(window, cx))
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
        pattern_group = pattern_group.child(
            studio_segment(ds, false, session.patterns.is_empty(), ds.accent)
                .id("drum-new-pattern")
                .w(px(22.0))
                .px_0()
                .text_size(px(11.5))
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

        let bars_group = studio_segmented_group(ds)
            .child(
                studio_segment(ds, false, true, ds.accent)
                    .id("drum-bars-dec")
                    .w(px(20.0))
                    .px_0()
                    .text_size(px(11.0))
                    .text_color(rgb(if can_shrink { ds.text } else { ds.muted }))
                    .when(!can_shrink, |el| el.opacity(0.4))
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
                    .h_full()
                    .px(px(7.0))
                    .flex()
                    .items_center()
                    .border_l_1()
                    .border_color(rgba(hairline(ds)))
                    .font_family("monospace")
                    .text_size(px(10.0))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(ds.text))
                    .child(duration_label(lang, length, bar_ticks, beat_ticks)),
            )
            .child(
                studio_segment(ds, false, false, ds.accent)
                    .id("drum-bars-inc")
                    .w(px(20.0))
                    .px_0()
                    .text_size(px(11.0))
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
            );

        let grid_open = editor.options == Some(PatternOptions::Grid);
        let swing = pattern.swing;
        let has_swing = swing > 0;
        let rhythm_controls = div()
            .flex()
            .items_center()
            .gap(px(4.0))
            .child(bars_group)
            .child(self.drum_repeat_button(cx))
            .child(
                studio_tool_btn(ds, grid_open, ds.cyan)
                    .id("drum-grid-menu")
                    .font_family("monospace")
                    .text_size(px(10.0))
                    .font_weight(FontWeight::MEDIUM)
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
            .child(
                studio_tool_btn(ds, has_swing, ds.warning)
                    .id("drum-pattern-swing")
                    .font_family("monospace")
                    .text_size(px(10.0))
                    .tooltip(move |window, cx| Tooltip::new(tip_swing).build(window, cx))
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
                    })),
            );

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
        let page_controls = (in_steps && total_bars > 1).then(|| {
            let zoom_group = studio_segmented_group(ds).children(
                [(1usize, "1b", true), (2usize, "2b", false)]
                    .into_iter()
                    .map(|(bars, label, first)| {
                        let active = bars_per_page == bars;
                        studio_segment(ds, active, first, ds.cyan)
                            .id(("drum-view-bars", bars))
                            .px(px(6.0))
                            .font_family("monospace")
                            .text_size(px(10.0))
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
                            )
                    }),
            );
            let mut pages_group = studio_segmented_group(ds);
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
                pages_group = pages_group.child(
                    studio_segment(
                        ds,
                        is_visible,
                        page == 0,
                        if is_playing { ds.cyan } else { ds.accent },
                    )
                    .id(("drum-step-page", page))
                    .min_w(px(22.0))
                    .px(px(6.0))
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
            div()
                .flex()
                .items_center()
                .gap(px(4.0))
                .child(zoom_group)
                .child(pages_group)
                .child(
                    studio_tool_btn(ds, follow, ds.cyan)
                        .id("drum-page-follow")
                        .px(px(7.0))
                        .text_size(px(10.0))
                        .tooltip(move |window, cx| Tooltip::new(tip_follow).build(window, cx))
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

        div()
            .flex()
            .flex_wrap()
            .w_full()
            .min_w_0()
            .items_center()
            .justify_between()
            .gap(px(6.0))
            .px(px(8.0))
            .py(px(4.0))
            .bg(recessed_fill(ds, ds.panel_dark))
            .border_b_1()
            .border_color(rgba(hairline(ds)))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(6.0))
                    .child(pattern_group)
                    .child(studio_divider(ds))
                    .child(rhythm_controls),
            )
            .when_some(page_controls, |row, controls| row.child(controls))
    }
}
