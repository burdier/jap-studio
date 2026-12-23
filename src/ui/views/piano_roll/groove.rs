//! A local library of rhythms and the active clip's non-destructive mix.
use crate::audio::groove::Focus;
use crate::ui::{
    DawApp, DesignSystem,
    components::{slider::slider_bar, tree::TreeStyle},
    explorer::ExplorerSampleDrag,
    piano_roll::{RollAction, geometry, groove::Edit},
};
use elevate::musical::{
    clip::MidiClip,
    groove::{Grid, Template},
    model::Pattern,
    time::PPQ,
};
use gpui::{ContentMask, Context, Div, ElementId, Window, div, prelude::*, px, rgb};
use std::rc::Rc;

fn summary(t: &Template) -> String {
    let swing = t
        .swing()
        .map_or_else(|| "—".to_string(), |v| format!("{v}%"));
    format!("1/{}  ·  Swing {swing}", t.division())
}

impl DawApp {
    pub(super) fn groove_panel(&self, clip: &MidiClip, cx: &mut Context<Self>) -> Div {
        let ds = &self.ds;
        let pool = &self.piano_roll.groove;
        let row = || div().flex().items_center().gap_1().w_full().min_w_0();
        let button = |label: &'static str, active, edit, cx: &mut Context<Self>| {
            self.roll_button(label, active, RollAction::Groove(edit), cx)
                .h(px(21.))
                .px(px(6.))
        };
        let caption = |text: &'static str| {
            div()
                .text_size(px(ds.caption()))
                .text_color(rgb(ds.muted))
                .child(text)
        };
        let name = |text: String| div().flex_1().min_w_0().truncate().child(text);
        let color = ds.cyan;
        let drop_hint = self.tr(if pool.job.is_some() {
            "groove.analyzing"
        } else {
            "groove.drop_short"
        });
        let drop_area = row()
            .id("groove-audio-drop")
            .tooltip(move |w, cx| gpui::component::tooltip::Tooltip::new(drop_hint).build(w, cx))
            .rounded(px(5.))
            .px(px(4.))
            .h(px(26.))
            .bg(rgb(ds.panel))
            .border_1()
            .border_color(rgb(ds.border))
            .drag_over::<ExplorerSampleDrag>(move |s, _, _, _| s.border_color(rgb(color)))
            .drag_over::<gpui::ExternalPaths>(move |s, _, _, _| s.border_color(rgb(color)))
            .on_drop(cx.listener(|this, item: &ExplorerSampleDrag, _, cx| {
                this.drop_groove_audio(std::slice::from_ref(&item.path), cx);
                cx.stop_propagation();
                cx.notify();
            }))
            .on_drop(cx.listener(|this, paths: &gpui::ExternalPaths, _, cx| {
                this.drop_groove_audio(paths.paths(), cx);
                cx.stop_propagation();
                cx.notify();
            }))
            .child(
                self.roll_button(
                    if pool.job.is_some() {
                        "…"
                    } else {
                        "Audio…"
                    },
                    false,
                    RollAction::GrooveAudio,
                    cx,
                )
                .h(px(20.))
                .text_color(rgb(color)),
            )
            .children(
                [
                    (self.tr("groove.kit"), Focus::Kit),
                    ("Hi-hats", Focus::Hats),
                    (self.tr("groove.kick"), Focus::Kick),
                    (self.tr("groove.snare"), Focus::Snare),
                ]
                .into_iter()
                .map(|(label, focus)| {
                    button(label, pool.focus == focus, Edit::Focus(focus), cx).px(px(5.))
                }),
            );
        let mut panel = div()
            .flex()
            .flex_col()
            .w_full()
            .gap(px(6.))
            .text_color(rgb(ds.text))
            .child(
                row()
                    .child(self.roll_button("◀", false, RollAction::PreviousClip, cx))
                    .child(name(clip.name.clone()))
                    .child(self.roll_button("▶", false, RollAction::NextClip, cx))
                    .child(
                        button(self.tr("groove.extract"), false, Edit::Extract, cx)
                            .text_color(rgb(ds.cyan)),
                    ),
            )
            .child(
                row()
                    .children(
                        [
                            ("Auto", Grid::Auto),
                            ("1/8", Grid::Eighth),
                            ("1/16", Grid::Sixteenth),
                        ]
                        .into_iter()
                        .map(|(s, g)| button(s, pool.grid == g, Edit::Grid(g), cx)),
                    )
                    .child(div().flex_1())
                    .child(caption(self.tr("groove.bars")))
                    .children(
                        [("Auto", 0), ("1", 1), ("2", 2), ("4", 4)]
                            .into_iter()
                            .map(|(s, n)| button(s, pool.bars == n, Edit::Bars(n), cx)),
                    ),
            )
            .child(drop_area);
        if let Some(g) = &clip.groove {
            let id = clip.id;
            let set = Rc::new(cx.listener(move |this, n: &f32, _, cx| {
                this.set_groove_amount(id, (*n * 100.).round() as u8, true);
                cx.notify();
            }));
            let reset = Rc::new(cx.listener(move |this, _: &(), _, cx| {
                this.set_groove_amount(id, 0, false);
                cx.notify();
            }));
            let tint = if g.active() { ds.cyan } else { ds.muted };
            let mut card = div()
                .flex()
                .flex_col()
                .gap(px(5.))
                .w_full()
                .p(px(7.))
                .rounded(px(6.))
                .bg(rgb(ds.panel))
                .border_1()
                .border_color(rgb(ds.border))
                .child(
                    row()
                        .child(name(g.template.name.clone()).text_color(rgb(tint)))
                        .child(div().text_color(rgb(ds.muted)).child(summary(&g.template))),
                )
                .child(
                    row()
                        .child(self.tr("groove.amount"))
                        .child(div().flex_1().min_w(px(64.)).child(slider_bar(
                            TreeStyle::from(ds),
                            tint,
                            ElementId::from(("groove-intensity", id.value() as usize)),
                            f32::from(g.amount) / 100.,
                            set,
                            reset,
                        )))
                        .child(
                            div()
                                .w(px(50.))
                                .whitespace_nowrap()
                                .flex_shrink_0()
                                .text_right()
                                .text_color(rgb(tint))
                                .child(format!("{}%", g.amount)),
                        ),
                )
                .child(
                    row()
                        .child(button("Timing", g.timing, Edit::Timing, cx))
                        .child(button("Velocity", g.velocity, Edit::Velocity, cx))
                        .child(div().flex_1())
                        .child(button(
                            self.tr("groove.original"),
                            g.bypass,
                            Edit::Bypass,
                            cx,
                        ))
                        .child(button(self.tr("groove.clear"), false, Edit::Clear, cx)),
                );
            if !pool.templates.contains(&g.template) {
                card = card.child(button(self.tr("groove.save"), false, Edit::Save, cx));
            }
            panel = panel.child(card);
            if g.active() {
                panel = panel.child(
                    row()
                        .child(div().size(px(5.)).bg(rgb(ds.warning)))
                        .child(caption(self.tr("groove.preview"))),
                );
            }
        } else {
            panel = panel.child(caption(self.tr(if pool.templates.is_empty() {
                "groove.start"
            } else {
                "groove.saved"
            })));
        }
        panel
            .child(
                row()
                    .pt(px(3.))
                    .border_t_1()
                    .border_color(rgb(ds.border))
                    .child(caption("GROOVE POOL"))
                    .child(caption("·"))
                    .child(pool.templates.len().to_string()),
            )
            .children(pool.templates.iter().enumerate().map(|(i, t)| {
                let active = clip.groove.as_ref().is_some_and(|g| g.template == *t);
                let deleting = pool.deleting == Some(i);
                row()
                    .child(
                        self.roll_button(
                            t.name.clone(),
                            active,
                            RollAction::Groove(Edit::Apply(i)),
                            cx,
                        )
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .justify_start(),
                    )
                    .child(self.roll_button(
                        summary(t),
                        active,
                        RollAction::Groove(Edit::Apply(i)),
                        cx,
                    ))
                    .child(button(
                        if deleting {
                            self.tr("groove.delete")
                        } else {
                            "×"
                        },
                        deleting,
                        Edit::Forget(i),
                        cx,
                    ))
            }))
    }
}

pub(super) fn paint_preview(
    grid: &geometry::Grid,
    ds: &DesignSystem,
    clip: &MidiClip,
    performed: &Pattern,
    window: &mut Window,
) {
    let h = (f32::from(grid.velocity.size.height) - 16.).max(0.);
    if grid.pixels_per_beat <= 0. || h <= 0. {
        return;
    }
    let notes = performed.notes();
    let start = (grid.first_beat * PPQ as f64).floor() as i64 - PPQ;
    let end = start
        + 2 * PPQ
        + (f64::from(f32::from(grid.velocity.size.width) / grid.pixels_per_beat) * PPQ as f64)
            .ceil() as i64;
    let first = notes.partition_point(|n| n.start.0 < start);
    window.with_content_mask(
        Some(ContentMask {
            bounds: grid.velocity,
        }),
        |window| {
            for (n, orig) in notes[first..].iter().zip(clip.notes().iter().skip(first)) {
                if n.start.0 > end {
                    break;
                }
                if clip.muted_notes.contains(&n.id) {
                    continue;
                }
                let x = grid.x(n.start.0 as f64 / PPQ as f64) + px(9.);
                let old = grid.x(orig.start.0 as f64 / PPQ as f64) + px(9.);
                let y = grid.velocity.bottom() - px(h * f32::from(n.velocity) / 127.);
                super::grid_background::rectangle(
                    window,
                    x.min(old),
                    y,
                    f32::from(x - old).abs(),
                    1.,
                    (ds.warning << 8) | 0x99,
                );
                super::grid_background::rectangle(
                    window,
                    x - px(2.),
                    y - px(2.),
                    5.,
                    5.,
                    (ds.warning << 8) | 0xff,
                );
            }
        },
    );
}
