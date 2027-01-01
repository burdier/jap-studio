//! One engraved system with GPUI overlays for editing and transport feedback.
mod guides;
mod tools;
use crate::ui::{
    DawApp,
    components::button::{choice_button, choice_control},
    design::blend_color,
    piano_roll::RollAction,
    piano_roll::score::{Action, Mode, Span},
};
use elevate::musical::{notation::Tie, notation::staff_step, time::PPQ};
use gpui::{
    Bounds, ContentMask, Context, Div, MouseButton, Stateful, canvas, component::tooltip::Tooltip,
    div, fill, point, prelude::*, px, rgb, rgba, size, svg,
};

const FIGURES: &[(u16, f32, &[u8])] = &[
    (1, 13., include_bytes!("../../../../assets/notation/1.svg")),
    (2, 7., include_bytes!("../../../../assets/notation/2.svg")),
    (4, 7., include_bytes!("../../../../assets/notation/4.svg")),
    (8, 11., include_bytes!("../../../../assets/notation/8.svg")),
    (
        16,
        11.,
        include_bytes!("../../../../assets/notation/16.svg"),
    ),
    (32, 9., include_bytes!("../../../../assets/notation/32.svg")),
    (64, 8., include_bytes!("../../../../assets/notation/64.svg")),
];

impl DawApp {
    fn score_button(
        &self,
        label: impl Into<gpui::SharedString>,
        active: bool,
        action: Action,
        cx: &mut Context<Self>,
    ) -> Div {
        let enabled = match action {
            Action::ApplyLength
            | Action::Tie
            | Action::Slur
            | Action::Reset
            | Action::Written(_)
            | Action::Dynamic(_)
            | Action::Mark(_) => !self.piano_roll.selected_notes.is_empty(),
            Action::Page(delta) => {
                let proof = &self.piano_roll.score.proof;
                proof.ready().is_some_and(|doc| {
                    if delta < 0 {
                        proof.index > 0
                    } else {
                        proof.index + 1 < doc.pages.len()
                    }
                })
            }
            Action::Bar(delta) if delta < 0 => self.piano_roll.score.bar > 0,
            Action::Bar(_) => self.timeline.midi_clip.as_ref().is_some_and(|clip| {
                let staff = &self.piano_roll.score;
                (staff.bar + staff.span as i64) * staff.meter(self.timeline.meter).ticks_per_bar()
                    < staff
                        .reading
                        .length(&clip.pattern, staff.meter(self.timeline.meter))
            }),
            _ => true,
        };
        let button = choice_button(&self.ds, label, active, self.ds.accent)
            .min_w(px(23.))
            .justify_center()
            .flex_shrink_0()
            .h(px(24.));
        if !enabled {
            return button.opacity(0.5);
        }
        button.cursor_pointer().on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, _, _, cx| {
                this.score_action(action, cx);
                cx.stop_propagation();
            }),
        )
    }

    pub(super) fn score_modes(&self, cx: &mut Context<Self>) -> Div {
        let mode = self.piano_roll.score.mode;
        div().flex().items_center().gap(px(2.)).children(
            [
                ("MIDI", Mode::Grid),
                (self.tr("score.staff"), Mode::Staff),
                (self.tr("score.both"), Mode::Both),
                (self.tr("score.pages"), Mode::Pages),
            ]
            .into_iter()
            .map(|(label, value)| self.score_button(label, mode == value, Action::View(value), cx)),
        )
    }

    pub(super) fn score_toolbar(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let ds = &self.ds;
        let roll = &self.piano_roll;
        let staff = &roll.score;
        let note = self
            .timeline
            .midi_clip
            .as_ref()
            .and_then(|clip| clip.notes().iter().find(|n| Some(n.id) == roll.selected));
        let written = if roll.selected_notes.len() == 2 {
            self.timeline.midi_clip.as_ref().and_then(|clip| {
                clip.notes()
                    .iter()
                    .find(|n| roll.selected_notes.contains(&n.id))
            })
        } else {
            note
        }
        .and_then(|n| {
            self.timeline
                .midi_clip
                .as_ref()
                .map(|clip| clip.pattern.score_mark(n.id))
        })
        .unwrap_or_default();
        let count = self.timeline.midi_clip.as_ref().map_or(1, |clip| {
            1 + (staff
                .reading
                .length(&clip.pattern, staff.meter(self.timeline.meter))
                - 1)
                / staff.meter(self.timeline.meter).ticks_per_bar()
        });
        let end = (staff.bar + staff.span as i64).min(count);
        let range = if end == staff.bar + 1 {
            end.to_string()
        } else {
            format!("{}–{end}", staff.bar + 1)
        };
        let divider = || {
            div()
                .flex_shrink_0()
                .mx(px(4.))
                .w(px(1.))
                .h(px(18.))
                .bg(rgb(ds.border))
        };
        let mut row = div()
            .id("score-toolbar")
            .flex()
            .items_center()
            .gap(px(2.))
            .px(px(7.))
            .h(px(36.))
            .bg(rgb(ds.panel))
            .border_b_1()
            .border_color(rgb(ds.border))
            .flex_shrink_0()
            .overflow_x_scroll()
            .child(self.score_button("‹", false, Action::Bar(-1), cx))
            .child(
                div()
                    .text_xs()
                    .flex_shrink_0()
                    .child(format!(" {} {range} / {count} ", self.tr("score.bar"))),
            )
            .child(self.score_button("›", false, Action::Bar(1), cx))
            .child(divider())
            .children([Span::One, Span::Two, Span::Four].into_iter().map(|span| {
                self.score_button(
                    format!("{}×", span as i64),
                    staff.span == span,
                    Action::Span(span),
                    cx,
                )
            }))
            .child(self.roll_button(
                self.tr("piano_roll.follow"),
                roll.follow,
                RollAction::Follow,
                cx,
            ))
            .child(
                self.score_button(
                    self.tr("score.detect"),
                    self.timeline
                        .midi_clip
                        .as_ref()
                        .is_some_and(|c| c.score_setup.manual.is_none()),
                    Action::Detect,
                    cx,
                ),
            )
            .when_some(self.timeline.midi_clip.as_ref(), |mut row, c| {
                let t = c.pattern.import_timing();
                if t.bpm().is_some() || t.meter.is_some() {
                    let bpm = t.bpm().map_or_else(String::new, |v| format!("♩ {v} "));
                    let meter = t.meter.map_or_else(String::new, |m| m.label());
                    let same = t
                        .bpm()
                        .is_none_or(|v| (v - self.timeline.tempo.bpm()).abs() < 0.001)
                        && t.meter.is_none_or(|m| m == self.timeline.meter);
                    let label = if same {
                        format!("{bpm}{meter}")
                    } else {
                        format!("→ {bpm}{meter}")
                    };
                    row = row.child(self.score_button(label, same, Action::FileTiming, cx));
                }
                let swing = if t.performed {
                    format!("Swing {:.1}% · MIDI", t.swing as f32 / 10.)
                } else if t.swing > 0 {
                    format!("Swing {:.1}%", t.swing as f32 / 10.)
                } else {
                    "Swing".to_owned()
                };
                row.child(self.score_button(swing, t.swing > 0, Action::Swing, cx))
            })
            .when(
                staff.reading.piano.is_none()
                    && self.timeline.midi_clip.as_ref().is_some_and(|c| {
                        c.drum_target.is_none()
                            && elevate::musical::notation::Performance::eligible(&c.pattern)
                    }),
                |mut row| {
                    let part = staff.reading.performance;
                    for (label, grid) in [("1/128", 0), ("1/8", 8), ("1/16", 16), ("1/32", 32)] {
                        row = row.child(self.score_button(
                            label,
                            part.map_or(0, |p| p.division()) == grid,
                            Action::PartGrid(grid),
                            cx,
                        ));
                    }
                    if let Some(p) = part.filter(|p| p.pulse() != PPQ) {
                        let bpm = self.timeline.tempo.bpm() * PPQ as f64 / p.pulse() as f64;
                        row = row.child(self.score_button(
                            format!("♩ ≈{bpm:.0} → {:.0}", self.timeline.tempo.bpm()),
                            false,
                            Action::ProjectPulse,
                            cx,
                        ));
                    }
                    row
                },
            )
            .child(self.score_button("Piano", staff.reading.piano.is_some(), Action::Piano, cx))
            .when_some(staff.reading.piano, |row, p| {
                let key = match p.fifths {
                    0 => "♮".to_owned(),
                    k if k < 0 => format!("{}♭", -k),
                    k => format!("{k}♯"),
                };
                row.child(self.score_button("3/4", staff.reading.triple, Action::Triple, cx))
                    .child(self.score_button(key, false, Action::Key, cx))
                    .child(self.score_button("≈ 1/8", p.simplify, Action::Simplify, cx))
                    .child(self.score_button("Legato", p.simplify && p.legato, Action::Legato, cx))
                    .child(divider())
                    .child(self.score_button("−", false, Action::Split(-1), cx))
                    .child(
                        div()
                            .text_xs()
                            .flex_shrink_0()
                            .child(elevate::musical::pitch::note_name(p.split)),
                    )
                    .child(self.score_button("+", false, Action::Split(1), cx))
            })
            .when(staff.reading.piano.is_none(), |row| {
                row.child(self.score_button(
                    self.tr(if staff.reading.bass {
                        "score.bass"
                    } else {
                        "score.treble"
                    }),
                    false,
                    Action::Clef,
                    cx,
                ))
            })
            .child(divider());
        for &(value, width, bytes) in FIGURES {
            row = row.child(
                choice_control(ds, roll.draw_length.denominator() == value, ds.accent)
                    .flex_shrink_0()
                    .id(("score-figure", value as usize))
                    .cursor_pointer()
                    .tooltip(move |window, cx| Tooltip::new(format!("1/{value}")).build(window, cx))
                    .w(px(28.))
                    .h(px(26.))
                    .justify_center()
                    .items_center()
                    .child(
                        svg()
                            .data(bytes)
                            .w(px(width))
                            .h(px(if value == 1 { 7. } else { 19. }))
                            .text_color(rgb(if roll.draw_length.denominator() == value {
                                ds.accent
                            } else {
                                ds.text
                            })),
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.score_action(Action::Length(value), cx);
                            cx.stop_propagation();
                        }),
                    ),
            );
        }
        row = row
            .child(self.score_button("•", staff.dotted, Action::Dot, cx))
            .child(self.score_button(
                self.tr("score.apply_length"),
                written.ticks > 0,
                Action::ApplyLength,
                cx,
            ))
            .child(self.score_button(
                if written.tie == Tie::Separate {
                    "× ~"
                } else {
                    self.tr("score.tie")
                },
                written.tie != Tie::Auto,
                Action::Tie,
                cx,
            ))
            .child(self.score_button(
                self.tr("score.slur"),
                written.slur_to.is_some(),
                Action::Slur,
                cx,
            ))
            .child(self.score_button(self.tr("score.auto"), false, Action::Reset, cx))
            .child(divider());
        for (label, value) in [("♭", -1), ("♮", 0), ("♯", 1)] {
            row = row.child(self.score_button(
                label,
                staff.accidental == value,
                Action::Accidental(value),
                cx,
            ));
        }
        row.child(divider())
            .child(self.score_button(self.tr("score.multi"), staff.multi, Action::Multi, cx))
            .child(div().flex_1())
            .child(self.audit_button(cx))
            .child(self.score_button(self.tr("score.import"), false, Action::Import, cx))
            .child(self.score_button(self.tr("score.copy"), false, Action::CopySource, cx))
            .child(self.score_button("PDF / .ly", false, Action::Export, cx))
    }

    pub(super) fn score_canvas(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let roll = &self.piano_roll;
        let staff = &roll.score;
        let ds = self.ds.clone();
        let mut panel = div()
            .id("score-staff")
            .relative()
            .flex()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .overflow_hidden()
            .items_center()
            .justify_center()
            .bg(rgb(if ds.is_dark() {
                ds.panel_dark
            } else {
                blend_color(ds.panel, 0xffffff, 54)
            }))
            .border_b_1()
            .border_color(rgb(ds.border));
        let updating = staff.page.is_none();
        let Some(page) = staff.page.clone().or_else(|| staff.backdrop.clone()) else {
            if let Some(error) = &staff.error {
                return panel
                    .gap_2()
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(ds.warning))
                            .child(error.clone()),
                    )
                    .child(self.score_button(self.tr("score.retry"), false, Action::Retry, cx));
            }
            return panel.text_xs().text_color(rgb(ds.muted)).child("LilyPond…");
        };
        let Some(clip) = self.timeline.midi_clip.as_ref() else {
            return panel;
        };
        let bounds_handle = staff.bounds.clone();
        let meter = staff.meter(self.timeline.meter);
        let length = page.span;
        let first = staff.bar * meter.ticks_per_bar();
        let beat = self.timeline.clip_visual_playhead(clip);
        let source_tick = beat.map(|b| (b * PPQ as f64) as i64);
        let tick = source_tick.map(|at| staff.written(at));
        let active = roll.playback_clip(clip);
        let selected = &roll.selected_notes;
        let mut highlights = Vec::new();
        for head in page.heads.iter().filter(|_| !updating) {
            let playing = source_tick.is_some_and(|at| {
                !active.props.muted
                    && !active.muted_notes.contains(&head.id)
                    && active.notes().iter().any(|n| {
                        n.id == head.id && n.start.0 <= at && at < n.start.0 + n.duration.0
                    })
            });
            if playing || selected.contains(&head.id) || staff.hovered == Some(head.id) {
                highlights.push((head.x, head.y, if playing { ds.cyan } else { ds.accent }));
            }
        }
        let ghost = if updating {
            None
        } else if staff.dragging() {
            active
                .notes()
                .iter()
                .find(|n| Some(n.id) == roll.selected)
                .map(|n| {
                    (
                        staff.reading.attack(n.start.0),
                        n.pitch,
                        n.expression.prefer_flat || staff.flats(),
                    )
                })
        } else {
            staff.hover.map(|(t, p)| (t, p, staff.accidental < 0))
        };
        let bass = staff.reading.bass;
        let split = staff.reading.piano.map(|p| p.split);
        let additions = staff.additions.clone();
        panel = panel
            .when(staff.hovered.is_some(), |panel| panel.cursor_pointer())
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event, _, cx| {
                    this.score_down(event, false);
                    cx.notify();
                    cx.stop_propagation();
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, event, _, cx| {
                    this.score_down(event, true);
                    cx.notify();
                    cx.stop_propagation();
                }),
            )
            .on_mouse_move(cx.listener(|this, event: &gpui::MouseMoveEvent, _, cx| {
                if event.dragging() && this.piano_roll.drag.is_some() {
                    this.drag_roll_to(event.position);
                } else {
                    this.score_hover(event.position);
                }
                cx.notify();
                cx.stop_propagation();
            }))
            .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                if !hovered {
                    this.piano_roll.score.hover = None;
                    this.piano_roll.score.hovered = None;
                    cx.notify();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, event: &gpui::MouseUpEvent, _, cx| {
                    this.finish_roll_drag(event.position);
                    cx.notify();
                    cx.stop_propagation();
                }),
            );
        panel.child(
            canvas(
                move |bounds, _, _| {
                    bounds_handle.set(bounds);
                },
                move |bounds, _, window, cx| {
                    let (rect, scale) = page.layout(bounds);
                    let at = |x: f32, y: f32| rect.origin + point(px(x * scale), px(y * scale));
                    window.with_content_mask(Some(ContentMask { bounds }), |window| {
                        let guides = guides::Guides {
                            page: &page,
                            bounds,
                            meter,
                            first,
                            ds: &ds,
                        };
                        guides.ruler(window, cx);
                        for &(x, y, color) in &highlights {
                            window.paint_quad(
                                fill(
                                    Bounds::new(
                                        at(x - 0.88, y - 0.76),
                                        size(px(1.76 * scale), px(1.52 * scale)),
                                    ),
                                    rgba((color << 8) | 0xa0),
                                )
                                .corner_radii(px(scale)),
                            );
                        }
                        if let Err(error) = window.paint_svg(
                            rect,
                            page.key.clone().into(),
                            Some(page.svg.as_bytes()),
                            Default::default(),
                            rgb(if updating { ds.muted } else { ds.text }).into(),
                            cx,
                        ) {
                            super::grid_background::label(
                                window,
                                cx,
                                &error.to_string(),
                                bounds.origin,
                                ds.warning,
                                12.,
                            );
                        }
                        if updating {
                            super::grid_background::label(
                                window,
                                cx,
                                "LilyPond…",
                                point(bounds.left() + px(10.), bounds.bottom() - px(20.)),
                                ds.muted,
                                11.,
                            );
                            return;
                        }
                        for &(tick, pitch, flat) in &additions {
                            let x = page.x((tick - first) as f32);
                            let (line, bottom) = page.baseline(pitch, bass, split);
                            let y = line - (staff_step(pitch, flat) - bottom) as f32 / 2.;
                            window.paint_quad(
                                fill(
                                    Bounds::new(
                                        at(x - 0.6, y - 0.46),
                                        size(px(1.2 * scale), px(0.92 * scale)),
                                    ),
                                    rgb(ds.text),
                                )
                                .corner_radii(px(scale)),
                            );
                        }
                        if let Some((tick, pitch, flat)) =
                            ghost.filter(|(t, _, _)| *t >= first && *t < first + length)
                        {
                            let x = page.x((tick - first) as f32);
                            let (line, bottom) = page.baseline(pitch, bass, split);
                            let y = line - (staff_step(pitch, flat) - bottom) as f32 / 2.;
                            window.paint_quad(
                                fill(
                                    Bounds::new(
                                        at(x - 0.6, y - 0.46),
                                        size(px(1.2 * scale), px(0.92 * scale)),
                                    ),
                                    rgba((ds.accent << 8) | 0xd0),
                                )
                                .corner_radii(px(scale)),
                            );
                            guides.cursor(window, cx, tick, pitch, flat, (line, bottom));
                        }
                        if let Some(t) = tick.filter(|t| *t >= first && *t < first + length) {
                            let x = page.x((t - first) as f32);
                            super::grid_background::rectangle(
                                window,
                                at(x, 0.).x,
                                rect.top(),
                                2.,
                                f32::from(rect.size.height),
                                (ds.cyan << 8) | 0xdd,
                            );
                        }
                    });
                },
            )
            .size_full(),
        )
    }
}

impl DawApp {
    fn audit_button(&self, cx: &mut Context<Self>) -> Div {
        let audit = &self.piano_roll.score.audit;
        let (label, color) = match &audit.report {
            Some(Ok(r)) => (
                format!("{} {}", if r.exact { "✓" } else { "!" }, r.label),
                if r.exact {
                    self.ds.success
                } else {
                    self.ds.warning
                },
            ),
            Some(Err(_)) => ("! Check failed".into(), self.ds.warning),
            None if audit.pending() => ("Checking…".into(), self.ds.muted),
            None => ("Fidelity · ?".into(), self.ds.text),
        };
        self.score_button(label, audit.open, Action::Audit, cx)
            .text_color(rgb(color))
    }
    pub(super) fn audit_panel(&self, cx: &mut Context<Self>) -> Div {
        let audit = &self.piano_roll.score.audit;
        let original = self
            .timeline
            .midi_clip
            .as_ref()
            .is_some_and(|c| c.pattern.original_lilypond().is_some());
        let text = match &audit.report {
            Some(Ok(r)) => r.summary.clone(),
            Some(Err(e)) => e.chars().take(180).collect(),
            None => "Checking pitch, start and duration…".into(),
        };
        div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .bg(rgb(self.ds.panel))
            .px(px(8.))
            .py(px(3.))
            .text_xs()
            .child(text)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .child(self.score_button("Check render", false, Action::Check(false), cx))
                    .when(original, |row| {
                        row.child(self.score_button(
                            "Import vs MIDI…",
                            false,
                            Action::Check(true),
                            cx,
                        ))
                        .child(self.score_button(
                            "Copy original .ly",
                            false,
                            Action::CopyAudit(true),
                            cx,
                        ))
                    })
                    .when(matches!(&audit.report, Some(Ok(_))), |row| {
                        row.child(self.score_button(
                            "Copy differences",
                            false,
                            Action::CopyAudit(false),
                            cx,
                        ))
                    })
                    .child(
                        "Pitch, start and duration only · Layout, expression and tempo unchecked",
                    )
                    .child(self.score_button("×", false, Action::Audit, cx)),
            )
    }
}
