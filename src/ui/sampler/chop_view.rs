//! Mode-specific controls for Hay Chop. Only the controls that affect the
//! selected playback mode are interactive, including inside a narrow dock.
use super::chop::Action;
use crate::ui::{
    DawApp,
    components::{
        button::pill_button,
        device_layout::{ChoiceStepperConfig, StepCallback, choice_stepper},
        slider::slider_bar,
        tree::TreeStyle,
    },
};
use elevate::{
    devices::{
        filter::FilterMode,
        sampler::{
            chop::{Chop, LIMIT, Page, Playback, SliceBy},
            *,
        },
    },
    musical::pitch::note_name,
};
use gpui::{Context, Div, ElementId, IntoElement, MouseButton, div, prelude::*, px, rgb, rgba};
use std::rc::Rc;

// Quarter-note units. Longer choices keep a whole song within the pad limit.
pub(super) const DIVISIONS: &[(&str, f32)] = &[
    ("1/32", 0.125),
    ("1/16T", 1. / 6.),
    ("1/16", 0.25),
    ("1/8T", 1. / 3.),
    ("1/8", 0.5),
    ("1/4T", 2. / 3.),
    ("1/4", 1.),
    ("1/2", 2.),
    ("1/1", 4.),
    ("8 beats", 8.),
    ("16 beats", 16.),
    ("32 beats", 32.),
    ("64 beats", 64.),
    ("128 beats", 128.),
];

impl DawApp {
    fn chop_button(
        &self,
        name: &'static str,
        on: bool,
        action: Action,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        pill_button(&self.ds, name, on, self.ds.accent)
            .id(name)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| {
                    this.chop_action(action, cx);
                    cx.stop_propagation();
                }),
            )
    }

    pub(super) fn chop_view(
        &self,
        wave: gpui::AnyElement,
        keyboard: gpui::AnyElement,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let ds = &self.ds;
        let p = &self.sampler.params;
        let c = p.chop.as_ref().unwrap();
        let sliced = c.page == Page::Slice;
        let classic = c.page == Page::Classic;
        let count = p.active_cuts().count() + 1;
        let mut button = |name, on, action| self.chop_button(name, on, action, cx);
        let divider = || div().mx_1().w(px(1.)).h(px(16.)).bg(rgb(ds.border));
        let mut bar = div()
            .flex()
            .items_center()
            .flex_wrap()
            .gap_1()
            .px_2()
            .py_1()
            .flex_shrink_0()
            .bg(rgb(ds.panel_dark))
            .child(button("Classic", classic, Action::Page(Page::Classic)))
            .child(button(
                "1-Shot",
                c.page == Page::Shot,
                Action::Page(Page::Shot),
            ))
            .child(button("Slice", sliced, Action::Page(Page::Slice)))
            .child(divider());
        if classic {
            bar = bar.child(button("Loop", p.looped, Action::Loop));
        } else {
            bar = bar
                .child(button("Trigger", !c.gate, Action::Gate(false)))
                .child(button("Gate", c.gate, Action::Gate(true)));
        }
        bar = bar
            .child(button("Snap", c.snap, Action::Snap))
            .child(button("Reverse", p.reverse, Action::Reverse))
            .child(button("Full range", false, Action::Full))
            .child(divider());
        if sliced {
            for (label, mode) in [
                ("Mono", Playback::Mono),
                ("Poly", Playback::Poly),
                ("Thru", Playback::Thru),
            ] {
                bar = bar.child(button(label, c.playback == mode, Action::Playback(mode)));
            }
        }
        if c.page == Page::Shot {
            bar = bar.child(button("Keytrack", c.shot_keytrack, Action::Keytrack));
        }
        if c.is_polyphonic() {
            bar = bar.child(button("Retrig", c.retrig, Action::Retrig));
        }
        bar = bar
            .child(divider())
            .child(button("Filter", p.filter, Action::Filter));
        if p.filter {
            for (label, mode) in [
                ("LP", FilterMode::LowPass),
                ("HP", FilterMode::HighPass),
                ("BP", FilterMode::BandPass),
            ] {
                bar = bar.child(button(
                    label,
                    p.filter_mode == mode,
                    Action::FilterMode(mode),
                ));
            }
        }
        if classic && p.looped {
            let length = p.loop_length();
            let set = Rc::new(cx.listener(|this, value: &f32, _, cx| {
                this.sampler.params.set_loop_length(*value * 100.);
                this.apply_chop(cx);
            }));
            let reset = Rc::new(cx.listener(|this, _: &(), _, cx| {
                this.sampler.params.set_loop_length(100.);
                this.apply_chop(cx);
            }));
            bar = bar
                .child(divider())
                .child("Loop length")
                .child(div().w(px(116.)).child(slider_bar(
                    TreeStyle::from(ds),
                    ds.cyan,
                    ElementId::from(("chop-loop-length", self.active_sampler_id.0 as usize)),
                    length / 100.,
                    set,
                    reset,
                )))
                .child(
                    div()
                        .w(px(46.))
                        .text_color(rgb(ds.cyan))
                        .child(format!("{length:.1}%")),
                );
        }
        let mut body = div()
            .id("hay-chop-body")
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .overflow_y_scroll()
            .child(bar)
            .when(sliced, |el| el.child(self.chop_slicing_row(c, count, cx)))
            .child(self.candidate_view(sliced, cx))
            .child(div().flex().flex_shrink_0().h(px(182.)).child(wave));
        if sliced {
            body = body.child(self.chop_pads(c.first_key, count, cx));
        }
        let hint = match c.page {
            Page::Slice if c.is_thru() => {
                "Thru plays from a pad to the end of the region. A new pad replaces the previous one."
            }
            Page::Slice if c.playback == Playback::Poly => {
                "Play pads together. Retrig cuts the previous voice only when you repeat its key."
            }
            Page::Slice => {
                "Play one slice at a time. Double-click to add or remove a cut. Drag to move it."
            }
            Page::Classic => {
                "Hold to play chords. Loop sustains while held. Retrig replaces a repeated note."
            }
            Page::Shot if c.gate => "Release to fade out. Each new hit replaces the last.",
            Page::Shot => {
                "Tap once to play to the end. A new hit replaces the last, even on the same key."
            }
        };
        let mut controls = if classic {
            vec![CLASSIC_START, CLASSIC_LENGTH]
        } else {
            vec![START, END]
        };
        if classic && p.looped {
            controls.push(LOOP_XFADE);
        }
        if c.is_polyphonic() {
            controls.push(VOICES);
        }
        if classic || (c.page == Page::Shot && c.shot_keytrack) {
            controls.push(ROOT);
        }
        controls.push(TUNE);
        if classic {
            controls.extend([ATTACK, DECAY, SUSTAIN, RELEASE]);
        } else {
            controls.extend([FADE_IN, FADE_OUT]);
        }
        if p.filter {
            controls.extend([CUTOFF, RESONANCE, VEL_FILTER]);
        }
        controls.extend([VEL_VOLUME, GAIN, PAN]);
        body.child(
            div()
                .flex()
                .flex_shrink_0()
                .flex_wrap()
                .items_center()
                .gap_1()
                .px_2()
                .py_1()
                .bg(rgb(ds.panel))
                .children(
                    controls
                        .into_iter()
                        .map(|id| self.sample_knob(id, cx).into_any_element()),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(184.))
                        .px_2()
                        .text_color(rgb(ds.muted))
                        .child(hint),
                ),
        )
        .child(
            div()
                .h(px(113.))
                .flex_shrink_0()
                .px_2()
                .py_1()
                .flex()
                .child(keyboard),
        )
    }

    fn chop_pads(&self, first: u8, count: usize, cx: &mut Context<Self>) -> Div {
        let ds = &self.ds;
        let mut pads = div()
            .flex()
            .flex_wrap()
            .flex_shrink_0()
            .px_2()
            .py_1()
            .gap_1();
        for i in 0..count {
            let note = first + i as u8;
            let color = if i % 2 == 0 { ds.cyan } else { ds.accent };
            let active = self.sampler.held(note);
            let selected = i == self.sampler_ui.drums.pad.min(count - 1);
            let alpha = if active {
                0x90
            } else if selected {
                0x58
            } else {
                0x20
            };
            pads = pads.child(
                div()
                    .id(("hay-chop-key", i))
                    .flex_1()
                    .min_w(px(66.))
                    .overflow_hidden()
                    .cursor_pointer()
                    .border_t_2()
                    .border_color(rgb(color))
                    .bg(rgba((color << 8) | alpha))
                    .hover(move |d| d.bg(rgba((color << 8) | 0x50)))
                    .text_color(rgb(ds.text))
                    .py_1()
                    .flex()
                    .justify_center()
                    .child(format!("{}  {}", i + 1, note_name(note)))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.play_chop(i);
                            cx.notify();
                            cx.stop_propagation();
                        }),
                    ),
            );
        }
        pads
    }

    fn chop_slicing_row(&self, c: &Chop, count: usize, cx: &mut Context<Self>) -> Div {
        let ds = &self.ds;
        let pending = self.sampler_ui.chop_analysis.get(&self.active_sampler_id);
        let by = pending.map_or(c.by, |_| SliceBy::Transient);
        let sensitivity = pending.map_or(c.sensitivity, |(s, _)| *s);
        let n = usize::from(c.regions);
        let sample_beats = self.sampler.asset.as_ref().map_or(0., |a| {
            let p = &self.sampler.params;
            let span = f64::from(p.get(END) - p.get(START)) / 100.;
            (a.file.duration() * span * self.timeline.tempo.bpm() / 60.) as f32
        });
        let min = DIVISIONS
            .iter()
            .position(|&(_, beats)| beats * LIMIT as f32 + 0.00001 >= sample_beats)
            .unwrap_or(DIVISIONS.len() - 1);
        let current = DIVISIONS
            .iter()
            .position(|&(_, beats)| (c.division - beats).abs() < 0.00001)
            .unwrap_or(6);
        let index = current.max(min);
        let mut row = div()
            .flex()
            .flex_wrap()
            .items_center()
            .flex_shrink_0()
            .gap_1()
            .px_2()
            .py_1()
            .bg(rgb(ds.panel))
            .child(div().text_color(rgb(ds.muted)).child("Slice by"));
        for (label, mode, action) in [
            ("Transient", SliceBy::Transient, Action::Hits(sensitivity)),
            ("Beat", SliceBy::Beat, Action::Beats(DIVISIONS[index].1)),
            ("Region", SliceBy::Region, Action::Regions(n)),
            ("Manual", SliceBy::Manual, Action::Manual),
        ] {
            row = row.child(self.chop_button(label, by == mode, action, cx));
        }
        row = match by {
            SliceBy::Transient => {
                let set = Rc::new(cx.listener(move |this, value: &f32, _, cx| {
                    this.chop_action(Action::Hits((*value * 100.).round() as u8), cx);
                }));
                let reset = Rc::new(cx.listener(move |this, _: &(), _, cx| {
                    this.chop_action(Action::Hits(Chop::default().sensitivity), cx);
                }));
                row.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .pl_2()
                        .child(if pending.is_some() {
                            "Detecting…"
                        } else {
                            "Sensitivity"
                        })
                        .child(div().w(px(120.)).child(slider_bar(
                            TreeStyle::from(ds),
                            ds.cyan,
                            ElementId::from((
                                "chop-sensitivity",
                                self.active_sampler_id.0 as usize,
                            )),
                            f32::from(sensitivity) / 100.,
                            set,
                            reset,
                        )))
                        .child(
                            div()
                                .w(px(36.))
                                .text_color(rgb(ds.cyan))
                                .child(format!("{sensitivity}%")),
                        ),
                )
            }
            SliceBy::Beat => {
                let prev = if index == min {
                    DIVISIONS.len() - 1
                } else {
                    index - 1
                };
                let next = if index + 1 == DIVISIONS.len() {
                    min
                } else {
                    index + 1
                };
                row.child(self.chop_stepper(
                    "Division",
                    DIVISIONS[index].0.into(),
                    Action::Beats(DIVISIONS[prev].1),
                    Action::Beats(DIVISIONS[next].1),
                    cx,
                ))
            }
            SliceBy::Region => {
                let prev = if n <= 1 { LIMIT } else { n - 1 };
                let next = if n >= LIMIT { 1 } else { n + 1 };
                let mut r = row.child(self.chop_stepper(
                    "Regions",
                    n.to_string(),
                    Action::Regions(prev),
                    Action::Regions(next),
                    cx,
                ));
                for (label, amount) in [("4", 4), ("8", 8), ("16", 16), ("32", 32), ("64", 64)] {
                    r = r.child(self.chop_button(label, n == amount, Action::Regions(amount), cx));
                }
                r
            }
            SliceBy::Manual => row.child(
                div()
                    .pl_2()
                    .text_color(rgb(ds.muted))
                    .child("Double-click the waveform to add or remove cuts"),
            ),
        };
        // MIDI note numbers stay unambiguous across controllers that label
        // middle C as C3 or C4. Remap the pads without shifting the sample.
        let first = c.first_key;
        let last = first + (count as u8 - 1);
        let keys = [36, 48, 60];
        let prev = keys
            .into_iter()
            .rev()
            .find(|&key| key < first)
            .unwrap_or(60);
        let next = keys.into_iter().find(|&key| key > first).unwrap_or(36);
        row.child(self.chop_button("Clear cuts", false, Action::Clear, cx))
            .child(self.chop_stepper(
                "First pad",
                format!("{} · {}", note_name(first), first),
                Action::FirstPad(prev),
                Action::FirstPad(next),
                cx,
            ))
            .child(
                div()
                    .pl_2()
                    .text_color(rgb(ds.cyan))
                    .child(format!("{count} pads  ·  MIDI {first}–{last}")),
            )
    }

    fn chop_stepper(
        &self,
        title: &'static str,
        value: String,
        prev: Action,
        next: Action,
        cx: &mut Context<Self>,
    ) -> Div {
        let step = |action| -> StepCallback {
            Rc::new(cx.listener(move |this, _, _, cx| {
                this.chop_action(action, cx);
                cx.stop_propagation();
            }))
        };
        let next = step(next);
        choice_stepper(
            &self.ds,
            ChoiceStepperConfig {
                id: ElementId::from(title),
                prefix: Some(title.into()),
                value: value.into(),
                tooltip: Some("Left-click for next · right-click for previous".into()),
                active: false,
                accent: self.ds.cyan,
                max_val_w: 78.,
            },
            step(prev),
            next.clone(),
            next,
        )
    }
}
