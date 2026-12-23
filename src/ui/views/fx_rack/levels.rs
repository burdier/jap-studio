//! The rack summary follows signal order. Within a parallel group, report
//! the first hot child in display order, then check the summed output.
use super::*;
use crate::audio::effects::levels::{Bank, Level};
use crate::ui::components::meter::{format_peak_db as db, stage_meter};

fn hot_output<'a>(nodes: &'a [FxNode], bank: &Bank) -> Option<&'a str> {
    for node in nodes {
        let Some(stage) = bank.devices.get(&node.id) else {
            continue;
        };
        if let Some(name) = node
            .children()
            .and_then(|children| hot_output(children, bank))
        {
            return Some(name);
        }
        let (i, o) = stage.read();
        if i.max().max(o.max()) >= 1. {
            return Some(&node.name);
        }
    }
    None
}

fn details(input: Level, output: Level) -> String {
    let line = |label: &str, v: Level| {
        format!(
            "{label}    L {}   R {}    ·    RMS {} dBFS{}",
            db(v.hold[0]),
            db(v.hold[1]),
            db(v.rms),
            v.lufs
                .filter(|x| x.is_finite())
                .map(|x| format!("   ·   {x:.1} LUFS-S"))
                .unwrap_or_default()
        )
    };
    format!("{}\n{}", line("IN", input), line("OUT", output))
}

#[derive(Debug, PartialEq)]
enum Change {
    Matched,
    Warning,
    Loss,
    Boost,
}
fn classify(db: f32) -> Change {
    // Allow for roundoff when a f32 gain is converted back to decibels.
    if db.abs() <= 0.50001 {
        Change::Matched
    } else if db.abs() <= 1.50001 {
        Change::Warning
    } else if db < 0. {
        Change::Loss
    } else {
        Change::Boost
    }
}

fn delta(ds: &DesignSystem, i: Level, o: Level, lufs: bool) -> Div {
    let (label, ink) = if let Some(v) = i.change(o, lufs) {
        let ink = match classify(v) {
            Change::Matched => ds.success,
            Change::Warning => ds.warning,
            Change::Loss => ds.danger,
            Change::Boost => {
                if ds.is_dark() {
                    0xc89bff
                } else {
                    0x7832b7
                }
            }
        };
        let label = if v.is_finite() {
            format!("Δ {:+.1}", if v.abs() < 0.05 { 0. } else { v })
        } else {
            "Δ −∞".to_string()
        };
        (label, ink)
    } else {
        (
            if lufs && i.rms >= 0.0001 && i.lufs.is_none() {
                "Δ …"
            } else {
                "Δ —"
            }
            .to_string(),
            ds.muted,
        )
    };
    div()
        .flex_shrink_0()
        .text_size(px(10.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgb(ink))
        .child(label)
}

impl DawApp {
    pub(super) fn rack_levels_switch(
        &self,
        owner: TrackId,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<Div> {
        let ds = &self.ds;
        let over = self.fx.levels.get(&owner).is_some_and(|b| {
            let (i, o) = b.rack.read();
            i.max().max(o.max()) >= 1.
                || b.devices.values().any(|stage| {
                    let (i, o) = stage.read();
                    i.max().max(o.max()) >= 1.
                })
        });
        let label = self.tr("fx.levels");
        let label = if over {
            format!("{label} · OVER")
        } else {
            label.to_string()
        };
        choice_button(
            ds,
            label,
            self.fx.show_levels,
            if over { ds.danger } else { ds.accent },
        )
        .id("fx-levels")
        .px(px(7.))
        .h(px(21.))
        .flex()
        .items_center()
        .text_size(px(11.))
        .cursor_pointer()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _, _, cx| {
                this.fx.show_levels = !this.fx.show_levels;
                cx.stop_propagation();
                cx.notify();
            }),
        )
    }

    pub(super) fn rack_levels(
        &self,
        owner: TrackId,
        chain: &FxChain,
        cx: &mut Context<Self>,
    ) -> Div {
        let ds = &self.ds;
        let bank = self.fx.levels.get(&owner);
        let (input, output) = bank.map(|b| b.rack.read()).unwrap_or_default();
        let hot = if input.max() >= 1. {
            Some("IN")
        } else {
            bank.and_then(|b| hot_output(chain.nodes(), b))
                .or_else(|| (output.max() >= 1.).then_some("OUT"))
        };
        let headroom = if output.max() > 1e-4 {
            format!(
                "{} {:.1} dB",
                self.tr("fx.headroom"),
                -20. * output.max().log10()
            )
        } else {
            format!("{} —", self.tr("fx.headroom"))
        };
        let tip = format!("{}\n{}", details(input, output), self.tr("fx.peak_hint"));
        let lufs = self.fx.match_lufs;
        let peak_delta = if input.max() > 1e-4
            && output.max() > 1e-4
            && input.max().is_finite()
            && output.max().is_finite()
        {
            format!("PK Δ {:+.1} dB", 20. * (output.max() / input.max()).log10())
        } else {
            "PK Δ —".into()
        };
        let trim_tip = self.tr("fx.trim_hint");
        let reset = self.tr("fx.clear");
        div()
            .w_full()
            .flex_shrink_0()
            .flex()
            .items_center()
            .flex_wrap()
            .gap(px(10.))
            .px(px(9.))
            .py(px(4.))
            .border_b_1()
            .border_color(rgb(ds.frame_border()))
            .text_size(px(11.))
            .text_color(rgb(ds.text))
            .when(bank.is_some(), |row| {
                row.child(
                    div()
                        .id("fx-rack-peak")
                        .min_w(px(245.))
                        .max_w(px(500.))
                        .flex_1()
                        .flex()
                        .items_center()
                        .gap(px(14.))
                        .tooltip(move |w, c| Tooltip::new(tip.clone()).build(w, c))
                        .child(stage_meter(ds, "IN", input.peak, input.hold))
                        .child(stage_meter(ds, "OUT", output.peak, output.hold)),
                )
                .child(div().text_color(rgb(ds.muted)).child("dBFS"))
                .child(
                    div()
                        .min_w(px(118.))
                        .text_color(rgb(if output.max() >= 1. {
                            ds.danger
                        } else {
                            ds.text
                        }))
                        .child(headroom),
                )
                .child(
                    div()
                        .id("fx-peak-change")
                        .min_w(px(67.))
                        .text_color(rgb(ds.muted))
                        .child(peak_delta)
                        .tooltip({
                            let label = self.tr("fx.peak_delta");
                            move |w, c| Tooltip::new(label).build(w, c)
                        }),
                )
                .child(
                    div()
                        .id("fx-level-mode")
                        .flex()
                        .items_center()
                        .gap(px(4.))
                        .cursor_pointer()
                        .child(
                            choice_button(ds, if lufs { "LUFS-S" } else { "RMS" }, lufs, ds.accent)
                                .px(px(5.)),
                        )
                        .child(delta(ds, input, output, lufs))
                        .child(if lufs { "LU" } else { "dB" })
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                this.fx.match_lufs = !this.fx.match_lufs;
                                cx.stop_propagation();
                                cx.notify();
                            }),
                        )
                        .tooltip({
                            let hint = self.tr("fx.match_mode");
                            move |w, c| Tooltip::new(hint).build(w, c)
                        }),
                )
                .child(
                    choice_button(ds, reset, false, ds.accent)
                        .id("fx-reset-all")
                        .px(px(7.))
                        .py(px(3.))
                        .cursor_pointer()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                this.reset_fx_levels(owner, None);
                                cx.stop_propagation();
                                cx.notify();
                            }),
                        ),
                )
            })
            .when(bank.is_none(), |row| {
                row.child(
                    div()
                        .text_color(rgb(ds.muted))
                        .child(self.tr("fx.no_levels")),
                )
            })
            .child(
                choice_button(ds, "+ Trim −6 dB", false, ds.accent)
                    .id("fx-headroom")
                    .px(px(7.))
                    .py(px(3.))
                    .cursor_pointer()
                    .tooltip(move |w, c| Tooltip::new(trim_tip).build(w, c))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.trim_rack_input(owner);
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            )
            .when_some(hot, |row, name| {
                row.child(
                    div()
                        .max_w(px(200.))
                        .truncate()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(ds.danger))
                        .child(format!("OVER · {name}")),
                )
            })
    }

    pub(super) fn match_indicator(
        &self,
        owner: TrackId,
        node: &FxNode,
        i: Level,
        o: Level,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<Div> {
        let id = node.id;
        let ds = &self.ds;
        let lufs = self.fx.match_lufs;
        let tip = format!(
            "{} {:+.1} dB\n{}\n{}\n{}",
            self.tr("fx.output_trim"),
            f32::from(node.output_db10) / 10.,
            details(i, o),
            self.tr(if lufs {
                "fx.lufs_hint"
            } else {
                "fx.match_hint"
            }),
            self.tr(if lufs {
                "fx.lufs_delta"
            } else {
                "fx.rms_delta"
            })
        );
        delta(ds, i, o, lufs)
            .id(("fx-match", id.0 as usize))
            .px(px(3.))
            .rounded(px(3.))
            .cursor_pointer()
            .when(node.output_db10 != 0, |v| {
                v.bg(rgb(ds.panel_dark))
                    .border_b_1()
                    .border_color(rgb(ds.accent))
            })
            .hover(|v| v.bg(rgb(ds.frame_border())))
            .tooltip(move |w, c| Tooltip::new(tip.clone()).build(w, c))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    if let Err(error) = this.match_fx_level(owner, id, e.modifiers.shift) {
                        this.status_message = error;
                    }
                    cx.notify();
                }),
            )
    }

    pub(super) fn device_levels(
        &self,
        owner: TrackId,
        node: &FxNode,
        collapsed: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let ds = &self.ds;
        let id = node.id;
        let compact =
            !collapsed && self.fx_device_card_width(node) <= DeviceWidth::CompactNarrow.px();
        let row = div()
            .w_full()
            .flex_shrink_0()
            .flex()
            .items_center()
            .gap(px(7.))
            .px(px(6.))
            .h(px(if compact {
                48.
            } else if collapsed {
                34.
            } else {
                21.
            }))
            .when(compact || collapsed, |r| r.flex_col().gap_0())
            .text_size(px(10.5))
            .text_color(rgb(ds.muted))
            .border_b_1()
            .border_color(rgb(ds.frame_border()));
        let Some(stage) = self.fx.levels.get(&owner).and_then(|b| b.devices.get(&id)) else {
            return row
                .child(if node.enabled { "—" } else { "BYPASS" })
                .into_any_element();
        };
        let (i, o) = stage.read();
        let tip = format!(
            "{}\n{}\n{}",
            details(i, o),
            self.tr(if self.fx.match_lufs {
                "fx.lufs_delta"
            } else {
                "fx.rms_delta"
            }),
            self.tr("fx.peak_hint")
        );
        let hot = i.max().max(o.max()) >= 1.;
        row.id(("fx-stage", id.0 as usize))
            .cursor_pointer()
            .tooltip(move |w, c| Tooltip::new(tip.clone()).build(w, c))
            .when(collapsed, |r| {
                r.child(
                    div()
                        .text_color(rgb(if hot { ds.danger } else { ds.text }))
                        .child(if hot {
                            "OVER".to_string()
                        } else {
                            format!("OUT {}", db(o.max()))
                        }),
                )
            })
            .when(!collapsed, |r| {
                r.child(stage_meter(ds, "IN", i.peak, i.hold).when(compact, |m| m.w_full()))
                    .child(stage_meter(ds, "OUT", o.peak, o.hold).when(compact, |m| m.w_full()))
            })
            .child(self.match_indicator(owner, node, i, o, cx))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| {
                    this.reset_fx_levels(owner, Some(id));
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .into_any_element()
    }
}

#[test]
fn gain_colors_follow_rms_not_held_peaks() {
    let input = Level {
        rms: 0.2,
        hold: [1.; 2],
        ..Level::default()
    };
    assert_eq!(Level::default().change(input, false), None);
    for (db, want) in [
        (0., Change::Matched),
        (-0.5, Change::Matched),
        (0.5, Change::Matched),
        (-0.51, Change::Warning),
        (1.5, Change::Warning),
        (-1.5, Change::Warning),
        (1.51, Change::Boost),
        (-1.51, Change::Loss),
    ] {
        let out = Level {
            rms: input.rms * 10_f32.powf(db / 20.),
            ..input
        };
        assert_eq!(classify(input.change(out, false).unwrap()), want);
    }
    assert_eq!(
        classify(input.change(Level::default(), false).unwrap()),
        Change::Loss
    );
}
