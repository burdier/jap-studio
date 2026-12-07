//! Contextual Kit actions and Step subdivision drawers for Drums.
use super::context_bar::grid_note_name;
use super::toolbar::{
    hairline, studio_divider, studio_segment, studio_segmented_group, studio_tool_btn,
};
use crate::ui::{DawApp, pattern_editor::PatternAction};
use elevate::musical::grid::NoteGrid;
use gpui::{
    Context, Div, FontWeight, MouseButton, component::tooltip::Tooltip, div, prelude::*, px, rgb,
    rgba,
};

impl DawApp {
    pub(super) fn render_kit_actions_drawer(&self, cx: &mut Context<Self>) -> Div {
        let ds = &self.ds;
        let session = &self.pattern_editor.session;
        let pattern = session.active_pattern();
        let has_notes = !pattern.notes.notes().is_empty();
        let multiple_patterns = session.patterns.len() > 1;
        let active_id = session.active;
        let tip_dup_pat = self.tr("drums.toolbar.duplicate_tooltip");
        let tip_clear_pat = self.tr("drums.toolbar.clear_tooltip");
        let tip_del_pat = self.tr("drums.toolbar.delete_pattern_tooltip");
        let tip_place_copy = self.tr("drums.toolbar.place_copy_tooltip");
        let tip_save_kit = self.tr("drums.toolbar.save_kit_tooltip");
        let tip_load_kit = self.tr("drums.toolbar.load_kit_tooltip");

        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(4.0))
            .px(px(8.0))
            .py(px(4.0))
            .flex_shrink_0()
            .bg(rgb(ds.panel))
            .border_b_1()
            .border_color(rgba(hairline(ds)))
            .child(
                studio_tool_btn(ds, false, ds.accent)
                    .id("drum-dup-pattern")
                    .text_color(rgb(ds.text))
                    .tooltip(move |window, cx| Tooltip::new(tip_dup_pat).build(window, cx))
                    .child(self.tr("drums.toolbar.duplicate"))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.apply_pattern_action(PatternAction::Duplicate);
                            this.pattern_editor.options = None;
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            )
            .child(
                studio_tool_btn(ds, false, ds.warning)
                    .id("drum-clear-pattern")
                    .when(!has_notes, |el| el.opacity(0.45))
                    .tooltip(move |window, cx| Tooltip::new(tip_clear_pat).build(window, cx))
                    .child(self.tr("drums.toolbar.clear"))
                    .when(has_notes, |el| {
                        el.on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                this.apply_pattern_action(PatternAction::ClearPattern);
                                this.pattern_editor.options = None;
                                cx.stop_propagation();
                                cx.notify();
                            }),
                        )
                    }),
            )
            .when(multiple_patterns, |drawer| {
                drawer.child(
                    studio_tool_btn(ds, false, ds.danger)
                        .id("drum-delete-pattern")
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(ds.danger))
                        .tooltip(move |window, cx| Tooltip::new(tip_del_pat).build(window, cx))
                        .child("×")
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                this.apply_pattern_action(PatternAction::DeletePattern(active_id));
                                this.pattern_editor.options = None;
                                cx.stop_propagation();
                                cx.notify();
                            }),
                        ),
                )
            })
            .child(studio_divider(ds))
            .child(
                studio_tool_btn(ds, false, ds.accent)
                    .id("send-drums-to-arrangement")
                    .text_color(rgb(ds.text))
                    .tooltip(move |window, cx| Tooltip::new(tip_place_copy).build(window, cx))
                    .child(self.tr("drums.toolbar.place_copy"))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.place_drum_copy_at_cursor();
                            this.pattern_editor.options = None;
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            )
            .child(
                studio_tool_btn(ds, false, ds.cyan)
                    .id("drum-save-kit")
                    .tooltip(move |window, cx| Tooltip::new(tip_save_kit).build(window, cx))
                    .child(self.tr("drums.toolbar.save_kit"))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.pattern_editor.options = None;
                            this.save_drum_kit_dialog(cx);
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            )
            .child(
                studio_tool_btn(ds, false, ds.cyan)
                    .id("drum-load-kit")
                    .tooltip(move |window, cx| Tooltip::new(tip_load_kit).build(window, cx))
                    .child(self.tr("drums.toolbar.load_kit"))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.pattern_editor.options = None;
                            this.load_drum_kit_dialog(cx);
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            )
    }

    pub(super) fn render_grid_picker_drawer(&self, cx: &mut Context<Self>) -> Div {
        let ds = &self.ds;
        let pattern = self.pattern_editor.session.active_pattern();
        div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .px(px(8.0))
            .py(px(4.0))
            .flex_shrink_0()
            .bg(rgb(ds.panel))
            .border_b_1()
            .border_color(rgba(hairline(ds)))
            .child(
                div()
                    .text_size(px(10.5))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(ds.muted))
                    .child(self.tr("drums.toolbar.step_subdivision")),
            )
            .child(
                studio_segmented_group(ds).children(
                    [8u16, 16, 32, 64]
                        .into_iter()
                        .enumerate()
                        .map(|(idx, denominator)| {
                            let grid = NoteGrid::new(denominator).expect("predefined subdivision");
                            let active = grid == pattern.grid;
                            studio_segment(ds, active, idx == 0, ds.cyan)
                                .child(format!("1/{denominator} · {}", grid_note_name(denominator)))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _, _, cx| {
                                        this.apply_pattern_action(PatternAction::Grid(grid));
                                        this.pattern_editor.options = None;
                                        cx.stop_propagation();
                                        cx.notify();
                                    }),
                                )
                        }),
                ),
            )
    }
}
