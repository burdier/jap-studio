//! Piano roll navigation, tools, editing actions, and custom buttons.
use crate::ui::{
    DawApp,
    components::button::pill_button,
    icons::ToolbarScope,
    piano_roll::{RollAction, RollTool},
};
use gpui::{Context, Div, IntoElement, MouseButton, div, prelude::*, px, rgb};
impl DawApp {
    pub(in crate::ui::views) fn roll_button(
        &self,
        label: impl Into<gpui::SharedString>,
        active: bool,
        action: RollAction,
        cx: &mut Context<Self>,
    ) -> Div {
        let ds = &self.ds;
        pill_button(ds, label, active, ds.accent)
            .h(px(23.))
            .py_0()
            .px(px(7.))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, window, cx| {
                    this.apply_roll_action(action, window, cx);
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
    }

    pub(in crate::ui::views) fn follow_keys_button(&self, cx: &mut Context<Self>) -> Div {
        pill_button(
            &self.ds,
            self.tr("piano_roll.follow_keys"),
            self.piano_roll.follow_keys,
            self.ds.cyan,
        )
        .h(px(23.))
        .py_0()
        .px(px(7.))
        .flex_shrink_0()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _, _, cx| {
                this.piano_roll.follow_keys = !this.piano_roll.follow_keys;
                cx.stop_propagation();
                cx.notify();
            }),
        )
    }

    pub(super) fn roll_clip_navigation(&self, cx: &mut Context<Self>) -> Div {
        let ds = &self.ds;
        let clip = self.timeline.midi_clip.as_ref().expect("visible clip");
        let edited = self.piano_roll.opened_clip.as_ref().is_some_and(|before| {
            before.id == clip.id
                && (before.name != clip.name
                    || before.props != clip.props
                    || before.channel != clip.channel
                    || before.chord_accent != clip.chord_accent
                    || before.motion != clip.motion
                    || before.operators != clip.operators
                    || before.groove != clip.groove
                    || before.pattern != clip.pattern
                    || before.muted_notes != clip.muted_notes
                    || before.trim_start != clip.trim_start
                    || before.trim_len != clip.trim_len)
        });

        div()
            .flex()
            .min_w_0()
            .items_center()
            .gap(px(3.))
            .child(self.roll_button("◀", false, RollAction::PreviousClip, cx))
            .child(
                self.roll_button(clip.name.clone(), false, RollAction::ChooseClip, cx)
                    .flex_initial()
                    .min_w_0()
                    .max_w(px(265.))
                    .truncate()
                    .text_color(rgb(ds.accent)),
            )
            .child(self.roll_button("▶", false, RollAction::NextClip, cx))
            .child(self.roll_button(
                self.tr("piano_roll.follow"),
                self.piano_roll.follow,
                RollAction::Follow,
                cx,
            ))
            .child(self.follow_keys_button(cx))
            .when(edited, |v| {
                v.child(
                    div()
                        .text_size(px(ds.font_size_xs - 1.))
                        .text_color(rgb(ds.warning))
                        .child(self.tr("piano_roll.edited")),
                )
            })
    }

    pub(super) fn roll_expression_buttons(&self, cx: &mut Context<Self>) -> Div {
        let clip = self.timeline.midi_clip.as_ref().expect("visible clip");
        div()
            .flex()
            .items_center()
            .flex_shrink_0()
            .gap(px(3.))
            .when(clip.drum_target.is_none(), |v| {
                v.child(self.roll_button(
                    if clip.motion.flujo.enabled && !clip.motion.original {
                        "● Flujo 14"
                    } else {
                        "Flujo 14"
                    },
                    self.piano_roll.inspector_tab == 7,
                    RollAction::ToggleFlujoPanel,
                    cx,
                ))
            })
            .child(self.roll_button(
                if clip.groove_active() {
                    "● Groove Pool"
                } else {
                    "Groove Pool"
                },
                self.piano_roll.inspector_tab == 8,
                RollAction::Groove(crate::ui::piano_roll::groove::Edit::Toggle),
                cx,
            ))
    }

    pub(super) fn render_roll_toolbar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let ds = &self.ds;
        let tab = self.piano_roll.inspector_tab;
        let toggle = |i| RollAction::InspectorTab(if tab == i { 0 } else { i });
        let tools = [
            (self.tr("piano_roll.tool_region"), RollTool::Box),
            (self.tr("piano_roll.tool_length"), RollTool::Length),
            (
                self.tr("piano_roll.tool_erase_region"),
                RollTool::EraseRegion,
            ),
            (self.tr("piano_roll.tool_erase"), RollTool::Erase),
            (self.tr("piano_roll.tool_paint"), RollTool::Paint),
            (self.tr("piano_roll.tool_mute"), RollTool::Mute),
        ];

        let edit_label = tools
            .iter()
            .find(|(_, t)| *t == self.piano_roll.tool)
            .map_or(self.tr("piano_roll.edit_tools"), |(name, _)| *name);
        let row = |id: &'static str| {
            div()
                .id(id)
                .h(px(32.))
                .flex_shrink_0()
                .flex()
                .items_center()
                .gap(px(4.))
                .px_1()
                .overflow_x_scroll()
        };
        let main = row("roll-tools-toolbar")
            .children(
                [
                    ("piano_roll.tool_select", RollTool::Select),
                    ("piano_roll.tool_draw", RollTool::Draw),
                    ("piano_roll.tool_pitch", RollTool::Pitch),
                ]
                .map(|(label, tool)| {
                    self.roll_button(
                        self.tr(label),
                        self.piano_roll.tool == tool,
                        RollAction::Tool(tool),
                        cx,
                    )
                }),
            )
            .child(self.roll_button(
                format!(
                    "{} {}",
                    edit_label,
                    if self.piano_roll.edit_tools {
                        "▴"
                    } else {
                        "▾"
                    }
                ),
                self.piano_roll.edit_tools,
                RollAction::ToggleEdits,
                cx,
            ))
            .child(separator(ds.border))
            .child(self.roll_button(self.tr("quantize.button"), false, RollAction::Quantize, cx))
            .child(self.roll_button("Hay Chord", tab == 4, toggle(4), cx))
            .child(self.roll_button("Hay Arp", tab == 6, toggle(6), cx))
            .when(
                self.timeline
                    .midi_clip
                    .as_ref()
                    .is_some_and(|c| c.drum_target.is_none()),
                |v| {
                    v.child(
                        self.roll_button("Hey Toy", tab == 9, RollAction::ToggleToy, cx)
                            .bg(rgb(if tab == 9 { 0xffd052 } else { 0xffe69d }))
                            .text_color(rgb(0x29243b))
                            .hover(|v| v.bg(rgb(0xffdf7a))),
                    )
                },
            )
            .child(separator(ds.border))
            .child(self.roll_button("−", false, RollAction::GridCoarser, cx))
            .child(self.roll_button(
                self.tr_fmt(
                    "piano_roll.grid",
                    &[(
                        "denom",
                        &self.piano_roll.resolution.denominator().to_string(),
                    )],
                ),
                false,
                RollAction::Form("midi.grid"),
                cx,
            ))
            .child(self.roll_button("+", false, RollAction::GridFiner, cx))
            .child(self.roll_button(
                self.tr_fmt(
                    "piano_roll.note_len",
                    &[(
                        "denom",
                        &self.piano_roll.draw_length.denominator().to_string(),
                    )],
                ),
                false,
                RollAction::ChooseDrawLength,
                cx,
            ))
            .child(self.roll_button(
                self.tr("piano_roll.lane"),
                false,
                RollAction::ChooseLane,
                cx,
            ))
            .child(separator(ds.border))
            .child(self.roll_expression_buttons(cx));
        div()
            .flex_shrink_0()
            .flex()
            .flex_col()
            .bg(rgb(ds.panel))
            .border_b_1()
            .border_color(rgb(ds.border))
            .child(main)
            .when(self.piano_roll.edit_tools, |v| {
                let more = row("roll-edit-toolbar")
                    .bg(rgb(ds.panel_dark))
                    .children(tools.map(|(label, tool)| {
                        self.roll_button(
                            label,
                            self.piano_roll.tool == tool,
                            RollAction::Tool(tool),
                            cx,
                        )
                    }))
                    .child(separator(ds.border))
                    .child(self.roll_button(self.tr("piano_roll.cut"), false, RollAction::Cut, cx))
                    .child(self.roll_button(
                        self.tr("piano_roll.copy"),
                        false,
                        RollAction::Copy,
                        cx,
                    ))
                    .child(self.roll_button(
                        self.tr("piano_roll.paste"),
                        false,
                        RollAction::Paste,
                        cx,
                    ))
                    .child(self.roll_button(
                        self.tr("piano_roll.delete"),
                        false,
                        RollAction::DeleteSelection,
                        cx,
                    ))
                    .child(separator(ds.border))
                    .child(self.roll_button(
                        self.tr("piano_roll.subdivide"),
                        false,
                        RollAction::Subdivide,
                        cx,
                    ))
                    .child(self.roll_button(
                        self.tr("piano_roll.velocity"),
                        false,
                        RollAction::Velocity,
                        cx,
                    ))
                    .child(self.roll_button(
                        self.tr("piano_roll.gate"),
                        false,
                        RollAction::Gate,
                        cx,
                    ))
                    .child(self.roll_button("Legato", false, RollAction::Legato, cx))
                    .child(self.roll_button("Lua…", false, RollAction::Form("midi.script"), cx))
                    .child(self.roll_button("MPE", tab == 5, toggle(5), cx))
                    .child(separator(ds.border))
                    .child(self.render_toolbar_bound_buttons(ToolbarScope::PianoRoll, true, cx))
                    .child(self.roll_button("⚙", false, RollAction::OpenSettings, cx));
                v.child(more)
            })
    }
}

fn separator(color: u32) -> Div {
    div()
        .w(px(1.0))
        .h(px(18.0))
        .mx_1()
        .flex_shrink_0()
        .bg(rgb(color))
}
