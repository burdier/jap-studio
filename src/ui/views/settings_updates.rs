//! The optional release notice never takes keyboard focus from a session.
use crate::ui::{
    DawApp,
    components::button::chip_option,
    updates::{Status, installed},
};
use gpui::{
    AnyElement, Context, Div, IntoElement, MouseButton,
    component::{Sizable, checkbox::Checkbox},
    div,
    prelude::*,
    px, rgb,
};

impl DawApp {
    fn update_checkbox(&self, id: &'static str, cx: &mut Context<Self>) -> Div {
        let label = self.tr("updates.auto");
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .child(
                Checkbox::new(id)
                    .small()
                    .checked(self.settings.updates.automatic)
                    .label(label)
                    .accessibility_label(label)
                    .on_change(cx.listener(|app, checked: &bool, _, cx| {
                        app.set_update_checks(*checked, cx);
                    })),
            )
            .when(self.settings.updates.save_error, |row| {
                row.child(
                    div()
                        .text_color(rgb(self.ds.danger))
                        .child(self.tr("updates.save_error")),
                )
            })
    }

    fn update_link(&self, cx: &mut Context<Self>) -> Div {
        let updates = &self.settings.updates;
        let label = self.tr(updates.action());
        if updates.downloading() {
            return div().text_color(rgb(self.ds.accent)).child(label);
        }
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .when_some(updates.error, |row, key| {
                row.child(div().text_color(rgb(self.ds.danger)).child(self.tr(key)))
            })
            .when(
                updates.error.is_some() && updates.action() != "updates.download",
                |row| {
                    row.child(
                        chip_option(&self.ds, self.tr("updates.download"), false, self.ds.accent)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|app, _, _, cx| {
                                    cx.stop_propagation();
                                    app.open_download_page(cx);
                                }),
                            ),
                    )
                },
            )
            .child(
                chip_option(&self.ds, label, true, self.ds.accent).on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|app, _, _, cx| {
                        cx.stop_propagation();
                        app.open_update(cx);
                    }),
                ),
            )
    }

    pub(in crate::ui) fn render_startup_banner(&self, cx: &mut Context<Self>) -> Option<Div> {
        if let Some(recovery) = self.render_recovery_banner(cx) {
            return Some(recovery);
        }
        let version = self.settings.updates.banner()?;
        if self.settings.welcome_open || self.settings.is_visible() {
            return None;
        }
        let ds = &self.ds;
        Some(
            div()
                .flex_shrink_0()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap_2()
                .mb(px(4.))
                .px_3()
                .py_1()
                .rounded(px(ds.radius_md))
                .bg(rgb(ds.panel))
                .border_1()
                .border_color(rgb(ds.frame_border()))
                .text_xs()
                .text_color(rgb(ds.text))
                .child(self.tr_fmt("updates.available", &[("version", version)]))
                .child(self.update_checkbox("updates-banner-auto", cx))
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .items_center()
                        .child(
                            chip_option(ds, self.tr("updates.later"), false, ds.accent)
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|app, _, _, cx| {
                                        cx.stop_propagation();
                                        app.settings.updates.dismiss();
                                        cx.notify();
                                    }),
                                ),
                        )
                        .child(self.update_link(cx)),
                ),
        )
    }

    pub(super) fn render_update_settings(&self, cx: &mut Context<Self>) -> AnyElement {
        let ds = &self.ds;
        let state = &self.settings.updates.status;
        let status = match state {
            Status::Idle => None,
            Status::Checking => Some(self.tr("updates.checking").to_owned()),
            Status::Current => Some(self.tr("updates.current").to_owned()),
            Status::Unreachable => Some(self.tr("updates.offline").to_owned()),
            Status::Available(v) => Some(self.tr_fmt("updates.available", &[("version", v)])),
        };
        div()
            .id("settings-updates")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_3()
            .p_4()
            .text_sm()
            .text_color(rgb(ds.text))
            .child(format!("Jap Studio v{}", installed()))
            .child(self.update_checkbox("updates-settings-auto", cx))
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(ds.muted))
                    .child(self.tr("updates.help")),
            )
            .when_some(status, |row, message| row.child(message))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .when(self.settings.updates.can_check(), |row| {
                        row.child(
                            chip_option(ds, self.tr("updates.check"), false, ds.accent)
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|app, _, _, cx| {
                                        cx.stop_propagation();
                                        app.check_updates(true, cx);
                                    }),
                                ),
                        )
                    })
                    .when(
                        matches!(state, Status::Available(_) | Status::Unreachable),
                        |row| row.child(self.update_link(cx)),
                    ),
            )
            .into_any_element()
    }
}
