use super::FxTarget;
use crate::ui::{
    DawApp,
    components::context_menu::{context_menu, menu_panel, menu_row, menu_separator},
};
use gpui::{
    Context, IntoElement, KeyDownEvent, MouseButton, Pixels, Point, Window, prelude::*, px,
};
use std::rc::Rc;
pub(in crate::ui) struct FxMenu {
    pub target: FxTarget,
    pub position: Point<Pixels>,
    pub selected: usize,
}
impl DawApp {
    fn fx_menu_entries(&self, target: FxTarget) -> Vec<(String, &'static str, bool, bool)> {
        let Some(node) = target.node.and_then(|_| self.fx_node(target)) else {
            return vec![
                ("Add effect…".into(), "fx.add", false, false),
                ("Add container".into(), "fx.container", false, false),
            ];
        };
        let is_mode_container = matches!(
            node.kind,
            elevate::musical::fx::FxKind::SerialChain { .. }
                | elevate::musical::fx::FxKind::ParallelChain { .. }
        );
        let is_parallel = matches!(
            node.kind,
            elevate::musical::fx::FxKind::ParallelChain { .. }
        );
        let mut out = vec![
            ("Add effect…".into(), "fx.add", false, false),
            ("Add container".into(), "fx.container", false, false),
        ];
        if is_mode_container {
            out.push((
                if is_parallel {
                    "Container mode: switch to Serial".into()
                } else {
                    "Container mode: switch to Parallel".into()
                },
                "fx.mode.toggle",
                false,
                false,
            ));
        }
        out.push(("Parameters…".into(), "fx.parameters", false, true));
        out.push(("Move left".into(), "fx.move.left", false, false));
        out.push(("Move right".into(), "fx.move.right", false, false));
        out.push(("Rename…".into(), "fx.rename", false, false));
        out.push(("Duplicate".into(), "fx.duplicate", false, false));
        out.push((
            if node.enabled {
                "Bypass".into()
            } else {
                "Enable".into()
            },
            "fx.bypass",
            !node.enabled,
            false,
        ));
        out.push(("Delete".into(), "fx.remove", false, true));
        out
    }

    pub(in crate::ui) fn render_fx_menu(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let menu = self.fx.menu.as_ref().unwrap();
        let entries = self.fx_menu_entries(menu.target);
        let count = entries.len();
        let mut panel = menu_panel(&self.ds, 248.0);
        for (index, (label, _command, muted, separator)) in entries.iter().enumerate() {
            if *separator {
                panel = panel.child(menu_separator(&self.ds));
            }
            panel = panel.child(
                menu_row(&self.ds, label, menu.selected == index, *muted)
                    .on_mouse_move(cx.listener(move |this, _, _, cx| {
                        if let Some(menu) = &mut this.fx.menu {
                            menu.selected = index;
                        }
                        cx.notify();
                    }))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.run_fx_menu(index);
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            );
        }
        let position = gpui::point(
            menu.position
                .x
                .min((window.viewport_size().width - px(256.0)).max(px(0.0))),
            menu.position
                .y
                .min((window.viewport_size().height - px(count as f32 * 30.0 + 24.0)).max(px(0.0))),
        );
        context_menu(
            position,
            Rc::new(cx.listener(|this, _, _, cx| {
                this.fx.menu = None;
                cx.notify();
            })),
            panel,
        )
    }
    fn run_fx_menu(&mut self, index: usize) {
        if let Some(menu) = self.fx.menu.take() {
            let entries = self.fx_menu_entries(menu.target);
            if let Some((_, command, _, _)) = entries.get(index) {
                if let Err(error) = self.execute_fx_at(menu.target, command) {
                    self.status_message = error;
                }
            }
        }
    }
    pub(in crate::ui) fn handle_fx_menu_key(&mut self, event: &KeyDownEvent) {
        let Some(target) = self.fx.menu.as_ref().map(|menu| menu.target) else {
            return;
        };
        let count = self.fx_menu_entries(target).len().max(1);
        let Some(menu) = &mut self.fx.menu else {
            return;
        };
        match event.keystroke.key.as_str() {
            "escape" => self.fx.menu = None,
            "up" => menu.selected = (menu.selected + count - 1) % count,
            "down" => menu.selected = (menu.selected + 1) % count,
            "enter" => {
                let index = menu.selected;
                self.run_fx_menu(index);
            }
            _ => {}
        }
    }
}
