//! Native Hay Comp layout inspector and its optional linked compressor control.
use super::*;
use crate::ui::components::{
    device_layout::{DEVICE_KNOB_D, SIDECHAIN_WING_W, device_wing},
    fx_knob::{FxKnobConfig, fx_knob},
    slider::{FractionSet, Reset},
};
use std::collections::BTreeMap;

impl DawApp {
    pub(in crate::ui) fn panel_knob_label(&self, id: FxId) -> Option<String> {
        let draft = self.lua_components.panels.editing(id)?;
        let knob = &draft.panel.knobs[draft.index];
        let desc = self.lua_components.instances.get(&id)?.descriptor();
        let control = desc.controls.iter().find(|c| c.key == knob.key)?;
        Some(knob.label.as_ref().unwrap_or(&control.label).clone())
    }

    pub(super) fn render_panel_editor(
        &self,
        target: FxTarget,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let id = target.node?;
        let panels = &self.lua_components.panels;
        let d = panels.editing(id)?;
        let p = &d.panel;
        let knob = &p.knobs[d.index];
        let desc = self.lua_components.instances.get(&id)?.descriptor();
        let control = desc.controls.iter().find(|c| c.key == knob.key)?;
        let ds = &self.ds;
        let color = knobs::knob_accent(ds, control.id, knob.accent);
        let button = |cmd: &'static str, label: &'static str, on: bool, ink: u32| {
            let tip = match cmd {
                "fx.panel pressure" => Some(self.tr("panel.pressure_tip")),
                "fx.panel save" => Some(self.tr("panel.save_tip")),
                "fx.panel cancel" => Some(self.tr("panel.cancel_tip")),
                _ => None,
            };
            choice_button(ds, label, on, ink)
                .id((cmd, id.0 as usize))
                .when_some(tip, |b, t| {
                    b.tooltip(move |window, cx| Tooltip::new(t).build(window, cx))
                })
                .h(px(19.))
                .px(px(5.))
                .text_size(px(ds.caption()))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, window, cx| {
                        if cmd == "fx.panel.label" {
                            this.open_fx_form(target, cmd, window, cx);
                        } else if let Err(e) = this.execute_fx_at(target, cmd) {
                            this.status_message = e;
                        }
                        cx.stop_propagation();
                        cx.notify();
                    }),
                )
        };
        let row = || div().flex().flex_wrap().items_center().gap(px(3.));
        let title = format!(
            "{} / {}  ·  {}",
            d.index + 1,
            p.knobs.len(),
            self.panel_knob_label(id)?
        );
        let mut wing = device_wing(ds, SIDECHAIN_WING_W, ds.frame_border())
            .text_size(px(ds.caption()))
            .text_color(rgb(ds.text))
            .child(
                row()
                    .justify_between()
                    .child(self.tr("panel.title"))
                    .child(button(
                        "fx.panel reload",
                        self.tr("panel.reload"),
                        false,
                        ds.muted,
                    )),
            )
            .child(
                device_mode_row(ds)
                    .justify_between()
                    .child(button("fx.panel previous", "‹", false, ds.text))
                    .child(div().text_color(rgb(color)).child(title))
                    .child(button("fx.panel next", "›", false, ds.text)),
            )
            .child(
                row()
                    .child(button(
                        "fx.panel visible",
                        self.tr("panel.visible"),
                        !knob.hidden,
                        ds.accent,
                    ))
                    .child(button(
                        "fx.panel.label",
                        self.tr("panel.label"),
                        false,
                        ds.text,
                    ))
                    .child(button(
                        "fx.panel accent",
                        self.tr("panel.color"),
                        true,
                        color,
                    )),
            )
            .child(
                row()
                    .child(self.tr("panel.move"))
                    .child(button("fx.panel left", "←", false, ds.text))
                    .child(button("fx.panel right", "→", false, ds.text)),
            )
            .child(
                row()
                    .child(button("fx.panel meter", "GR", p.meter, ds.accent))
                    .child(button(
                        "fx.panel curve",
                        self.tr("panel.curve"),
                        p.curve,
                        ds.accent,
                    ))
                    .child(button(
                        "fx.panel pressure",
                        self.tr("panel.pressure"),
                        p.pressure.enabled,
                        ds.cyan,
                    )),
            );
        if let Some(warning) = &panels.warning {
            let tip = warning.clone();
            wing = wing.child(
                div()
                    .id(("panel-warning", id.0 as usize))
                    .text_color(rgb(ds.warning))
                    .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
                    .child(self.tr("panel.warning")),
            );
        }
        Some(
            wing.child(
                row()
                    .child(button(
                        "fx.panel factory",
                        self.tr("panel.factory"),
                        false,
                        ds.muted,
                    ))
                    .child(button(
                        "fx.panel cancel",
                        self.tr("panel.cancel"),
                        false,
                        ds.text,
                    ))
                    .child(button(
                        "fx.panel save",
                        self.tr("panel.save"),
                        true,
                        ds.accent,
                    )),
            ),
        )
    }

    pub(super) fn pressure_knob(
        &self,
        target: FxTarget,
        parameters: &BTreeMap<u32, f32>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = target.node.unwrap();
        let pressure = self.lua_components.panels.for_fx(id).pressure;
        let (fraction, matched) = pressure.position(
            *parameters.get(&0).unwrap_or(&-18.),
            *parameters.get(&1).unwrap_or(&2.),
        );
        let apply = move |app: &mut Self, value: f32, cx: &mut Context<Self>| {
            let [t, r] = pressure.values(value);
            if let Err(e) =
                app.edit_fx_pair(target.track, FxEdit::Parameter(id, 0, t), Some((id, 1, r)))
            {
                app.status_message = e;
            }
            cx.notify();
        };
        let set: FractionSet =
            Rc::new(cx.listener(move |this, v: &f32, _, cx| apply(this, *v, cx)));
        let reset: Reset = Rc::new(cx.listener(move |this, _, _, cx| apply(this, 0.5, cx)));
        fx_knob(
            &self.ds,
            FxKnobConfig {
                id: ElementId::from(("panel-pressure", id.0 as usize)),
                label: self.tr("panel.pressure").into(),
                value_text: if matched {
                    format!("{:.0}%", fraction * 100.)
                } else {
                    "—".into()
                },
                fraction,
                bipolar: false,
                color: self.ds.cyan,
                width: DEVICE_KNOB_W,
                diameter: DEVICE_KNOB_D,
                map_armed: false,
                mods: &[],
            },
            set,
            reset,
        )
        .into_any_element()
    }
}
