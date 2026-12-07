//! Scrollable viewport-aware context menu for drum kit lanes and steps.
use crate::ui::{
    DawApp,
    components::context_menu::{context_menu, menu_panel, menu_row, menu_separator},
    pattern_editor::{DrumSampleTarget, PatternAction},
};
use gpui::{Context, MouseButton, Pixels, Point, Size, div, prelude::*, px, rgb, rgba};

const HEADER_AND_CHROME_PX: f32 = 42.0;
const ROW_PX: f32 = 29.0;
const SECTION_PX: f32 = 25.0;
const SEPARATOR_PX: f32 = 9.0;
const MENU_WIDTH_PX: f32 = 248.0;
const MENU_MARGIN_PX: f32 = 8.0;
// Reserves root bottom padding (5), status bar (28), margin-top (5), and clear visual breathing room.
const BOTTOM_RESERVE_PX: f32 = 46.0;

fn drum_lane_menu_geometry(
    click: Point<Pixels>,
    viewport: Size<Pixels>,
    content_h: Pixels,
) -> (Point<Pixels>, Pixels, bool) {
    let margin = px(MENU_MARGIN_PX);
    let bottom_reserve = px(BOTTOM_RESERVE_PX);
    let max_avail = (viewport.height - margin - bottom_reserve).max(px(80.0));
    let fitted = content_h.min(max_avail);
    let x = click
        .x
        .min((viewport.width - px(MENU_WIDTH_PX + MENU_MARGIN_PX)).max(margin))
        .max(margin);
    let y = click
        .y
        .min((viewport.height - bottom_reserve - fitted).max(margin))
        .max(margin);
    let panel_max_h = (viewport.height - bottom_reserve - y).max(px(80.0));
    let scrolling = content_h > panel_max_h;
    (gpui::point(x, y), panel_max_h, scrolling)
}

impl DawApp {
    pub(in crate::ui) fn render_drum_lane_menu(
        &self,
        window: &gpui::Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let ds = &self.ds;
        let menu = self.pattern_editor.lane_menu.expect("lane menu open");
        let lane = menu.lane;
        let piece_info = self
            .pattern_editor
            .session
            .kit
            .pieces
            .get(lane)
            .map(|piece| {
                (
                    piece.id,
                    piece.name.clone(),
                    piece.layers.first().map(|layer| layer.source.clone()),
                )
            });
        let piece_name = piece_info
            .as_ref()
            .map(|(_, name, _)| name.clone())
            .unwrap_or_else(|| "Lane".into());
        let has_copied = self.pattern_editor.copied_lane.is_some();

        let action_row = |label: &'static str, action: PatternAction, cx: &mut Context<Self>| {
            menu_row(ds, label, false, false)
                .hover(|row| row.bg(rgb(ds.selection_background())))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        this.apply_pattern_action(action.clone());
                        cx.stop_propagation();
                        cx.notify();
                    }),
                )
        };

        let section = |title: &'static str| {
            div()
                .flex_shrink_0()
                .px_2()
                .pt(px(4.0))
                .pb(px(2.0))
                .text_size(px(ds.font_size_xs - 1.0))
                .text_color(rgb(ds.accent))
                .child(title)
        };

        let mut body = div().w_full().flex().flex_col();
        let has_piece = piece_info.is_some();
        if let Some((piece_id, _, first_source)) = piece_info {
            body = body
                .child(section("Sample"))
                .child(
                    menu_row(ds, "Replace sample…", false, false)
                        .hover(|row| row.bg(rgb(ds.selection_background())))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                this.pattern_editor.lane_menu = None;
                                let target = match &first_source {
                                    Some(prev) => {
                                        DrumSampleTarget::ReplaceLayer(piece_id, 0, prev.clone())
                                    }
                                    None => DrumSampleTarget::AddLayer(piece_id),
                                };
                                this.choose_drum_sample(target, cx);
                                cx.stop_propagation();
                                cx.notify();
                            }),
                        ),
                )
                .child(
                    menu_row(ds, "+ Add velocity layer…", false, false)
                        .hover(|row| row.bg(rgb(ds.selection_background())))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                this.pattern_editor.lane_menu = None;
                                this.choose_drum_sample(DrumSampleTarget::AddLayer(piece_id), cx);
                                cx.stop_propagation();
                                cx.notify();
                            }),
                        ),
                )
                .child(menu_separator(ds));
        }

        if let Some(step) = menu.step {
            body = body
                .child(action_row(
                    "Split hit (Roll)",
                    PatternAction::SplitStep { lane, step },
                    cx,
                ))
                .child(menu_separator(ds));
        }

        body = body
            .child(section("Fill"))
            .child(action_row(
                "Fill every 2 steps",
                PatternAction::FillLane { lane, every: 2 },
                cx,
            ))
            .child(action_row(
                "Fill every 4 steps",
                PatternAction::FillLane { lane, every: 4 },
                cx,
            ))
            .child(action_row(
                "Fill every 8 steps",
                PatternAction::FillLane { lane, every: 8 },
                cx,
            ))
            .child(action_row(
                "Fill every 16 steps",
                PatternAction::FillLane { lane, every: 16 },
                cx,
            ))
            .child(menu_separator(ds))
            .child(section("Clone & MIDI"))
            .child(action_row(
                "Shadow Clone (MIDI only)",
                PatternAction::CloneLane {
                    lane,
                    keep_layers: false,
                    copy_midi: true,
                },
                cx,
            ))
            .child(action_row(
                "Clone (piece + pattern)",
                PatternAction::CloneLane {
                    lane,
                    keep_layers: true,
                    copy_midi: true,
                },
                cx,
            ))
            .child(action_row(
                "Clone instrument (empty)",
                PatternAction::CloneLane {
                    lane,
                    keep_layers: true,
                    copy_midi: false,
                },
                cx,
            ))
            .child(action_row(
                "Copy lane MIDI",
                PatternAction::CopyLaneMidi(lane),
                cx,
            ));

        if has_copied {
            body = body.child(action_row(
                "Paste MIDI into this lane",
                PatternAction::PasteLaneMidi(lane),
                cx,
            ));
        }

        let can_delete_pattern = self.pattern_editor.session.patterns.len() > 1;
        let active_pattern = self.pattern_editor.session.active;
        body = body
            .child(menu_separator(ds))
            .child(section("Step editing"))
            .child(action_row(
                "Shift ← 1 step",
                PatternAction::ShiftLane { lane, steps: -1 },
                cx,
            ))
            .child(action_row(
                "Shift → 1 step",
                PatternAction::ShiftLane { lane, steps: 1 },
                cx,
            ))
            .child(action_row(
                "Invert steps",
                PatternAction::InvertLane(lane),
                cx,
            ))
            .child(action_row("Clear lane", PatternAction::ClearLane(lane), cx))
            .child(menu_separator(ds))
            .child(action_row(
                "Duplicate full pattern",
                PatternAction::Duplicate,
                cx,
            ))
            .child(action_row(
                "Clear full pattern",
                PatternAction::ClearPattern,
                cx,
            ))
            .when(can_delete_pattern, |body| {
                body.child(action_row(
                    "Delete current pattern",
                    PatternAction::DeletePattern(active_pattern),
                    cx,
                ))
            })
            .child(menu_separator(ds))
            .child(
                menu_row(ds, "Remove kit piece", false, false)
                    .text_color(rgb(ds.danger))
                    .hover({
                        let danger = ds.danger;
                        move |row| row.bg(rgba((danger << 8) | 0x26))
                    })
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.apply_pattern_action(PatternAction::RemovePiece(lane));
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            );

        let close = std::rc::Rc::new(cx.listener(|this, _, _, cx| {
            this.pattern_editor.lane_menu = None;
            cx.notify();
        }));
        let row_count = 15
            + usize::from(has_piece) * 2
            + usize::from(menu.step.is_some())
            + usize::from(has_copied)
            + usize::from(can_delete_pattern);
        let section_count = 3 + usize::from(has_piece);
        let sep_count = 4 + usize::from(has_piece) + usize::from(menu.step.is_some());
        let content_h = px(HEADER_AND_CHROME_PX
            + row_count as f32 * ROW_PX
            + section_count as f32 * SECTION_PX
            + sep_count as f32 * SEPARATOR_PX);
        let (pos, panel_max_h, scrolling) =
            drum_lane_menu_geometry(menu.position, window.viewport_size(), content_h);
        let scroll_max_h = (panel_max_h - px(HEADER_AND_CHROME_PX)).max(px(40.0));

        let panel = menu_panel(ds, MENU_WIDTH_PX)
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
            .when(scrolling, |el| el.h(panel_max_h))
            .max_h(panel_max_h)
            .overflow_hidden()
            .child(
                div()
                    .flex_shrink_0()
                    .px_2()
                    .py(px(3.0))
                    .text_xs()
                    .text_color(rgb(ds.text))
                    .truncate()
                    .child(piece_name),
            )
            .child(menu_separator(ds))
            .child(
                div()
                    .id("drum-lane-context-menu")
                    .w_full()
                    .when(scrolling, |el| el.flex_1().min_h_0())
                    .when(!scrolling, |el| el.max_h(scroll_max_h))
                    .overflow_y_scroll()
                    .child(body),
            )
            .when(scrolling, |el| {
                el.child(
                    div()
                        .flex_shrink_0()
                        .border_t_1()
                        .border_color(rgb(ds.border))
                        .px_2()
                        .py(px(2.0))
                        .text_size(px(10.0))
                        .text_color(rgb(ds.muted))
                        .child("↕ Scroll"),
                )
            });

        context_menu(pos, close, panel)
    }
}

#[cfg(test)]
mod tests {
    use super::{BOTTOM_RESERVE_PX, MENU_MARGIN_PX, drum_lane_menu_geometry};
    use gpui::{point, px, size};

    #[test]
    fn menu_fits_above_status_bar_on_medium_viewport() {
        let viewport = size(px(1280.0), px(746.0));
        let content_h = px(679.0);
        let (pos, panel_max_h, scrolling) =
            drum_lane_menu_geometry(point(px(300.0), px(220.0)), viewport, content_h);
        assert!(!scrolling);
        assert!(f32::from(pos.y) >= MENU_MARGIN_PX);
        assert!(
            f32::from(pos.y + content_h) <= f32::from(viewport.height) - BOTTOM_RESERVE_PX + 0.01
        );
        assert!(
            f32::from(pos.y + panel_max_h) <= f32::from(viewport.height) - BOTTOM_RESERVE_PX + 0.01
        );
    }

    #[test]
    fn compact_viewport_enables_scrolling_without_touching_status_bar() {
        let viewport = size(px(900.0), px(600.0));
        let content_h = px(679.0);
        let (pos, panel_max_h, scrolling) =
            drum_lane_menu_geometry(point(px(200.0), px(180.0)), viewport, content_h);
        assert!(scrolling);
        assert_eq!(pos.y, px(MENU_MARGIN_PX));
        assert_eq!(panel_max_h, px(600.0 - MENU_MARGIN_PX - BOTTOM_RESERVE_PX));
    }
}
