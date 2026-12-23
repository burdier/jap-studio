//! Stereo patch bay in the existing device card. Ports accept clicks and native drops.
mod inside;
use super::*;
use crate::ui::{
    components::{
        button::recessed_well,
        device_layout::{DEVICE_KNOB_D, DEVICE_KNOB_W, device_mode_row},
        fx_knob::{FxKnobConfig, fx_knob},
        slider::{FractionSet, Reset},
    },
    lua_components::patch::{Draft, Editor},
};
use elevate::scripting::audio_components::patch::{Block, CORE, IN, Kind, OUT};
use gpui::{PathBuilder, Render, Window, canvas, point};

#[derive(Clone)]
struct Cable {
    fx: FxId,
    port: u8,
    name: &'static str,
    color: u32,
}
impl Render for Cable {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .text_xs()
            .text_color(rgb(self.color))
            .child(format!("{} ● ──▶", self.name))
    }
}

const WIDTH: f32 = 838.;
const NODE: f32 = 88.;
const H: f32 = 80.;
fn center(i: usize, count: usize) -> f32 {
    NODE / 2. + (WIDTH - NODE) * i as f32 / (count - 1) as f32
}

fn cables(d: &Draft, ds: &DesignSystem) -> impl IntoElement + use<> {
    let ports = d.displayed_order();
    let wires = if d.inner {
        d.patch.circuit.wires.clone()
    } else {
        d.patch.wires.clone()
    };
    let selected = d.selected;
    let shadow = ds.panel_dark;
    let active = ds.accent;
    let ink = ds.cyan;
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            for [a, b] in &wires {
                let Some(i) = ports.iter().position(|x| x == a) else {
                    continue;
                };
                let Some(j) = ports.iter().position(|x| x == b) else {
                    continue;
                };
                let x = center(i, ports.len()) + NODE / 2. - 8.;
                let y = center(j, ports.len()) - NODE / 2. + 8.;
                let at =
                    |x: f32, dy: f32| point(bounds.left() + px(x), bounds.top() + px(H / 2. + dy));
                let lit = *a == selected || *b == selected;
                let color = if lit { active } else { ink };
                let span = i.abs_diff(j);
                for (width, shade, offset) in [
                    (4.5, shadow, 1.),
                    (if lit { 3.2 } else { 2.6 }, color, 0.),
                    (1., blend_color(color, 0xffffff, 35), -0.7),
                ] {
                    let mut path = PathBuilder::stroke(px(width));
                    path.move_to(at(x, offset));
                    if i + 1 == j {
                        let curl = ((y - x) * 0.34).min(76.);
                        path.cubic_bezier_to(
                            at(y, offset),
                            at(x + curl, offset + 13.),
                            at(y - curl, offset + 13.),
                        );
                    } else {
                        let dy = (24. + span as f32 * 1.5)
                            * if j < i || span % 2 == 1 { 1. } else { -1. };
                        let mid = (x + y) / 2.;
                        path.cubic_bezier_to(
                            at(mid, dy + offset),
                            at(x + 28., offset),
                            at(x + 14., dy + offset),
                        );
                        path.cubic_bezier_to(
                            at(y, offset),
                            at(y - 14., dy + offset),
                            at(y - 28., offset),
                        );
                    }
                    if let Ok(p) = path.build() {
                        window.paint_path(p, rgb(shade));
                    }
                }
            }
        },
    )
    .absolute()
    .inset_0()
}

impl DawApp {
    fn patch_node(&self, target: FxTarget, d: &Draft, index: usize, cx: &mut Context<Self>) -> Div {
        let ds = &self.ds;
        let order = d.displayed_order();
        let port = order[index];
        let fx = target.node.unwrap();
        let key = fx.0 as usize * 8 + port as usize;
        let name = if d.inner {
            self.core_name(port)
        } else {
            d.patch.title(port)
        };
        let selected = d.selected == port;
        let bypassed = d.inner
            && port == 2
            && d.patch.circuit.route() == Some(elevate::primitives::compressor::Path::Instant);
        let color = if selected { ds.accent } else { ds.cyan };
        let port_dot = |lit: bool| {
            div()
                .w(px(17.))
                .h(px(28.))
                .flex()
                .justify_center()
                .items_center()
                .cursor_pointer()
                .child(led_dot(if lit { ds.accent } else { ds.cyan }, 9., lit))
        };
        let input = port_dot(d.source.is_some())
            .id(("dsp-in", key))
            .drag_over::<Cable>(move |s, _, _, _| s.bg(rgb(color)))
            .on_drop(cx.listener(move |this, wire: &Cable, _, cx| {
                if wire.fx == fx {
                    if let Err(e) =
                        this.execute_fx_at(target, &format!("fx.dsp wire {} {port}", wire.port))
                    {
                        this.status_message = e;
                    }
                }
                cx.stop_propagation();
                cx.notify();
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| {
                    if let Err(e) = this.execute_fx_at(target, &format!("fx.dsp to {port}")) {
                        this.status_message = e;
                    }
                    cx.stop_propagation();
                    cx.notify();
                }),
            );
        let output = port_dot(d.source == Some(port))
            .id(("dsp-out", key))
            .on_drag(
                Cable {
                    fx,
                    port,
                    name,
                    color,
                },
                |c, _, _, cx| {
                    cx.stop_propagation();
                    cx.new(|_| c.clone())
                },
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                if let Err(e) = this.execute_fx_at(target, &format!("fx.dsp from {port}")) {
                    this.status_message = e;
                }
                cx.stop_propagation();
                cx.notify();
            }));
        choice_control(ds, selected, color)
            .absolute()
            .left(px(center(index, order.len()) - NODE / 2.))
            .top(px((H - 30.) / 2.))
            .w(px(NODE))
            .h(px(30.))
            .px_0()
            .py_0()
            .flex()
            .items_center()
            .when(port != IN, |box_| box_.child(input))
            .child(
                div()
                    .id(("dsp-select", key))
                    .flex_1()
                    .h_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .text_color(rgb(if bypassed { ds.muted } else { ds.text }))
                    .child(name)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            if let Err(e) =
                                this.execute_fx_at(target, &format!("fx.dsp select {port}"))
                            {
                                this.status_message = e;
                            }
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            )
            .when(port != OUT, |box_| box_.child(output))
    }

    fn patch_knob(
        &self,
        fx: FxId,
        port: u8,
        b: &Block,
        slot: usize,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (min, max, default) = b.range(slot);
        let (key, label) = b.kind.controls()[slot];
        let value = b.values[slot];
        let log = matches!(key, "cutoff" | "decay" | "time_l" | "time_r");
        let fraction = if log {
            (value / min).ln() / (max / min).ln()
        } else {
            (value - min) / (max - min)
        };
        let set: FractionSet = Rc::new(cx.listener(move |this, v: &f32, _, cx| {
            let f = v.clamp(0., 1.);
            let value = if log {
                min * (max / min).powf(f)
            } else {
                min + (max - min) * f
            };
            this.set_patch_value(fx, port, slot, value);
            cx.notify();
        }));
        let reset: Reset = Rc::new(cx.listener(move |this, _, _, cx| {
            this.set_patch_value(fx, port, slot, default);
            cx.notify();
        }));
        let value_text = match key {
            "gain" => format!("{value:.2}×"),
            "resonance" | "decay" => format!("{value:.2}"),
            "drive" | "output" => format!("{value:.1}dB"),
            "cutoff" | "time_l" | "time_r" => format!("{value:.0}"),
            _ => format!("{value:.0}%"),
        };
        fx_knob(
            &self.ds,
            FxKnobConfig {
                id: ElementId::from(("dsp-param", fx.0 as usize * 64 + port as usize * 5 + slot)),
                label: label.into(),
                value_text,
                fraction,
                bipolar: min < 0. && min == -max,
                color: self.ds.cyan,
                width: 56.,
                diameter: DEVICE_KNOB_D,
                map_armed: false,
                mods: &[],
            },
            set,
            reset,
        )
        .into_any_element()
    }

    pub(super) fn render_comp_patch(
        &self,
        target: FxTarget,
        node: &FxNode,
        editor: &Editor,
        cx: &mut Context<Self>,
    ) -> Div {
        let ds = &self.ds;
        let id = node.id;
        let d = &editor.draft;
        let dirty = d.patch != editor.applied;
        let valid = d.patch.validate().is_ok();
        let btn = |action: String, label: String, on: bool, ink: u32| {
            let cmd = format!("fx.dsp {action}");
            choice_button(ds, label, on, ink)
                .id(gpui::SharedString::from(format!("patch-{}-{action}", id.0)))
                .h(px(20.))
                .px(px(6.))
                .text_size(px(ds.caption()))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        if let Err(e) = this.execute_fx_at(target, &cmd) {
                            this.status_message = e;
                        }
                        cx.stop_propagation();
                        cx.notify();
                    }),
                )
        };
        let row = || div().flex().items_center().gap(px(4.));
        let palette = if d.inner {
            use elevate::primitives::compressor::Path;
            let route = d.patch.circuit.route();
            row()
                .child(btn("outside".into(), "‹ Rack".into(), false, ds.text))
                .child(btn(
                    "level".into(),
                    format!("Env → {}", self.tr("core.curve")),
                    route == Some(Path::Level),
                    ds.accent,
                ))
                .child(btn(
                    "reduction".into(),
                    format!("{} → Env", self.tr("core.curve")),
                    route == Some(Path::Reduction),
                    ds.accent,
                ))
                .child(btn(
                    "instant".into(),
                    self.tr("core.direct").into(),
                    route == Some(Path::Instant),
                    ds.accent,
                ))
                .when(node.sidechain.is_some(), |r| {
                    r.child(
                        div()
                            .ml(px(6.))
                            .max_w(px(146.))
                            .truncate()
                            .text_color(rgb(ds.cyan))
                            .child(format!(
                                "SC · {}",
                                self.sidechain_source_label(node.sidechain)
                            )),
                    )
                })
        } else {
            row()
                .child(btn(
                    "inside".into(),
                    self.tr("core.open").into(),
                    true,
                    ds.accent,
                ))
                .children(Kind::ALL.map(|kind| {
                    btn(
                        format!("add {}", kind.name()),
                        format!("+ {}", kind.name()),
                        false,
                        ds.cyan,
                    )
                }))
        };
        let actions = row()
            .when(!d.inner, |r| {
                r.child(btn(
                    "remove".into(),
                    self.tr("dsp.remove").into(),
                    false,
                    ds.danger,
                ))
            })
            .child(btn(
                "clear".into(),
                self.tr("dsp.clear").into(),
                false,
                ds.text,
            ))
            .child(btn(
                "undo".into(),
                self.tr("dsp.undo").into(),
                false,
                ds.text,
            ))
            .child(btn(
                "factory".into(),
                self.tr("panel.factory").into(),
                false,
                ds.text,
            ));
        let footer = row()
            .child(btn(
                "revert".into(),
                self.tr("dsp.revert").into(),
                false,
                ds.muted,
            ))
            .child(btn(
                "apply".into(),
                self.tr("dsp.apply").into(),
                dirty && valid,
                ds.accent,
            ));
        let mut inspector = row().child(badge_tag(
            ds,
            if d.inner {
                self.core_name(d.selected)
            } else {
                d.patch.title(d.selected)
            },
            ds.accent,
        ));
        if d.inner {
            inspector = self.core_inspector(target, node, d, cx);
        } else if d.selected == CORE {
            if let FxKind::Effect { parameters, .. } = &node.kind {
                let desc = self.lua_components.instances[&id].descriptor();
                for control in desc.controls.iter().filter(|c| c.id <= 6) {
                    let v = parameters
                        .get(&control.id)
                        .copied()
                        .unwrap_or(control.default);
                    inspector = inspector.child(
                        super::super::lua_component::knobs::render_lua_control_knob(
                            self,
                            ds,
                            target.track,
                            id,
                            &desc.id,
                            control,
                            v,
                            DEVICE_KNOB_W,
                            cx,
                        ),
                    );
                }
                inspector =
                    inspector.child(div().text_color(rgb(ds.muted)).child(self.tr("dsp.live")));
            }
        } else if d.selected != IN && d.selected != OUT {
            let b = &d.patch.blocks[(d.selected - 2) as usize];
            inspector = inspector
                .children((0..b.values.len()).map(|i| self.patch_knob(id, d.selected, b, i, cx)));
        } else {
            inspector = inspector.child(self.tr("dsp.stereo"));
        }
        let status = if d.source.is_some() {
            "dsp.destination"
        } else if d.inner && d.patch.circuit.route().is_none() {
            "core.invalid"
        } else if !valid {
            "dsp.invalid"
        } else if d.inner {
            "core.hint"
        } else {
            "dsp.hint"
        };
        device_stack_body(ds)
            .text_size(px(ds.caption()))
            .text_color(rgb(ds.text))
            .child(row().justify_between().child(palette).child(actions))
            .child(
                recessed_well(ds)
                    .relative()
                    .h(px(H + 2.))
                    .flex_shrink_0()
                    .child(
                        div()
                            .relative()
                            .w(px(WIDTH))
                            .h(px(H))
                            .child(cables(d, ds))
                            .children(
                                (0..d.displayed_order().len())
                                    .map(|i| self.patch_node(target, d, i, cx)),
                            ),
                    ),
            )
            .child(
                row()
                    .justify_between()
                    .child(
                        div()
                            .text_color(rgb(if valid { ds.muted } else { ds.warning }))
                            .child(self.tr(status)),
                    )
                    .child(badge_tag(
                        ds,
                        self.tr(if dirty { "dsp.draft" } else { "dsp.playing" }),
                        if dirty { ds.warning } else { ds.cyan },
                    )),
            )
            .child(
                device_mode_row(ds)
                    .justify_between()
                    .child(inspector)
                    .child(footer),
            )
    }
}
