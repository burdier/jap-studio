//! Popover de dos columnas (Componente → Parámetro) estilo Ableton Live para automatización.
use crate::ui::{
    DawApp,
    automation_picker::{AutomationComponentId, PickerParamStatus},
};
use elevate::musical::track_automation::AutomationParam;
use gpui::{
    Context, Div, FontWeight, MouseButton, Window, component::input::Input, div, prelude::*, px,
    rgb, rgba,
};

const PICKER_WIDTH: f32 = 476.0;
const PICKER_HEIGHT: f32 = 344.0;
const LEFT_COL_WIDTH: f32 = 178.0;
const MAX_RENDERED_PARAMS: usize = 160;

impl DawApp {
    pub(in crate::ui) fn render_automation_picker(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let picker = self.automation_picker.as_ref()?;
        let ds = &self.ds;
        let track_index = picker.track_index;
        let track_id = picker.track_id;
        let track_name = self
            .tracks
            .get(track_index)
            .map(|t| t.name.to_string())
            .unwrap_or_else(|| "Pista".into());
        let active_param = self.timeline.active_automation_param(track_id);
        let selected_comp = picker.selected_component.clone();
        let components = self.automation_components_for_track(track_index);
        let (all_params, status) =
            self.automation_params_for_component(track_index, &selected_comp);

        let query = picker.filter_input.read(cx).value().trim().to_lowercase();
        let filtered: Vec<_> = all_params
            .into_iter()
            .filter(|entry| {
                if query.is_empty() {
                    return true;
                }
                entry.name.to_lowercase().contains(&query)
                    || entry
                        .group
                        .as_deref()
                        .is_some_and(|g| g.to_lowercase().contains(&query))
            })
            .collect();
        let total_matches = filtered.len();

        let vp = window.viewport_size();
        let left = f32::from(picker.position.x)
            .clamp(8.0, (f32::from(vp.width) - PICKER_WIDTH - 10.0).max(8.0));
        let top = (f32::from(picker.position.y) + 6.0)
            .clamp(8.0, (f32::from(vp.height) - PICKER_HEIGHT - 10.0).max(8.0));

        let badge_color = |badge: &str| -> u32 {
            match badge {
                "VST3" | "VST3 FX" => 0xa78bfa,
                "Hay FX" => ds.accent,
                "Nativo" => ds.cyan,
                _ => ds.warning,
            }
        };

        let left_col = div()
            .id("auto-picker-components")
            .w(px(LEFT_COL_WIDTH))
            .h_full()
            .flex_shrink_0()
            .flex()
            .flex_col()
            .border_r_1()
            .border_color(rgb(ds.border))
            .bg(rgba((ds.panel_dark << 8) | 0xee))
            .child(
                div()
                    .px(px(9.0))
                    .py(px(5.0))
                    .border_b_1()
                    .border_color(rgba((ds.border << 8) | 0x88))
                    .text_size(px(9.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(ds.muted))
                    .child("COMPONENTE"),
            )
            .child(
                div()
                    .id("auto-picker-comp-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .p(px(4.0))
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .children(components.into_iter().enumerate().map(|(idx, comp)| {
                        let is_selected = comp.id == selected_comp;
                        let comp_id = comp.id.clone();
                        let bcol = badge_color(comp.badge);
                        div()
                            .id(("auto-picker-comp", idx))
                            .w_full()
                            .px(px(7.0))
                            .py(px(5.0))
                            .rounded(px(ds.radius_sm))
                            .cursor_pointer()
                            .bg(if is_selected {
                                rgba((bcol << 8) | 0x2a)
                            } else {
                                rgba(0x00000000)
                            })
                            .border_1()
                            .border_color(if is_selected {
                                rgba((bcol << 8) | 0x99)
                            } else {
                                rgba(0x00000000)
                            })
                            .hover(|el| el.bg(rgba((bcol << 8) | 0x1c)))
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, window, cx| {
                                    this.select_automation_picker_component(
                                        comp_id.clone(),
                                        window,
                                        cx,
                                    );
                                    cx.stop_propagation();
                                }),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap(px(4.0))
                                    .child(
                                        div()
                                            .min_w_0()
                                            .truncate()
                                            .text_size(px(10.5))
                                            .font_weight(if is_selected {
                                                FontWeight::SEMIBOLD
                                            } else {
                                                FontWeight::NORMAL
                                            })
                                            .text_color(rgb(if is_selected {
                                                ds.text
                                            } else {
                                                ds.muted
                                            }))
                                            .child(comp.name),
                                    )
                                    .when(comp.active_lanes > 0, |row| {
                                        row.child(
                                            div()
                                                .flex_shrink_0()
                                                .px(px(4.0))
                                                .rounded(px(8.0))
                                                .bg(rgba((bcol << 8) | 0x33))
                                                .text_size(px(8.5))
                                                .text_color(rgb(bcol))
                                                .child(format!("● {}", comp.active_lanes)),
                                        )
                                    }),
                            )
                            .child(
                                div()
                                    .text_size(px(8.5))
                                    .text_color(rgb(bcol))
                                    .child(comp.badge),
                            )
                    })),
            );

        let right_col = div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .child(
                div()
                    .px(px(8.0))
                    .py(px(5.0))
                    .border_b_1()
                    .border_color(rgba((ds.border << 8) | 0x88))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(6.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(
                                Input::new(&picker.filter_input)
                                    .w_full()
                                    .aria_label("Buscar parámetro de automatización"),
                            ),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .text_size(px(9.0))
                            .font_family("monospace")
                            .text_color(rgb(ds.muted))
                            .child(format!("{total_matches}")),
                    ),
            )
            .child(
                div()
                    .id("auto-picker-param-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .p(px(4.0))
                    .flex()
                    .flex_col()
                    .gap(px(1.5))
                    .when(status == PickerParamStatus::LoadingVst, |list| {
                        list.child(
                            div()
                                .px(px(8.0))
                                .py(px(10.0))
                                .text_size(px(10.0))
                                .text_color(rgb(ds.cyan))
                                .child("Cargando parámetros del plugin VST3…"),
                        )
                    })
                    .when(
                        status == PickerParamStatus::VstUnavailable && filtered.is_empty(),
                        |list| {
                            list.child(
                                div()
                                    .px(px(8.0))
                                    .py(px(10.0))
                                    .text_size(px(10.0))
                                    .text_color(rgb(ds.muted))
                                    .child("Este plugin VST3 no expone lista de parámetros. Mueve una perilla en su ventana para automatizarla."),
                            )
                        },
                    )
                    .when(
                        status == PickerParamStatus::Ready && filtered.is_empty(),
                        |list| {
                            list.child(
                                div()
                                    .px(px(8.0))
                                    .py(px(12.0))
                                    .text_size(px(10.0))
                                    .text_color(rgb(ds.muted))
                                    .child(if query.is_empty() {
                                        "Sin parámetros automatizables en este componente"
                                    } else {
                                        "Ningún parámetro coincide con la búsqueda"
                                    }),
                            )
                        },
                    )
                    .children(
                        filtered
                            .into_iter()
                            .take(MAX_RENDERED_PARAMS)
                            .enumerate()
                            .map(|(idx, entry)| {
                                let param = entry.param;
                                let is_active = param == active_param;
                                let p_color = match param {
                                    AutomationParam::Volume => ds.warning,
                                    AutomationParam::Pan => ds.cyan,
                                    AutomationParam::Send(_) => ds.success,
                                    AutomationParam::FxParam { .. } => ds.accent,
                                    AutomationParam::InstrumentParam(_) => 0xa78bfa,
                                };
                                div()
                                    .id(("auto-picker-param", idx))
                                    .w_full()
                                    .px(px(7.0))
                                    .py(px(4.0))
                                    .rounded(px(ds.radius_sm))
                                    .cursor_pointer()
                                    .bg(if is_active {
                                        rgba((p_color << 8) | 0x2c)
                                    } else {
                                        rgba(0x00000000)
                                    })
                                    .border_1()
                                    .border_color(if is_active {
                                        rgba((p_color << 8) | 0x99)
                                    } else {
                                        rgba(0x00000000)
                                    })
                                    .hover(|el| el.bg(rgba((p_color << 8) | 0x1e)))
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap(px(6.0))
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, _, window, cx| {
                                            this.choose_automation_picker_param(
                                                track_id, param, window, cx,
                                            );
                                            cx.stop_propagation();
                                        }),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .flex()
                                            .items_center()
                                            .gap(px(5.0))
                                            .child(
                                                div()
                                                    .w(px(8.0))
                                                    .flex_shrink_0()
                                                    .text_size(px(9.0))
                                                    .text_color(rgb(p_color))
                                                    .child(if entry.has_points {
                                                        "●"
                                                    } else if entry.is_last_touched {
                                                        "★"
                                                    } else if is_active {
                                                        "▸"
                                                    } else {
                                                        ""
                                                    }),
                                            )
                                            .child(
                                                div()
                                                    .min_w_0()
                                                    .truncate()
                                                    .text_size(px(10.5))
                                                    .font_weight(if is_active || entry.has_points {
                                                        FontWeight::SEMIBOLD
                                                    } else {
                                                        FontWeight::NORMAL
                                                    })
                                                    .text_color(rgb(if is_active {
                                                        ds.text
                                                    } else {
                                                        ds.text
                                                    }))
                                                    .child(entry.name),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .flex_shrink_0()
                                            .flex()
                                            .items_center()
                                            .gap(px(4.0))
                                            .when_some(entry.group, |row, grp| {
                                                row.child(
                                                    div()
                                                        .text_size(px(8.5))
                                                        .text_color(rgb(if entry.is_last_touched {
                                                            ds.warning
                                                        } else {
                                                            ds.muted
                                                        }))
                                                        .child(grp),
                                                )
                                            })
                                            .when(!entry.units.is_empty(), |row| {
                                                row.child(
                                                    div()
                                                        .text_size(px(8.5))
                                                        .font_family("monospace")
                                                        .text_color(rgb(ds.muted))
                                                        .child(entry.units),
                                                )
                                            })
                                            .when(entry.has_points, |row| {
                                                row.child(
                                                    div()
                                                        .id(("auto-picker-clear", idx))
                                                        .px(px(4.0))
                                                        .py(px(0.5))
                                                        .rounded(px(3.0))
                                                        .bg(rgba((ds.danger << 8) | 0x26))
                                                        .hover(|b| {
                                                            b.bg(rgba((ds.danger << 8) | 0x55))
                                                        })
                                                        .text_size(px(8.5))
                                                        .text_color(rgb(ds.danger))
                                                        .cursor_pointer()
                                                        .child("✕")
                                                        .on_mouse_down(
                                                            MouseButton::Left,
                                                            cx.listener(move |this, _, _, cx| {
                                                                this.clear_automation_lane_for_track(
                                                                    track_id, param,
                                                                );
                                                                cx.stop_propagation();
                                                                cx.notify();
                                                            }),
                                                        ),
                                                )
                                            }),
                                    )
                            }),
                    )
                    .when(total_matches > MAX_RENDERED_PARAMS, |list| {
                        list.child(
                            div()
                                .px(px(8.0))
                                .py(px(5.0))
                                .text_size(px(9.0))
                                .text_color(rgb(ds.muted))
                                .child(format!(
                                    "Mostrando {MAX_RENDERED_PARAMS} de {total_matches} · escribe arriba para filtrar"
                                )),
                        )
                    }),
            );

        let is_vst_selected = matches!(selected_comp, AutomationComponentId::Instrument(id) if self.is_vst_id(id))
            || matches!(selected_comp, AutomationComponentId::Fx(fx) if self.vst_effects.instances.contains_key(&fx));

        let card = div()
            .w(px(PICKER_WIDTH))
            .h(px(PICKER_HEIGHT))
            .rounded(px(ds.radius_lg))
            .bg(rgb(ds.panel))
            .border_1()
            .border_color(rgb(ds.border))
            .shadow_lg()
            .overflow_hidden()
            .flex()
            .flex_col()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .px(px(10.0))
                    .py(px(6.0))
                    .bg(rgb(ds.panel_dark))
                    .border_b_1()
                    .border_color(rgb(ds.border))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .child(
                        div()
                            .min_w_0()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(rgb(ds.accent))
                                    .child("⚡ Automatización"),
                            )
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(px(10.5))
                                    .text_color(rgb(ds.muted))
                                    .child(format!("· {track_name}")),
                            ),
                    )
                    .child(
                        div()
                            .id("auto-picker-close")
                            .px(px(5.0))
                            .py(px(1.0))
                            .rounded(px(3.0))
                            .cursor_pointer()
                            .hover(|b| b.bg(rgba((ds.text << 8) | 0x16)))
                            .text_size(px(11.0))
                            .text_color(rgb(ds.muted))
                            .child("×")
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _, window, cx| {
                                    this.close_automation_picker(window, cx);
                                    cx.stop_propagation();
                                }),
                            ),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .child(left_col)
                    .child(right_col),
            )
            .child(
                div()
                    .px(px(10.0))
                    .py(px(4.0))
                    .bg(rgb(ds.panel_dark))
                    .border_t_1()
                    .border_color(rgb(ds.border))
                    .flex()
                    .items_center()
                    .justify_between()
                    .text_size(px(9.0))
                    .text_color(rgb(ds.muted))
                    .child(if is_vst_selected {
                        "VST3 · También puedes mover una perilla en el plugin (★)"
                    } else {
                        "Mezclador · VST3 · Hay FX · Instrumentos nativos"
                    })
                    .child("Esc cerrar"),
            );

        Some(
            div()
                .absolute()
                .inset_0()
                .occlude()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, window, cx| {
                        this.close_automation_picker(window, cx);
                        cx.stop_propagation();
                    }),
                )
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(|this, _, window, cx| {
                        this.close_automation_picker(window, cx);
                        cx.stop_propagation();
                    }),
                )
                .on_scroll(|_, _, cx| cx.stop_propagation())
                .child(div().absolute().left(px(left)).top(px(top)).child(card)),
        )
    }
}
