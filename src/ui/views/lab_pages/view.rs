use super::{
    catalog::{CATALOG, Filter},
    lab,
};
use crate::ui::{
    DawApp,
    components::{
        button::pill_button,
        curve_overlay::{CurveModel, CurvePath, paint},
        tree,
    },
    design::blend_color,
    synth::LabTab,
};
use gpui::{
    Context, Div, FontWeight, MouseButton, MouseDownEvent, canvas,
    component::{input::Input, tooltip::Tooltip},
    div,
    prelude::*,
    px, rgb,
};

impl DawApp {
    pub(in crate::ui) fn render_lab_bank(
        &self,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let ds = &self.ds;
        let b = &self.synth_ui.lab_browser;
        let r = &b.results;
        let active = b.active(&self.synth.params.preset_name);
        let compact = b.compact;
        let total = r.hits.len();
        let count = r
            .position(active)
            .map_or_else(|| total.to_string(), |i| format!("{} / {total}", i + 1));
        let focus = b.focus.clone();
        let current_label = self.lab_copy("lab_bank.locate", "Show current");
        let toolbar = div()
            .flex_shrink_0()
            .flex()
            .items_center()
            .gap_2()
            .px_2()
            .py_1()
            .border_b_1()
            .border_color(rgb(ds.border))
            .bg(rgb(ds.panel))
            .when_some(b.input.as_ref(), |bar, input| {
                bar.child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(Input::new(input).w_full().cleanable(true)),
                )
            })
            .child(
                div()
                    .flex_shrink_0()
                    .text_size(px(11.))
                    .text_color(rgb(ds.muted))
                    .child(count),
            )
            .when(active.is_some(), |bar| {
                bar.child(
                    pill_button(ds, current_label, false, ds.cyan)
                        .id("lab-locate")
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|s, _, w, cx| {
                                s.locate_lab_patch(w, cx);
                                cx.stop_propagation();
                            }),
                        ),
                )
            });
        let star_count = r.stars.len();
        let filters = [
            (
                Filter::All,
                self.lab_copy("lab_bank.all", "All sounds"),
                CATALOG.items.len(),
            ),
            (
                Filter::Stars,
                self.lab_copy("lab_bank.stars", "Favorites"),
                star_count,
            ),
            (
                Filter::Recent,
                self.lab_copy("lab_bank.recent", "Recent"),
                r.recent.len(),
            ),
            (
                Filter::Factory,
                self.lab_copy("lab_bank.factory", "Factory"),
                lab::NAMES.len(),
            ),
        ];
        let sidebar = div()
            .id("lab-bank-families")
            .track_scroll(&b.groups)
            .overflow_y_scroll()
            .w_full()
            .flex_shrink_0()
            .h_full()
            .border_r_1()
            .border_color(rgb(ds.border))
            .bg(rgb(ds.panel))
            .p_1()
            .children(
                filters
                    .into_iter()
                    .chain(
                        CATALOG
                            .families
                            .iter()
                            .map(|(&name, &count)| (Filter::Family(name), name, count)),
                    )
                    .enumerate()
                    .map(|(i, (filter, label, n))| {
                        let selected = r.filter == filter;
                        div()
                            .id(("lab-family", i))
                            .h(px(25.))
                            .flex()
                            .items_center()
                            .gap_1()
                            .px_2()
                            .when(i == 4, |d| {
                                d.mt_1().border_t_1().border_color(rgb(ds.border))
                            })
                            .rounded(px(ds.radius_sm))
                            .cursor_pointer()
                            .text_color(rgb(if selected { ds.focus_ink() } else { ds.text }))
                            .when(selected, |d| {
                                d.bg(rgb(blend_color(ds.panel, ds.accent, 17)))
                                    .font_weight(FontWeight::SEMIBOLD)
                            })
                            .when(!selected, |d| d.hover(|v| v.bg(rgb(ds.panel_hover))))
                            .child(div().flex_1().min_w_0().truncate().child(label))
                            .child(
                                div()
                                    .text_size(px(10.))
                                    .text_color(rgb(ds.muted))
                                    .child(n.to_string()),
                            )
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |s, _, w, cx| {
                                    s.filter_bank(filter, w, cx);
                                    cx.stop_propagation();
                                }),
                            )
                    }),
            );
        let list = if total == 0 {
            let msg = match r.filter {
                Filter::Stars if star_count == 0 => {
                    self.lab_copy("lab_bank.no_stars", "Click a star to keep a sound here.")
                }
                Filter::Recent if r.recent.is_empty() => {
                    self.lab_copy("lab_bank.no_recent", "Sounds you try will appear here.")
                }
                _ => self.lab_copy("lab_bank.no_match", "No matches"),
            };
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap_2()
                .items_center()
                .justify_center()
                .text_color(rgb(ds.muted))
                .child(msg)
                .child(
                    pill_button(
                        ds,
                        self.lab_copy("lab_bank.reset", "Clear filters"),
                        false,
                        ds.cyan,
                    )
                    .id("lab-clear-filter")
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|s, _, w, cx| {
                            s.synth_ui.lab_browser.results.query.clear();
                            if let Some(input) = &s.synth_ui.lab_browser.input {
                                input.update(cx, |i, cx| i.set_value("", w, cx));
                            }
                            s.filter_bank(Filter::All, w, cx);
                            cx.stop_propagation();
                        }),
                    ),
                )
                .into_any_element()
        } else {
            tree::list(
                "lab-bank-hits",
                total,
                &b.scroll,
                cx.processor(move |s, range: std::ops::Range<usize>, _, cx| {
                    range
                        .filter_map(|row| {
                            let id = *s.synth_ui.lab_browser.results.hits.get(row)?;
                            Some(s.bank_row(id, Some(id) == active, compact, cx))
                        })
                        .collect()
                }),
            )
            .into_any_element()
        };
        let entity = cx.weak_entity();
        div()
            .id("lab-bank")
            .relative()
            .w_full()
            .flex_1()
            .min_h(px(166.))
            .min_w_0()
            .flex()
            .flex_col()
            .overflow_hidden()
            .text_color(rgb(ds.text))
            .text_size(px(12.))
            .bg(rgb(ds.panel_dark))
            .when_some(focus, |d, f| d.track_focus(&f))
            .capture_key_down(cx.listener(|s, e, w, cx| s.bank_key(e, w, cx)))
            .child(
                canvas(
                    move |bounds, w, _| {
                        let next = bounds.size.width < px(760.) || bounds.size.height < px(215.);
                        if next != compact {
                            w.on_next_frame(move |_, cx| {
                                let _ = entity.update(cx, |s, cx| {
                                    s.synth_ui.lab_browser.compact = next;
                                    cx.notify();
                                });
                            });
                        }
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .size_full(),
            )
            .child(toolbar)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .overflow_hidden()
                    .child(
                        div()
                            .relative()
                            .h_full()
                            .w(px(if compact { 125. } else { 175. }))
                            .flex_shrink_0()
                            .child(sidebar)
                            .child(
                                gpui::base::Scrollbar::vertical(&b.groups)
                                    .id("lab-family-scroll")
                                    .mode(gpui::base::ScrollbarMode::Always),
                            ),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .flex()
                            .flex_col()
                            .relative()
                            .child(list)
                            .when(total > 0, |d| {
                                d.child(
                                    gpui::base::Scrollbar::vertical(&b.scroll)
                                        .id("lab-sound-scroll")
                                        .mode(gpui::base::ScrollbarMode::Always),
                                )
                            }),
                    )
                    .when(!compact, |d| d.child(self.patch_summary(cx))),
            )
    }

    fn bank_row(
        &self,
        id: usize,
        selected: bool,
        compact: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let ds = &self.ds;
        let item = &CATALOG.items[id];
        let starred = self.synth_ui.lab_browser.results.stars.contains(&item.key);
        let star_tip = if starred {
            self.lab_copy("lab_bank.unstar", "Remove favorite")
        } else {
            self.lab_copy("lab_bank.star", "Add favorite")
        };
        let bg = if selected {
            blend_color(ds.panel_dark, ds.accent, 19)
        } else {
            ds.panel_dark
        };
        let hover = if selected {
            blend_color(ds.panel_dark, ds.accent, 26)
        } else {
            ds.panel_hover
        };
        div()
            .id(("lab-patch", id))
            .h(px(28.))
            .w_full()
            .flex()
            .items_center()
            .pr_3()
            .gap_1()
            .bg(rgb(bg))
            .border_b_1()
            .border_color(rgb(ds.frame_border()))
            .cursor_pointer()
            .hover(move |d| d.bg(rgb(hover)))
            .child(
                div()
                    .w(px(3.))
                    .h_full()
                    .when(selected, |d| d.bg(rgb(ds.accent))),
            )
            .child(
                div()
                    .id(("lab-patch-star", id))
                    .w(px(25.))
                    .h_full()
                    .flex()
                    .flex_shrink_0()
                    .justify_center()
                    .items_center()
                    .text_size(px(15.))
                    .text_color(rgb(if starred { ds.orange } else { ds.muted }))
                    .hover(|d| d.text_color(rgb(ds.orange)))
                    .child(if starred { "★" } else { "☆" })
                    .tooltip(move |w, cx| Tooltip::new(star_tip).build(w, cx))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |s, e: &MouseDownEvent, w, cx| {
                            if e.click_count == 1 {
                                s.star_lab_patch(id, cx);
                            }
                            s.synth_ui.lab_browser.focus_list(w, cx);
                            cx.stop_propagation();
                        }),
                    ),
            )
            .child(
                div()
                    .min_w_0()
                    .flex_1()
                    .truncate()
                    .when(selected, |d| {
                        d.font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(ds.focus_ink()))
                    })
                    .child(item.title()),
            )
            .when(!compact, |d| {
                d.child(
                    div()
                        .text_size(px(10.5))
                        .flex_shrink_0()
                        .text_color(rgb(if selected { ds.focus_ink() } else { ds.muted }))
                        .child(item.group),
                )
            })
            .tooltip(move |w, cx| {
                Tooltip::new(format!("{} · {}", item.title(), item.group)).build(w, cx)
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |s, e: &MouseDownEvent, w, cx| {
                    if e.click_count == 2 && s.synth.params.preset_name == item.name {
                        s.lab_bank_tab(LabTab::Panel, None, w, cx);
                    } else {
                        s.use_lab_patch(id);
                        s.synth_ui.lab_browser.focus_list(w, cx);
                    }
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
    }

    fn patch_summary(&self, cx: &mut Context<Self>) -> Div {
        let ds = &self.ds;
        let params = &self.synth.params;
        let p = lab::LabPatch::from_params(params);
        let name = params
            .preset_name
            .trim_start_matches("Lab 440 · ")
            .to_owned();
        let count =
            p.layers().iter().filter(|l| l.level > 0.).count() + usize::from(p.first_level > 0.);
        let filter = lab::filter_name(params.get_param(lab::FILTER_MODEL));
        let total = p.attack + p.decay + p.release + 0.35;
        let a = p.attack / total;
        let d = a + p.decay / total;
        let r = 1. - p.release / total;
        let graph = CurveModel {
            grid_x: vec![a, d, r],
            grid_y: vec![0.5],
            curves: vec![CurvePath {
                points: vec![(0., 0.), (a, 1.), (d, p.sustain), (r, p.sustain), (1., 0.)],
                color: ds.cyan,
                stroke_px: 1.5,
                fill_alpha: 33,
            }],
            ..Default::default()
        };
        let style = ds.clone();
        div()
            .flex()
            .flex_col()
            .gap(px(5.))
            .px_3()
            .py_2()
            .w(px(240.))
            .flex_shrink_0()
            .h_full()
            .overflow_hidden()
            .border_l_1()
            .border_color(rgb(ds.border))
            .bg(rgb(ds.panel))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .text_color(rgb(ds.muted))
                    .text_size(px(10.5))
                    .child(self.lab_copy("lab_bank.loaded", "Loaded sound"))
                    .child(
                        pill_button(
                            ds,
                            self.lab_copy("lab_bank.edit", "Edit patch"),
                            false,
                            ds.cyan,
                        )
                        .id("lab-bank-edit")
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|s, _, w, cx| {
                                s.lab_bank_tab(LabTab::Panel, None, w, cx);
                                cx.stop_propagation();
                                cx.notify();
                            }),
                        ),
                    ),
            )
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(14.))
                    .max_h(px(39.))
                    .overflow_hidden()
                    .child(name),
            )
            .child(
                div()
                    .text_size(px(11.))
                    .text_color(rgb(ds.muted))
                    .child(format!("{count} VCO  ·  {filter}  ·  {:.0} Hz", p.cutoff)),
            )
            .child(
                canvas(
                    |_, _, _| {},
                    move |bounds, _, w, cx| paint::paint_model(bounds, &style, &graph, w, cx),
                )
                .w_full()
                .flex_1()
                .min_h(px(24.))
                .max_h(px(76.)),
            )
            .child(
                div()
                    .flex()
                    .justify_between()
                    .text_size(px(10.))
                    .text_color(rgb(ds.muted))
                    .children([
                        format!("A {:.0}ms", p.attack * 1000.),
                        format!("D {:.0}ms", p.decay * 1000.),
                        format!("S {:.0}%", p.sustain * 100.),
                        format!("R {:.0}ms", p.release * 1000.),
                    ]),
            )
    }
}
