//! The symbol palette edits only written notation. The playback tab is explicit.
use super::*;
use crate::ui::piano_roll::score::Palette;
use elevate::musical::{
    notation::{
        DYNAMICS, FINGERS, Line, ORNAMENTS, ScoreEdit, Sign, Signs, TOUCH, VOLUME, dynamic,
    },
    note_expression::Articulation,
};

// Cropped LilyPond 2.26 musicglyph engravings, e.g. \markup \musicglyph "scripts.trill".
fn glyph(sign: Sign) -> Option<(&'static [u8], f32, f32)> {
    macro_rules! symbol {
        ($name:literal,$w:literal,$h:literal) => {
            (
                include_bytes!(concat!(
                    "../../../../../assets/notation/signs/",
                    $name,
                    ".svg"
                ))
                .as_slice(),
                $w,
                $h,
            )
        };
    }
    Some(match sign {
        Sign::Staccato => symbol!("staccato", 5., 5.),
        Sign::Staccatissimo => symbol!("ustaccatissimo", 6., 15.),
        Sign::Tenuto => symbol!("tenuto", 17., 2.3),
        Sign::Portato => symbol!("dportato", 16., 10.),
        Sign::Accent => symbol!("sforzato", 17., 10.),
        Sign::Marcato => symbol!("umarcato", 13., 14.),
        Sign::Trill => symbol!("trill", 15., 18.),
        Sign::Turn => symbol!("turn", 21., 10.),
        Sign::InvertedTurn => symbol!("reverseturn", 21., 10.),
        Sign::Prall => symbol!("prall", 19., 11.),
        Sign::Mordent => symbol!("mordent", 19., 15.),
        Sign::Fermata => symbol!("ufermata", 21., 12.),
        _ => return None,
    })
}

impl DawApp {
    fn symbol_button(&self, sign: Sign, selected: Signs, cx: &mut Context<Self>) -> Stateful<Div> {
        let enabled = !self.piano_roll.selected_notes.is_empty();
        let active = selected.contains(sign);
        let ds = &self.ds;
        let command = sign.command();
        let button = choice_control(ds, active, ds.accent)
            .id(("score-sign", sign as usize))
            .h(px(24.))
            .min_w(px(28.))
            .px(px(5.))
            .flex_shrink_0()
            .justify_center()
            .items_center()
            .tooltip(move |window, cx| Tooltip::new(command).build(window, cx));
        let button = if let Some((bytes, w, h)) = glyph(sign) {
            button.child(
                svg()
                    .data(bytes)
                    .w(px(w))
                    .h(px(h))
                    .text_color(rgb(if active { ds.accent } else { ds.text })),
            )
        } else {
            button.text_xs().child(if sign == Sign::Arpeggio {
                "Arpeggio"
            } else {
                &command[1..]
            })
        };
        if !enabled {
            return button.opacity(0.5);
        }
        button.cursor_pointer().on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, _, _, cx| {
                this.score_action(Action::Written(ScoreEdit::Sign(sign)), cx);
                cx.stop_propagation();
            }),
        )
    }

    pub(in crate::ui::views::piano_roll) fn score_palette(
        &self,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let roll = &self.piano_roll;
        let palette = roll.score.palette;
        let clip = self.timeline.midi_clip.as_ref();
        let selected = clip.and_then(|c| {
            c.notes()
                .iter()
                .find(|n| roll.selected_notes.contains(&n.id))
        });
        let mark = clip
            .zip(selected)
            .map(|(c, n)| c.pattern.score_mark(n.id))
            .unwrap_or_default();
        let divider = || {
            div()
                .flex_shrink_0()
                .w(px(1.))
                .h(px(16.))
                .mx(px(5.))
                .bg(rgb(self.ds.border))
        };
        let mut row = div()
            .id("score-palette")
            .flex()
            .items_center()
            .gap(px(2.))
            .px(px(7.))
            .h(px(32.))
            .flex_shrink_0()
            .bg(rgb(self.ds.panel))
            .border_b_1()
            .border_color(rgb(self.ds.border))
            .overflow_x_scroll();
        for (key, tab) in [
            ("score.expression", Palette::Expression),
            ("score.piano_marks", Palette::Piano),
            ("score.playback", Palette::Playback),
        ] {
            row = row.child(self.score_button(
                self.tr(key),
                tab == palette,
                Action::Palette(tab),
                cx,
            ));
        }
        row = row.child(divider());
        match palette {
            Palette::Expression => {
                for &sign in TOUCH.iter().chain(&[Sign::Fermata]) {
                    row = row.child(self.symbol_button(sign, mark.signs, cx));
                }
                row = row.child(divider());
                for &sign in VOLUME {
                    row = row.child(self.symbol_button(sign, mark.signs, cx));
                }
                row = row.child(divider());
                for (label, up) in [("Cresc. < ", true), ("Dim. > ", false)] {
                    let kind = if up {
                        Line::Crescendo
                    } else {
                        Line::Diminuendo
                    };
                    row = row.child(self.score_button(
                        label,
                        mark.swell.is_some_and(|(_, v)| v == up),
                        Action::Written(ScoreEdit::Line(kind)),
                        cx,
                    ));
                }
            }
            Palette::Piano => {
                for &sign in ORNAMENTS {
                    row = row.child(self.symbol_button(sign, mark.signs, cx));
                }
                row = row
                    .child(self.symbol_button(Sign::Arpeggio, mark.signs, cx))
                    .child(divider())
                    .child(
                        div()
                            .text_xs()
                            .flex_shrink_0()
                            .text_color(rgb(self.ds.muted))
                            .child(self.tr("score.finger")),
                    );
                for &sign in FINGERS {
                    row = row.child(self.symbol_button(sign, mark.signs, cx));
                }
                row = row.child(divider()).child(self.score_button(
                    "Ped.  ✱",
                    mark.pedal_to.is_some(),
                    Action::Written(ScoreEdit::Line(Line::Pedal)),
                    cx,
                ));
            }
            Palette::Playback => {
                let velocity = selected
                    .filter(|n| n.expression.show_dynamic)
                    .map(|n| dynamic(n.velocity));
                for (label, value) in [
                    (self.tr("score.plain"), Articulation::Normal),
                    ("Staccato", Articulation::Staccato),
                    (self.tr("score.accent"), Articulation::Accent),
                ] {
                    row = row.child(self.score_button(
                        label,
                        selected.is_some_and(|n| n.expression.articulation == value),
                        Action::Mark(value),
                        cx,
                    ));
                }
                row = row.child(divider());
                for (label, value) in DYNAMICS {
                    row = row.child(self.score_button(
                        label,
                        velocity == Some(label),
                        Action::Dynamic(value),
                        cx,
                    ));
                }
                row = row.child(self.score_button("× ƒ", false, Action::Dynamic(0), cx));
            }
        }
        row.child(divider()).child(
            div()
                .flex_shrink_0()
                .text_xs()
                .text_color(rgb(if palette == Palette::Playback {
                    self.ds.warning
                } else {
                    self.ds.muted
                }))
                .child(self.tr(if palette == Palette::Playback {
                    "score.sound"
                } else {
                    "score.only"
                })),
        )
    }

    pub(in crate::ui::views::piano_roll) fn print_preview(&self, cx: &mut Context<Self>) -> Div {
        let proof = &self.piano_roll.score.proof;
        let desk = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .bg(rgb(self.ds.panel_dark));
        let mut toolbar = div()
            .id("score-pages-toolbar")
            .flex()
            .items_center()
            .h(px(36.))
            .px(px(8.))
            .gap(px(4.))
            .flex_shrink_0()
            .bg(rgb(self.ds.panel))
            .overflow_x_scroll()
            .child(self.score_button("‹", false, Action::Page(-1), cx))
            .child(
                div()
                    .text_xs()
                    .flex_shrink_0()
                    .child(proof.ready().map_or_else(
                        || "LilyPond".to_owned(),
                        |doc| format!(" {} / {} ", proof.index + 1, doc.pages.len()),
                    )),
            )
            .child(self.score_button("›", false, Action::Page(1), cx));
        for (i, label) in [self.tr("score.fit"), "75%", "100%", "125%", "150%"]
            .into_iter()
            .enumerate()
        {
            toolbar = toolbar.child(self.score_button(label, proof.zoom == i, Action::Zoom(i), cx));
        }
        let desk = desk.child(
            toolbar
                .child(div().flex_1())
                .child(self.score_button(self.tr("score.import"), false, Action::Import, cx))
                .child(self.score_button(self.tr("score.copy"), false, Action::CopySource, cx))
                .child(self.score_button("PDF / .ly", false, Action::Export, cx)),
        );
        let paper = div()
            .id(("score-print", proof.index * 5 + proof.zoom))
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .overflow_scroll()
            .p(px(12.));
        match &proof.document {
            Some(Ok(doc)) => {
                let page = gpui::img(doc.pages[proof.index].clone());
                if proof.zoom == 0 {
                    return desk.child(paper.child(page.size_full()));
                }
                let width = [0., 600., 800., 1000., 1200.][proof.zoom];
                desk.child(
                    paper.child(
                        div()
                            .flex()
                            .w_full()
                            .min_w(px(width))
                            .justify_center()
                            .flex_shrink_0()
                            .child(page.w(px(width)).h(px(width * 297. / 210.)).flex_shrink_0()),
                    ),
                )
            }
            Some(Err(message)) => desk.child(
                paper
                    .items_center()
                    .justify_center()
                    .gap_2()
                    .child(message.clone())
                    .child(self.score_button(self.tr("score.retry"), false, Action::Retry, cx)),
            ),
            None => desk.child(paper.items_center().justify_center().child("LilyPond…")),
        }
    }
}
