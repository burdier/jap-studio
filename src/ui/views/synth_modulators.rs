//! Vital-style modulation rack: drag/arm source handles, LFOs, macros, and active routes.
use super::synth_control::VoiceControl;

use crate::ui::{
    DawApp,
    synth_mods::{
        SynthCanvasDrag, SynthModDrag, mod_source_color, mod_source_short, source_route_count,
    },
};
use elevate::devices::synth::{ModSource, ModTarget, param};
use gpui::{
    Context, Div, FontWeight, IntoElement, MouseButton, MouseDownEvent,
    component::tooltip::Tooltip, div, prelude::*, px, rgb, rgba,
};

impl DawApp {
    pub(super) fn render_vital_mod_rack(&self, active_notes: usize, cx: &mut Context<Self>) -> Div {
        div()
            .w(px(372.))
            .min_w(px(330.))
            .flex_shrink_0()
            .flex()
            .flex_col()
            .gap_2()
            .child(self.render_vital_envelopes_card(active_notes, cx))
            .child(self.render_vital_lfos_card(cx))
            .child(self.render_vital_sources_macros_card(cx))
    }

    pub(super) fn render_mod_source_handle(
        &self,
        id: &'static str,
        source: ModSource,
        text: &str,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let ds = &self.ds;
        let matrix = &self.synth.params.voice.matrix;
        let routes = source_route_count(matrix, source);
        let color = mod_source_color(source, ds);
        let armed = self.synth_ui.armed_mod_source == Some(source);
        let label_text = if routes > 0 {
            format!("⋮⋮ {text} ({routes})")
        } else {
            format!("⋮⋮ {text}")
        };
        let drag_item = SynthModDrag {
            source,
            label: mod_source_short(source),
            color,
            bg: ds.panel_dark,
        };
        div()
            .id(id)
            .px(px(6.))
            .py(px(2.))
            .rounded(px(3.))
            .bg(if armed {
                rgba((color << 8) | 0x42)
            } else if routes > 0 {
                rgba((color << 8) | 0x1e)
            } else {
                rgb(ds.bg)
            })
            .border_1()
            .border_color(if armed {
                rgb(color)
            } else if routes > 0 {
                rgba((color << 8) | 0x88)
            } else {
                rgb(ds.border)
            })
            .hover(|s| s.bg(rgba((color << 8) | 0x2c)).border_color(rgb(color)))
            .text_size(px(9.5))
            .font_weight(FontWeight::BOLD)
            .text_color(rgb(if armed || routes > 0 { color } else { ds.text }))
            .cursor(gpui::CursorStyle::OpenHand)
            .tooltip(move |window, cx| {
                Tooltip::new("Drag onto a control to modulate, or click to arm target selection")
                    .build(window, cx)
            })
            .child(label_text)
            .on_drag(drag_item, |drag, _, _, cx| cx.new(|_| drag.clone()))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| {
                    if this.synth_ui.armed_mod_source == Some(source) {
                        this.synth_ui.armed_mod_source = None;
                        this.status_message = "Mod mapping cancelled".into();
                    } else {
                        this.synth_ui.armed_mod_source = Some(source);
                        this.synth_ui.knob_mod_menu = None;
                        this.status_message = format!(
                            "Mapping {} → click any highlighted control (Shift: keep armed · Esc: cancel)",
                            source.label()
                        );
                    }
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
    }

    fn render_vital_sources_macros_card(&self, cx: &mut Context<Self>) -> Div {
        let ds = &self.ds;
        let matrix = &self.synth.params.voice.matrix;
        let active_routes: Vec<(usize, _)> = matrix
            .iter()
            .copied()
            .enumerate()
            .filter(|(_, s)| {
                s.source != ModSource::None && s.target != ModTarget::None && s.amount.abs() > 0.005
            })
            .collect();

        div()
            .flex()
            .flex_col()
            .gap_2()
            .p(px(9.))
            .rounded(px(ds.radius_md))
            .bg(rgb(ds.panel_dark))
            .border_1()
            .border_color(rgb(ds.frame_border()))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(9.5))
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(ds.accent))
                            .child("MODIFIERS & MACROS"),
                    )
                    .child(
                        div()
                            .text_size(px(8.5))
                            .text_color(rgb(ds.muted))
                            .child("Drag onto a control · Right-click to map"),
                    ),
            )
            .child(
                div().flex().flex_wrap().gap(px(4.)).children(
                    [
                        (ModSource::Velocity, "VEL", "src-vel"),
                        (ModSource::Keytrack, "KEY", "src-key"),
                        (ModSource::ModWheel, "MOD", "src-mod"),
                        (ModSource::Random, "RND", "src-rnd"),
                        (ModSource::Tone, "TON", "src-ton"),
                        (ModSource::Shape, "SHP", "src-shp"),
                        (ModSource::Body, "BDY", "src-bdy"),
                        (ModSource::Motion, "MOT", "src-mot"),
                        (ModSource::Distance, "DST", "src-dst"),
                    ]
                    .into_iter()
                    .map(|(src, short, id)| self.render_mod_source_handle(id, src, short, cx)),
                ),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .justify_between()
                    .gap_1()
                    .child(self.render_voice_control(
                        VoiceControl::macro_dial(param::BODY, "Body", 0.55, ds.accent),
                        cx,
                    ))
                    .child(self.render_voice_control(
                        VoiceControl::macro_dial(param::MOTION, "Motion", 0.30, ds.cyan),
                        cx,
                    ))
                    .child(self.render_voice_control(
                        VoiceControl::macro_dial(param::TOUCH, "Touch", 0.55, 0xa78bfa),
                        cx,
                    ))
                    .child(self.render_voice_control(
                        VoiceControl::macro_dial(param::DISTANCE, "Space", 0.25, ds.cyan),
                        cx,
                    )),
            )
            .when(!active_routes.is_empty(), |card| {
                card.child(
                    div()
                        .pt_1()
                        .border_t_1()
                        .border_color(rgb(ds.border))
                        .flex()
                        .flex_wrap()
                        .gap(px(4.))
                        .children(active_routes.into_iter().take(6).map(|(slot, s)| {
                            let c = mod_source_color(s.source, ds);
                            div()
                                .id(("vital-quick-mod", slot))
                                .px(px(5.))
                                .py(px(1.))
                                .rounded(px(3.))
                                .bg(rgba((c << 8) | 0x1a))
                                .border_1()
                                .border_color(rgba((c << 8) | 0x66))
                                .text_size(px(8.5))
                                .text_color(rgb(c))
                                .cursor(gpui::CursorStyle::ResizeUpDown)
                                .tooltip(|window, cx| {
                                    Tooltip::new("Drag up/down: adjust depth · Right-click: remove")
                                        .build(window, cx)
                                })
                                .child(format!(
                                    "{}→{} {:+.0}%",
                                    mod_source_short(s.source),
                                    s.target.label(),
                                    s.amount * 100.0
                                ))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                                        this.synth_ui.canvas_drag =
                                            Some(SynthCanvasDrag::ModDepth {
                                                slot,
                                                origin_y: e.position.y,
                                                start_amount: this.synth.params.voice.matrix[slot]
                                                    .amount,
                                            });
                                        cx.stop_propagation();
                                        cx.notify();
                                    }),
                                )
                                .on_mouse_down(
                                    MouseButton::Right,
                                    cx.listener(move |this, _, _, cx| {
                                        this.clear_matrix_slot(slot);
                                        cx.stop_propagation();
                                        cx.notify();
                                    }),
                                )
                        })),
                )
            })
    }
}
