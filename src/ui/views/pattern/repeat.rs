//! Bar range and destination preview for the shared drum pattern.
use super::toolbar::studio_tool_btn;
use crate::ui::{
    DawApp,
    pattern_editor::{PatternAction, PatternOptions, RepeatBars},
};
use gpui::{Context, Div, MouseButton, div, prelude::*, px, rgb};

impl DawApp {
    pub(super) fn drum_repeat_button(&self, cx: &mut Context<Self>) -> Div {
        let open = self.pattern_editor.options == Some(PatternOptions::Repeat);
        studio_tool_btn(&self.ds, open, self.ds.cyan)
            .flex_shrink_0()
            .child(self.tr("drums.repeat.open"))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| {
                    let e = &mut this.pattern_editor;
                    e.options = (!open).then_some(PatternOptions::Repeat);
                    e.repeat = (!open).then(|| RepeatBars {
                        pattern: e.session.active,
                        piece: e.roll.piece,
                        first: 1,
                        bars: e.step_total_bars(this.timeline.meter),
                        copies: 1,
                        replace: false,
                    });
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
    }

    pub(super) fn render_repeat_bars(&self, cx: &mut Context<Self>) -> Div {
        let e = &self.pattern_editor;
        let meter = self.timeline.meter;
        let ds = &self.ds;
        let Some(r) = e.repeat.filter(|r| r.pattern == e.session.active) else {
            return div();
        };
        let total = e.step_total_bars(meter);
        let piece = e.session.kit.pieces.get(e.cursor_lane);
        let change = |text: String, active: bool, mut next: RepeatBars| {
            next.replace = false;
            studio_tool_btn(ds, active, ds.cyan)
                .flex_shrink_0()
                .child(text)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        this.pattern_editor.repeat = Some(next);
                        cx.stop_propagation();
                        cx.notify();
                    }),
                )
        };
        let field = |name: &'static str, n: usize, less: RepeatBars, more: RepeatBars| {
            div()
                .flex()
                .flex_shrink_0()
                .items_center()
                .gap(px(3.))
                .text_color(rgb(ds.muted))
                .child(self.tr(name))
                .child(change("−".into(), false, less))
                .child(
                    div()
                        .text_center()
                        .min_w(px(21.))
                        .text_color(rgb(ds.text))
                        .child(n.to_string()),
                )
                .child(change("+".into(), false, more))
        };
        let from = |first: usize| RepeatBars {
            first,
            bars: r.bars.min(total + 1 - first),
            ..r
        };
        let (begin, end) = r.range();
        let conflicts = r.occupied(e, meter);
        let warning = conflicts > 0;
        let confirm = if warning {
            if r.replace {
                self.tr("drums.repeat.confirm").to_string()
            } else {
                format!("{} ({conflicts})", self.tr("drums.repeat.replace"))
            }
        } else {
            self.tr("repeat.apply").to_string()
        };
        div()
            .flex()
            .flex_shrink_0()
            .flex_wrap()
            .items_center()
            .gap(px(6.))
            .px_2()
            .py_1()
            .bg(rgb(ds.panel_dark))
            .text_xs()
            .child(change(
                self.tr("drums.repeat.kit").to_string(),
                r.piece.is_none(),
                RepeatBars { piece: None, ..r },
            ))
            .when_some(piece, |bar, piece| {
                bar.child(
                    change(
                        piece.name.to_string(),
                        r.piece == Some(piece.id),
                        RepeatBars {
                            piece: Some(piece.id),
                            ..r
                        },
                    )
                    .max_w(px(155.))
                    .truncate(),
                )
            })
            .child(field(
                "drums.repeat.from",
                r.first,
                from(r.first.saturating_sub(1).max(1)),
                from((r.first + 1).min(total)),
            ))
            .child(field(
                "drums.repeat.bars",
                r.bars,
                RepeatBars {
                    bars: (r.bars - 1).max(1),
                    ..r
                },
                RepeatBars {
                    bars: (r.bars + 1).min(total + 1 - r.first),
                    ..r
                },
            ))
            .child(change(
                self.tr("drums.repeat.whole").to_string(),
                r.bars == total,
                RepeatBars {
                    first: 1,
                    bars: total,
                    ..r
                },
            ))
            .child(field(
                "repeat.count",
                r.copies,
                RepeatBars {
                    copies: (r.copies - 1).max(1),
                    ..r
                },
                RepeatBars {
                    copies: (r.copies + 1).min(127),
                    ..r
                },
            ))
            .children([1, 3, 7].map(|copies| {
                change(
                    format!("+{copies}"),
                    r.copies == copies,
                    RepeatBars { copies, ..r },
                )
            }))
            .child(
                div()
                    .text_color(rgb(if warning { ds.warning } else { ds.cyan }))
                    .child(format!("→ {} {begin}–{end}", self.tr("drums.repeat.bars"))),
            )
            .child(
                studio_tool_btn(ds, true, if warning { ds.danger } else { ds.accent })
                    .child(confirm)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            if this.pattern_editor.repeat != Some(r) {
                                return;
                            }
                            if warning && !r.replace {
                                this.pattern_editor.repeat =
                                    Some(RepeatBars { replace: true, ..r });
                            } else {
                                this.apply_pattern_action(PatternAction::Repeat(r));
                            }
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            )
            .child(
                studio_tool_btn(ds, false, ds.muted)
                    .child(self.tr("panel.cancel"))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.pattern_editor.options = None;
                            this.pattern_editor.repeat = None;
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            )
    }
}
