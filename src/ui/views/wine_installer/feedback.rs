//! Diagnostic status banner and scrollable VST3 probe output cards for the Wine installer modal.
use crate::audio::vst3::installer::Vst3ProbeItem;
use crate::ui::{
    DawApp,
    components::button::{badge_tag, led_dot, recessed_fill, recessed_well},
    i18n::{Language, tr, tr_fmt},
    wine_installer::WineInstallerState,
};
use gpui::{AnyElement, FontWeight, IntoElement, div, prelude::*, px, rgb, rgba};

impl DawApp {
    pub(super) fn render_wine_feedback(
        &self,
        state: &WineInstallerState,
        lang: Language,
    ) -> Option<AnyElement> {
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
        if let Some(tool_msg) = &state.active_tool_label {
            return Some(
                recessed_well(ds)
                    .px_3()
                    .py_2()
                    .border_color(rgb(ds.orange))
                    .text_xs()
                    .text_color(rgb(ds.orange))
                    .child(tool_msg.clone())
                    .into_any_element(),
            );
        }
        if state.probing {
            return Some(
                recessed_well(ds)
                    .px_3()
                    .py_2()
                    .border_color(rgb(ds.cyan))
                    .text_xs()
                    .text_color(rgb(ds.cyan))
                    .child(tr(lang, "wine.probing"))
                    .into_any_element(),
            );
        }

        let summary_banner = if let Some(err) = &state.error {
            Some(
                recessed_well(ds)
                    .px_3()
                    .py_2()
                    .border_color(rgb(ds.pink))
                    .text_xs()
                    .text_color(rgb(ds.pink))
                    .child(err.clone())
                    .into_any_element(),
            )
        } else if let Some(ok) = &state.status_ok {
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
            Some(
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
            )
        } else {
            None
        };

        let probe_panel = (!state.probe_results.is_empty()).then(|| {
            self.render_wine_probe_results(&state.probe_results, &state.results_scroll, lang)
        });

        if summary_banner.is_none() && probe_panel.is_none() {
            return None;
        }

        Some(
            div()
                .flex()
                .flex_col()
                .gap_2()
                .when_some(summary_banner, |col, b| col.child(b))
                .when_some(probe_panel, |col, p| col.child(p))
                .into_any_element(),
        )
    }

    fn render_wine_probe_results(
        &self,
        items: &[Vst3ProbeItem],
        scroll: &gpui::ScrollHandle,
        lang: Language,
    ) -> AnyElement {
        let ds = &self.ds;
        let title = tr_fmt(
            lang,
            "wine.probe_results_title",
            &[("count", &items.len().to_string())],
        );
        let cards = items
            .iter()
            .enumerate()
            .map(|(index, item)| self.render_probe_card(index, item, lang));

        div()
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(
                div()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(ds.text))
                    .child(title),
            )
            .child(
                div()
                    .id("wine-probe-scroll")
                    .min_h(px(72.0))
                    .max_h(px(185.0))
                    .overflow_y_scroll()
                    .track_scroll(scroll)
                    .flex()
                    .flex_col()
                    .gap(px(5.))
                    .children(cards),
            )
            .into_any_element()
    }

    fn render_probe_card(&self, index: usize, item: &Vst3ProbeItem, lang: Language) -> AnyElement {
        let ds = &self.ds;
        let status_color = if item.ok { ds.success } else { ds.pink };
        let status_label = if item.ok {
            "OK"
        } else {
            tr(lang, "wine.probe_fail_badge")
        };
        let bridge_label = if item.bridged { "yabridge" } else { "VST3" };
        let detail_lines: Vec<String> = item
            .detail
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .take(5)
            .map(ToOwned::to_owned)
            .collect();

        div()
            .id(("wine-probe-card", index))
            .px_3()
            .py_2()
            .rounded(px(ds.radius_md))
            .bg(recessed_fill(ds, ds.panel))
            .border_1()
            .border_color(if item.ok {
                rgb(ds.border).into()
            } else {
                rgba((ds.pink << 8) | 0x70)
            })
            .flex()
            .flex_col()
            .gap(px(3.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(led_dot(status_color, 6.0, !item.ok))
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(ds.text))
                                    .truncate()
                                    .child(item.name.clone()),
                            )
                            .child(badge_tag(ds, bridge_label, ds.cyan)),
                    )
                    .child(badge_tag(ds, status_label, status_color)),
            )
            .child(
                div()
                    .text_size(px(10.))
                    .font_family("monospace")
                    .text_color(rgb(ds.muted))
                    .truncate()
                    .child(item.bundle.display().to_string()),
            )
            .children(detail_lines.into_iter().map(|line| {
                div()
                    .min_w_0()
                    .text_size(px(10.5))
                    .font_family("monospace")
                    .text_color(rgb(if item.ok { ds.muted } else { ds.pink }))
                    .child(line)
            }))
            .into_any_element()
    }
}
