//! Floating modal overlay for installing Windows VST plugins into Linux Wine/Proton prefixes.
use crate::audio::vst3::installer::prefixes::{PrefixSource, WinePrefix};
use crate::ui::{
    DawApp,
    components::{
        button::{badge_tag, chip_option, led_dot, machined_fill, recessed_fill, recessed_well},
        modal::{ModalClose, modal_backdrop},
    },
    i18n::{Language, active_language, tr},
};
use gpui::{
    Context, FontWeight, IntoElement, MouseButton, Pixels, Size,
    base::FocusTrapElement,
    component::{
        Sizable,
        button::{Button, ButtonVariants},
    },
    div,
    prelude::*,
    px, rgb, rgba,
};
use std::{path::Path, rc::Rc};

impl DawApp {
    pub(in crate::ui) fn render_wine_installer(
        &self,
        viewport: Size<Pixels>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let state = self.wine_installer.as_ref().expect("open wine installer");
        let ds = &self.ds;
        let lang = active_language();
        let busy = state.is_busy();
        let selected_canon = state
            .selected_prefix
            .as_ref()
            .and_then(|p| p.canonicalize().ok());

        let close: ModalClose = Rc::new(cx.listener(|this, _, window, cx| {
            this.close_wine_installer(window, cx);
            cx.stop_propagation();
        }));

        let prefix_list = self.render_wine_prefix_list(
            &state.prefixes,
            state.selected_prefix.as_deref(),
            selected_canon.as_deref(),
            &state.scroll,
            busy,
            lang,
            cx,
        );

        let installer_row = self.render_wine_installer_picker(
            state.installer_path.as_deref(),
            state.auto_sync,
            busy,
            lang,
            cx,
        );

        let feedback = self.render_wine_feedback(state, lang);

        let launch_label = if state.installer_path.is_some() {
            tr(lang, "wine.launch")
        } else {
            tr(lang, "wine.pick_and_launch")
        };

        let card = div()
            .w((viewport.width - px(32.0)).min(px(700.0)))
            .max_h((viewport.height - px(32.0)).min(px(640.0)))
            .flex()
            .flex_col()
            .overflow_hidden()
            .bg(rgb(ds.panel_dark))
            .border_1()
            .border_color(rgb(ds.border))
            .rounded(px(ds.radius_lg))
            .child(
                div()
                    .flex_shrink_0()
                    .px_4()
                    .py_3()
                    .border_b_1()
                    .border_color(rgb(ds.border))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        div()
                                            .text_base()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(rgb(ds.text))
                                            .child(tr(lang, "wine.title")),
                                    )
                                    .child(badge_tag(ds, "Linux · Wine / Proton", ds.cyan)),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(ds.muted))
                                    .child(tr(lang, "wine.subtitle")),
                            ),
                    )
                    .when(!busy, |row| {
                        row.child(
                            Button::new("wine-close")
                                .small()
                                .label(tr(lang, "wine.close"))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.close_wine_installer(window, cx);
                                })),
                        )
                    }),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .p_4()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .overflow_hidden()
                    .child(prefix_list)
                    .child(installer_row)
                    .when_some(feedback, |body, banner| body.child(banner)),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .px_4()
                    .py_3()
                    .border_t_1()
                    .border_color(rgb(ds.border))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(ds.muted))
                            .child(tr(lang, "wine.hint")),
                    )
                    .child(div().flex().items_center().gap_2().when(!busy, |actions| {
                        actions
                            .child(
                                Button::new("wine-sync-yabridge")
                                    .small()
                                    .label(tr(lang, "wine.sync_yabridge"))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.run_wine_yabridge_sync(cx);
                                    })),
                            )
                            .when(cfg!(target_os = "linux"), |row| {
                                row.child(
                                    Button::new("wine-launch-installer")
                                        .primary()
                                        .small()
                                        .label(launch_label)
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.launch_wine_installer(cx);
                                        })),
                                )
                            })
                    })),
            )
            .focus_trap("wine-installer-focus", &state.focus);

        modal_backdrop(0x05070bd9, close, card)
    }

    #[allow(clippy::too_many_arguments)]
    fn render_wine_prefix_list(
        &self,
        prefixes: &[WinePrefix],
        selected_prefix: Option<&Path>,
        selected_canon: Option<&Path>,
        scroll: &gpui::ScrollHandle,
        busy: bool,
        lang: Language,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let ds = &self.ds;
        let header = div()
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .child(
                div()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(ds.text))
                    .child(format!(
                        "{} ({})",
                        tr(lang, "wine.prefix_section"),
                        prefixes.len()
                    )),
            )
            .when(!busy, |row| {
                row.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .child(
                            chip_option(ds, tr(lang, "wine.refresh"), false, ds.muted)
                                .id("wine-refresh-prefixes")
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, _, cx| {
                                        this.refresh_wine_prefixes(cx);
                                        cx.stop_propagation();
                                    }),
                                ),
                        )
                        .child(
                            chip_option(ds, tr(lang, "wine.browse_prefix"), true, ds.cyan)
                                .id("wine-browse-prefix")
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, _, cx| {
                                        this.pick_custom_wine_prefix(cx);
                                        cx.stop_propagation();
                                    }),
                                ),
                        ),
                )
            });

        let rows = if prefixes.is_empty() {
            recessed_well(ds)
                .p_3()
                .text_xs()
                .text_color(rgb(ds.muted))
                .child(tr(lang, "wine.no_prefixes"))
                .into_any_element()
        } else {
            let mut cards = Vec::with_capacity(prefixes.len());
            for (index, entry) in prefixes.iter().enumerate() {
                let selected = selected_prefix == Some(entry.path.as_path())
                    || (selected_canon.is_some()
                        && entry.path.canonicalize().ok().as_deref() == selected_canon);
                cards.push(self.render_wine_prefix_row(index, entry, selected, busy, lang, cx));
            }
            div()
                .id("wine-prefix-scroll")
                .min_h(px(140.0))
                .max_h(px(230.0))
                .overflow_y_scroll()
                .track_scroll(scroll)
                .flex()
                .flex_col()
                .gap(px(5.))
                .children(cards)
                .into_any_element()
        };

        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(header)
            .child(rows)
            .into_any_element()
    }

    fn render_wine_prefix_row(
        &self,
        index: usize,
        entry: &WinePrefix,
        selected: bool,
        busy: bool,
        lang: Language,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let ds = &self.ds;
        let path = entry.path.clone();
        let badge_color = match entry.source {
            PrefixSource::Yabridge => ds.success,
            PrefixSource::SteamProton => ds.cyan,
            PrefixSource::Wine => ds.muted,
            PrefixSource::Custom => ds.accent,
        };
        let hints = if entry.installed_hints.is_empty() {
            tr(lang, "wine.empty_prefix").to_string()
        } else {
            entry.installed_hints.join(" · ")
        };

        div()
            .id(("wine-prefix-row", index))
            .px_3()
            .py(px(7.0))
            .rounded(px(ds.radius_md))
            .bg(if selected {
                machined_fill(ds, ds.panel_hover)
            } else {
                recessed_fill(ds, ds.panel)
            })
            .border_1()
            .border_color(if selected {
                rgba((ds.cyan << 8) | 0x80)
            } else {
                rgb(ds.border).into()
            })
            .when(!busy, |card| {
                card.cursor_pointer().on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        this.select_wine_prefix(path.clone(), cx);
                        cx.stop_propagation();
                    }),
                )
            })
            .flex()
            .items_center()
            .justify_between()
            .gap_3()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(led_dot(
                                if selected { ds.cyan } else { ds.muted },
                                6.0,
                                selected,
                            ))
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(ds.text))
                                    .truncate()
                                    .child(entry.name.clone()),
                            )
                            .child(badge_tag(ds, entry.source.label(), badge_color))
                            .when(
                                entry.yabridge_linked && entry.source != PrefixSource::Yabridge,
                                |r| r.child(badge_tag(ds, "yabridge", ds.success)),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(10.))
                            .font_family("monospace")
                            .text_color(rgb(ds.muted))
                            .truncate()
                            .child(entry.display_path.clone()),
                    ),
            )
            .child(
                div()
                    .max_w(px(250.0))
                    .text_xs()
                    .text_color(rgb(if entry.installed_hints.is_empty() {
                        ds.muted
                    } else {
                        ds.text
                    }))
                    .truncate()
                    .child(hints),
            )
            .into_any_element()
    }

    fn render_wine_installer_picker(
        &self,
        installer_path: Option<&Path>,
        auto_sync: bool,
        busy: bool,
        lang: Language,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let ds = &self.ds;
        let path_display = installer_path
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| tr(lang, "wine.no_installer").to_string());
        let file_name = installer_path
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            .map(ToOwned::to_owned);

        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(ds.text))
                            .child(tr(lang, "wine.installer_section")),
                    )
                    .when(!busy, |row| {
                        row.child(
                            chip_option(ds, tr(lang, "wine.choose_exe"), true, ds.accent)
                                .id("wine-choose-installer")
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, _, cx| {
                                        this.pick_wine_installer_file(false, cx);
                                        cx.stop_propagation();
                                    }),
                                ),
                        )
                    }),
            )
            .child(
                recessed_well(ds)
                    .px_3()
                    .py_2()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .when_some(file_name, |box_el, name| {
                        box_el.child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(ds.text))
                                .truncate()
                                .child(name),
                        )
                    })
                    .child(
                        div()
                            .text_size(px(10.))
                            .font_family("monospace")
                            .text_color(rgb(if installer_path.is_some() {
                                ds.cyan
                            } else {
                                ds.muted
                            }))
                            .truncate()
                            .child(path_display),
                    ),
            )
            .child(
                div().flex().items_center().child(
                    chip_option(ds, tr(lang, "wine.auto_sync"), auto_sync, ds.success)
                        .id("wine-toggle-auto-sync")
                        .when(!busy, |chip| {
                            chip.on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _, _, cx| {
                                    this.toggle_wine_auto_sync(cx);
                                    cx.stop_propagation();
                                }),
                            )
                        }),
                ),
            )
            .into_any_element()
    }

    fn render_wine_feedback(
        &self,
        state: &super::super::wine_installer::WineInstallerState,
        lang: Language,
    ) -> Option<gpui::AnyElement> {
        let ds = &self.ds;
        if state.running {
            return Some(
                recessed_well(ds)
                    .px_3()
                    .py_2()
                    .border_color(rgb(ds.cyan))
                    .text_xs()
                    .text_color(rgb(ds.cyan))
                    .child(tr(lang, "wine.running"))
                    .into_any_element(),
            );
        }
        if state.syncing {
            return Some(
                recessed_well(ds)
                    .px_3()
                    .py_2()
                    .border_color(rgb(ds.cyan))
                    .text_xs()
                    .text_color(rgb(ds.cyan))
                    .child(tr(lang, "wine.syncing"))
                    .into_any_element(),
            );
        }
        if let Some(err) = &state.error {
            return Some(
                recessed_well(ds)
                    .px_3()
                    .py_2()
                    .border_color(rgb(ds.pink))
                    .text_xs()
                    .text_color(rgb(ds.pink))
                    .child(err.clone())
                    .into_any_element(),
            );
        }
        if let Some(ok) = &state.status_ok {
            let outcome_detail = state.outcome.as_ref().map(|outcome| {
                let sync_tag = if outcome.synced_yabridge {
                    "yabridge OK"
                } else {
                    "yabridge"
                };
                format!(
                    "exit {} · +{} dirs · {} · {}",
                    outcome.exit_code,
                    outcome.added_dirs.len(),
                    sync_tag,
                    outcome.sync_note
                )
            });
            return Some(
                recessed_well(ds)
                    .px_3()
                    .py_2()
                    .border_color(rgb(ds.success))
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(ds.success))
                            .child(ok.clone()),
                    )
                    .when_some(outcome_detail, |box_el, detail| {
                        box_el.child(
                            div()
                                .text_size(px(10.))
                                .font_family("monospace")
                                .text_color(rgb(ds.muted))
                                .truncate()
                                .child(detail),
                        )
                    })
                    .into_any_element(),
            );
        }
        None
    }
}
