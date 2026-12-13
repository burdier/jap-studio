//! Tool health badges, inline `+ New Prefix` creator, Wine/Proton runner selector,
//! and 1-click prefix utilities (`winecfg`, VST3 folder, `winetricks`) for the Wine installer.
use crate::audio::vst3::installer::WINETRICKS_VERBS;
use crate::ui::{
    DawApp,
    components::button::{badge_tag, choice_button, choice_control, recessed_well},
    i18n::{Language, tr},
    wine_installer::WineInstallerState,
};
use gpui::{AnyElement, Context, FontWeight, IntoElement, MouseButton, div, prelude::*, px, rgb};

impl DawApp {
    pub(super) fn render_wine_tool_badges(&self, state: &WineInstallerState) -> AnyElement {
        let ds = &self.ds;
        let status = &state.tool_status;
        let wine_lbl = status
            .wine
            .as_deref()
            .unwrap_or("wine: missing")
            .to_string();
        let yab_lbl = status
            .yabridge
            .as_deref()
            .unwrap_or("yabridgectl: missing")
            .to_string();
        let tricks_lbl = if status.winetricks.is_some() {
            "winetricks ✓".to_string()
        } else {
            "winetricks: off".to_string()
        };

        div()
            .flex()
            .items_center()
            .flex_wrap()
            .gap(px(5.0))
            .child(badge_tag(
                ds,
                wine_lbl,
                if status.wine.is_some() {
                    ds.success
                } else {
                    ds.danger
                },
            ))
            .child(badge_tag(
                ds,
                yab_lbl,
                if status.yabridge.is_some() {
                    ds.cyan
                } else {
                    ds.warning
                },
            ))
            .child(badge_tag(
                ds,
                tricks_lbl,
                if status.winetricks.is_some() {
                    ds.accent
                } else {
                    ds.muted
                },
            ))
            .into_any_element()
    }

    pub(super) fn render_wine_new_prefix_bar(
        &self,
        state: &WineInstallerState,
        lang: Language,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if !state.new_prefix_open {
            return None;
        }
        let ds = &self.ds;
        let typed = if state.new_prefix_name.is_empty() {
            tr(lang, "wine.new_prefix_placeholder").to_string()
        } else {
            format!("{}▏", state.new_prefix_name)
        };
        let is_empty = state.new_prefix_name.is_empty();

        Some(
            recessed_well(ds)
                .px_3()
                .py_2()
                .border_color(rgb(ds.accent))
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .font_family("monospace")
                        .text_xs()
                        .text_color(rgb(if is_empty { ds.muted } else { ds.text }))
                        .truncate()
                        .child(typed),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(4.0))
                        .child(
                            choice_control(ds, true, ds.success)
                                .id("wine-create-prefix-confirm")
                                .h(px(22.0))
                                .px(px(8.0))
                                .text_size(px(10.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(tr(lang, "wine.create_prefix_go"))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, _, cx| {
                                        this.create_new_wine_prefix(cx);
                                        cx.stop_propagation();
                                    }),
                                ),
                        )
                        .child(
                            choice_control(ds, false, ds.muted)
                                .id("wine-create-prefix-cancel")
                                .h(px(22.0))
                                .px(px(6.0))
                                .text_size(px(10.0))
                                .child("×")
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, _, cx| {
                                        if let Some(state) = this.wine_installer.as_mut() {
                                            state.new_prefix_open = false;
                                            state.new_prefix_name.clear();
                                        }
                                        cx.stop_propagation();
                                        cx.notify();
                                    }),
                                ),
                        ),
                )
                .into_any_element(),
        )
    }

    pub(super) fn render_wine_tools_section(
        &self,
        state: &WineInstallerState,
        busy: bool,
        lang: Language,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let ds = &self.ds;
        let has_prefix = state.selected_prefix.is_some();

        // 1. Runner selector row (System Wine / Wine Staging / Proton / Bottles)
        let mut runner_row = div()
            .flex()
            .items_center()
            .flex_wrap()
            .gap(px(4.0))
            .child(
                div()
                    .text_size(px(9.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(ds.muted))
                    .mr(px(2.0))
                    .child(tr(lang, "wine.runner_label")),
            )
            .child(
                choice_button(
                    ds,
                    tr(lang, "wine.runner_default"),
                    state.selected_runner.is_none(),
                    ds.cyan,
                )
                .id("wine-runner-default")
                .when(!busy, |el| {
                    el.on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            if let Some(state) = this.wine_installer.as_mut() {
                                state.selected_runner = None;
                            }
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    )
                }),
            );

        for (idx, runner) in state.runners.iter().enumerate() {
            let active = state.selected_runner.as_ref() == Some(&runner.binary);
            let bin = runner.binary.clone();
            runner_row = runner_row.child(
                choice_button(ds, runner.name.clone(), active, ds.cyan)
                    .id(("wine-runner", idx))
                    .when(!busy, |el| {
                        el.on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                if let Some(state) = this.wine_installer.as_mut() {
                                    state.selected_runner = Some(bin.clone());
                                }
                                cx.stop_propagation();
                                cx.notify();
                            }),
                        )
                    }),
            );
        }

        // 2. Prefix utilities (winecfg, Open VST3 folder, Winetricks quick verbs)
        let mut util_row = div()
            .flex()
            .items_center()
            .flex_wrap()
            .gap(px(4.0))
            .child(
                div()
                    .text_size(px(9.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(ds.muted))
                    .mr(px(2.0))
                    .child(tr(lang, "wine.tools_label")),
            )
            .child(
                choice_control(ds, has_prefix && !busy, ds.accent)
                    .id("wine-tool-winecfg")
                    .h(px(22.0))
                    .px(px(7.0))
                    .text_size(px(9.5))
                    .child("winecfg")
                    .when(has_prefix && !busy, |el| {
                        el.on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                this.run_winecfg_for_prefix(cx);
                                cx.stop_propagation();
                            }),
                        )
                    }),
            )
            .child(
                choice_control(ds, has_prefix && !busy, ds.cyan)
                    .id("wine-tool-open-vst3")
                    .h(px(22.0))
                    .px(px(7.0))
                    .text_size(px(9.5))
                    .child(tr(lang, "wine.open_vst3_dir"))
                    .when(has_prefix && !busy, |el| {
                        el.on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                this.open_wine_vst3_folder(cx);
                                cx.stop_propagation();
                            }),
                        )
                    }),
            );

        for (idx, (verb, label)) in WINETRICKS_VERBS.into_iter().enumerate() {
            util_row = util_row.child(
                choice_control(ds, false, ds.orange)
                    .id(("wine-tricks", idx))
                    .h(px(22.0))
                    .px(px(7.0))
                    .text_size(px(9.5))
                    .child(format!("+ {label}"))
                    .when(has_prefix && !busy, |el| {
                        el.on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                this.run_winetricks_verb(verb, cx);
                                cx.stop_propagation();
                            }),
                        )
                    }),
            );
        }

        util_row = util_row.child(
            choice_control(ds, false, ds.success)
                .id("wine-install-webview2")
                .h(px(22.0))
                .px(px(7.0))
                .text_size(px(9.5))
                .child("+ WebView2")
                .when(has_prefix && !busy, |el| {
                    el.on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.run_webview2_install(cx);
                            cx.stop_propagation();
                        }),
                    )
                }),
        );

        recessed_well(ds)
            .px_3()
            .py_2()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .child(runner_row)
            .child(util_row)
            .into_any_element()
    }
}
