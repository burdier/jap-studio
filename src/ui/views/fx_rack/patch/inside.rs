use super::*;
use crate::ui::views::lua_component::{
    compressor::{choice, render_comp_curve},
    knobs::render_lua_control_knob,
    render_lua_component_choices_inline,
};
use elevate::{
    musical::fx::SidechainSource,
    primitives::compressor::Path,
    scripting::audio_components::patch::circuit::{CURVE, DET, ENV},
};

impl DawApp {
    pub(super) fn core_name(&self, port: u8) -> &'static str {
        match port {
            IN => self.tr("core.source"),
            DET => "Detector",
            ENV => "Env",
            CURVE => self.tr("core.curve"),
            _ => "VCA",
        }
    }

    fn key_source(&self, target: FxTarget, node: &FxNode, cx: &mut Context<Self>) -> Div {
        let ds = &self.ds;
        let mut inputs = vec![None, Some(SidechainSource::Drums)];
        if target.track != MASTER_TRACK_ID {
            inputs.extend(
                self.tracks
                    .iter()
                    .filter(|t| t.id != target.track && t.id != MASTER_TRACK_ID)
                    .map(|t| Some(SidechainSource::Track(t.id))),
            );
        }
        let i = inputs
            .iter()
            .position(|s| *s == node.sidechain)
            .unwrap_or(0);
        let id = node.id;
        let label = if node.sidechain.is_none() {
            self.tr("core.self").to_owned()
        } else {
            self.sidechain_source_label(node.sidechain)
        };
        let arrow = |back: bool| {
            let next = inputs[(i + if back { inputs.len() - 1 } else { 1 }) % inputs.len()];
            choice_button(ds, if back { "‹" } else { "›" }, false, ds.cyan)
                .id((if back { "key-prev" } else { "key-next" }, id.0 as usize))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        if let Err(e) = this.edit_fx(target.track, FxEdit::Sidechain(id, next)) {
                            this.status_message = e;
                        }
                        cx.stop_propagation();
                        cx.notify();
                    }),
                )
        };
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(div().text_color(rgb(ds.muted)).child("Sidechain · Post FX"))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(arrow(true))
                    .child(div().w(px(132.)).truncate().child(label))
                    .child(arrow(false)),
            )
    }

    pub(super) fn core_inspector(
        &self,
        target: FxTarget,
        node: &FxNode,
        d: &Draft,
        cx: &mut Context<Self>,
    ) -> Div {
        let ds = &self.ds;
        let id = node.id;
        let desc = self.lua_components.instances[&id].descriptor();
        let mut row = div().flex().items_center().gap(px(6.));
        let FxKind::Effect { parameters, .. } = &node.kind else {
            return row;
        };
        let controls: &[u32] = match d.selected {
            IN => {
                row = row.child(self.key_source(target, node, cx));
                &[8, 9, 14, 15]
            }
            DET => &[7, 16],
            ENV if d.patch.circuit.route() == Some(Path::Instant) => {
                return row.child(self.tr("core.bypass"));
            }
            ENV => &[2, 11, 3, 13],
            CURVE => {
                row = row.child(div().w(px(208.)).child(render_comp_curve(
                    ds,
                    target.track,
                    id,
                    parameters,
                    true,
                    cx,
                )));
                &[0, 1, 4, 12]
            }
            _ => &[5, 6, 18, 17, 10],
        };
        for key in controls {
            let Some(c) = desc.controls.iter().find(|c| c.id == *key) else {
                continue;
            };
            let v = parameters.get(key).copied().unwrap_or(c.default);
            if !c.choices.is_empty() {
                row = row.child(render_lua_component_choices_inline(
                    ds,
                    target.track,
                    id,
                    &choice(c, parameters),
                    v,
                    false,
                    cx,
                ));
            } else {
                row = row.child(render_lua_control_knob(
                    self,
                    ds,
                    target.track,
                    id,
                    &desc.id,
                    c,
                    v,
                    78.,
                    cx,
                ));
            }
        }
        row = row.child(badge_tag(ds, self.tr("dsp.live"), ds.cyan));
        if d.selected == DET {
            if parameters.get(&7).copied().unwrap_or(0.).round() == 0. {
                return row.child(div().text_color(rgb(ds.muted)).child(self.tr("core.peak")));
            }
            let c = &d.patch.circuit;
            row =
                row.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(self.tr("core.window"))
                        .child(div().flex().gap(px(3.)).children([0, 3, 5, 10, 25, 50].map(
                            |ms| {
                                choice_button(
                                    ds,
                                    if ms == 0 {
                                        "Auto".to_owned()
                                    } else {
                                        ms.to_string()
                                    },
                                    c.window_ms == ms as f32,
                                    ds.accent,
                                )
                                .id(("core-window", id.0 as usize * 64 + ms as usize))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _, _, cx| {
                                        if let Err(e) = this
                                            .execute_fx_at(target, &format!("fx.dsp window {ms}"))
                                        {
                                            this.status_message = e;
                                        }
                                        cx.stop_propagation();
                                        cx.notify();
                                    }),
                                )
                            },
                        ))),
                );
        }
        row
    }
}
