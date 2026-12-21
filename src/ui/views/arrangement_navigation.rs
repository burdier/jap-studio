//! Ableton Live-style Locators, Time Region, and Loop Brace bar.
use crate::ui::{
    DawApp,
    components::modal::{ModalClose, modal_backdrop},
    timeline::{MarkerEdit, TimelineArea, loop_beats},
};
use elevate::musical::time::PPQ;
use gpui::{
    Context, Div, MouseButton, MouseDownEvent, Window,
    component::{
        Sizable,
        button::{Button, ButtonVariants},
        input::{Input, InputState},
        tooltip::Tooltip,
    },
    div,
    prelude::*,
    px, rgb, rgba,
};
use std::rc::Rc;

impl DawApp {
    pub(super) fn render_arrangement_navigation(&self, cx: &mut Context<Self>) -> Div {
        let ds = &self.ds;
        let (first, scale, width) = self.timeline.navigation_view();
        let x_at = |tick: i64| (tick as f64 / PPQ as f64 - first) * scale;
        let markers = &self.timeline.navigation.markers;
        let first_tick = (first * PPQ as f64).ceil() as i64;
        let visible_markers = markers
            .range(first_tick..)
            .take_while(|&(&tick, _)| x_at(tick) < width);
        let loop_region = self.timeline.visible_loop();
        let time_sel = self.timeline.visible_time_selection();
        let header_bg = ds.arrangement_header();

        let lane = div()
            .id("arrangement-marker-lane")
            .relative()
            .w_full()
            .h_full()
            .overflow_hidden()
            .bg(rgb(header_bg))
            .cursor(gpui::CursorStyle::IBeam)
            .tooltip(|window, cx| {
                Tooltip::new(
                    "Drag: select region · Double-click: add Locator · Ctrl+I: Insert bars · Ctrl+L: Loop · Ctrl+Shift+D: Duplicate time",
                )
                .build(window, cx)
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, window, cx| {
                    if event.click_count == 2 {
                        let beat = this.timeline.ruler_beat(event.position);
                        this.edit_arrangement_marker(beat, window, cx);
                    } else {
                        this.timeline
                            .begin_region_drag(event.position, event.modifiers.shift);
                    }
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, _, _, cx| {
                    this.timeline.time_selection = None;
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            // Highlight of the selected time region
            .when_some(time_sel, |lane, (start, end)| {
                let (left, right) = (x_at(start), x_at(end));
                let visible_left = left.max(0.);
                let visible_right = right.min(width);
                lane.when(visible_right > visible_left, |lane| {
                    lane.child(
                        div()
                            .absolute()
                            .left(px(visible_left as f32))
                            .top_0()
                            .bottom_0()
                            .w(px((visible_right - visible_left) as f32))
                            .bg(rgba((ds.accent << 8) | 0x2a))
                            .when(left >= 0., |r| r.border_l_2())
                            .when(right <= width, |r| r.border_r_2())
                            .border_color(rgba((ds.accent << 8) | 0xcc)),
                    )
                })
            })
            // Ableton-style Loop Brace (bottom strip with end brackets)
            .when_some(loop_region, |lane, (start, end)| {
                let (left, right) = (x_at(start), x_at(end));
                let visible_left = left.max(0.);
                let visible_right = right.min(width);
                lane.when(visible_right > visible_left, |lane| {
                    let active = self.audio_loop.is_some()
                        || loop_region != self.timeline.navigation.loop_region;
                    let color = if active { ds.cyan } else { ds.muted };
                    let w = (visible_right - visible_left) as f32;
                    lane.child(
                        div()
                            .id("arrangement-loop-brace")
                            .absolute()
                            .left(px(visible_left as f32))
                            .bottom(px(1.))
                            .h(px(10.))
                            .w(px(w))
                            .cursor(gpui::CursorStyle::OpenHand)
                            .bg(rgba((color << 8) | if active { 0x44 } else { 0x20 }))
                            .border_t_2()
                            .border_color(rgb(color))
                            .tooltip(|window, cx| {
                                Tooltip::new(
                                    "Loop Brace · Drag ends or center · Right-click: remove loop",
                                )
                                .build(window, cx)
                            })
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                                    this.timeline.time_selection = Some((start, end));
                                    this.timeline
                                        .begin_loop_drag(event.position, event.modifiers.shift);
                                    cx.stop_propagation();
                                    cx.notify();
                                }),
                            )
                            .on_mouse_down(
                                MouseButton::Right,
                                cx.listener(|this, _, _, cx| {
                                    if let Err(error) = this.set_audio_loop(None) {
                                        this.status_message = error;
                                    } else {
                                        this.timeline.navigation.loop_region = None;
                                    }
                                    cx.stop_propagation();
                                    cx.notify();
                                }),
                            )
                            // Left bracket
                            .when(left >= 0., |brace| {
                                brace.child(
                                    div()
                                        .absolute()
                                        .left_0()
                                        .top_0()
                                        .bottom_0()
                                        .w(px(5.))
                                        .bg(rgb(color)),
                                )
                            })
                            // Right bracket
                            .when(right <= width, |brace| {
                                brace.child(
                                    div()
                                        .absolute()
                                        .right_0()
                                        .top_0()
                                        .bottom_0()
                                        .w(px(5.))
                                        .bg(rgb(color)),
                                )
                            }),
                    )
                })
            })
            // Ableton-style flag Locators in the top half
            .children(visible_markers.map(|(&tick, name)| {
                let x = x_at(tick);
                let next = self
                    .timeline
                    .navigation
                    .markers
                    .range((std::ops::Bound::Excluded(tick), std::ops::Bound::Unbounded))
                    .next()
                    .map_or(width, |(&next, _)| x_at(next).min(width));
                div()
                    .id(("arrangement-marker", tick as usize))
                    .absolute()
                    .left(px(x as f32))
                    .top(px(1.))
                    .h(px(14.))
                    .max_w(px((next - x - 3.).max(10.) as f32))
                    .flex()
                    .items_center()
                    .gap(px(3.))
                    .pr(px(5.))
                    .overflow_hidden()
                    .rounded_r(px(2.))
                    .bg(rgba((ds.warning << 8) | 0x30))
                    .border_l_2()
                    .border_color(rgb(ds.warning))
                    .hover(|marker| marker.bg(rgba((ds.warning << 8) | 0x55)))
                    .text_size(px(9.5))
                    .text_color(rgb(ds.text))
                    .cursor_pointer()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _: &MouseDownEvent, _, cx| {
                            if let Err(error) = this.seek_audio(tick as f64 / PPQ as f64) {
                                this.status_message = error;
                            }
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    )
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |this, _, window, cx| {
                            this.edit_arrangement_marker(tick as f64 / PPQ as f64, window, cx);
                            cx.stop_propagation();
                        }),
                    )
                    .child(
                        div()
                            .pl(px(2.))
                            .text_size(px(8.5))
                            .text_color(rgb(ds.warning))
                            .child("▸"),
                    )
                    .child(div().truncate().child(name.clone()))
            }));

        div()
            .h(px(26.))
            .flex()
            .flex_shrink_0()
            .text_size(px(ds.font_size_xs))
            .child(
                div()
                    .w(px(ds.track_header_width))
                    .h_full()
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .overflow_hidden()
                    .bg(rgb(header_bg))
                    .rounded_tl(px(ds.radius_lg))
                    .border_t_1()
                    .border_x_1()
                    .border_color(rgb(ds.frame_border()))
                    .child(self.arrangement_tools(cx)),
            )
            .child(
                div()
                    .w(px(7.))
                    .h_full()
                    .flex_shrink_0()
                    .bg(rgb(ds.gutter_color())),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .rounded_tr(px(ds.radius_lg))
                    .border_t_1()
                    .border_x_1()
                    .border_color(rgb(ds.frame_border()))
                    .overflow_hidden()
                    .on_scroll(cx.listener(|this, event, _, cx| {
                        this.timeline.scroll(event, TimelineArea::Ruler);
                        cx.stop_propagation();
                        cx.notify();
                    }))
                    .on_pinch(cx.listener(|this, event, _, cx| {
                        this.timeline.pinch(event, TimelineArea::Ruler);
                        cx.stop_propagation();
                        cx.notify();
                    }))
                    .child(lane),
            )
    }

    pub(super) fn arrangement_automation_strip(&self, cx: &mut Context<Self>) -> Div {
        let ds = &self.ds;
        let active_track_id = self.tracks.get(self.cursor_row).map(|t| t.id);
        let auto_param = active_track_id
            .map(|id| self.timeline.active_automation_param(id))
            .unwrap_or(self.timeline.automation_param);
        let auto_label = active_track_id
            .map(|id| self.automation_param_label_for_track(id, auto_param))
            .unwrap_or_else(|| self.automation_param_label(auto_param));
        let last_vst_auto = self.last_touched_vst_automation_preview();
        let selected_track_has_auto =
            active_track_id.is_some_and(|id| self.timeline.automation.has_points(id, auto_param));
        let auto_color = match auto_param {
            elevate::musical::track_automation::AutomationParam::Volume => ds.warning,
            elevate::musical::track_automation::AutomationParam::Pan => ds.cyan,
            elevate::musical::track_automation::AutomationParam::Send(_) => ds.success,
            elevate::musical::track_automation::AutomationParam::FxParam { .. } => ds.accent,
            elevate::musical::track_automation::AutomationParam::InstrumentParam(_) => 0xa78bfa,
        };
        let row = div()
            .flex()
            .items_center()
            .flex_shrink_0()
            .gap(px(5.))
            .h(px(28.))
            .px(px(7.))
            .overflow_hidden()
            .bg(rgb(ds.arrangement_header()))
            .text_size(px(ds.caption()))
            .child(div().text_color(rgb(ds.muted)).child("Automation"));
        let tip_picker = format!(
            "Choose component and parameter (Mixer, VST3, FX, and native) · Current: {auto_label}"
        );
        row.child(
            div()
                .id("arrangement-automation-param")
                .max_w(px(260.))
                .px(px(6.))
                .py(px(2.))
                .rounded(px(3.))
                .bg(rgba((auto_color << 8) | 0x1e))
                .border_1()
                .border_color(rgba((auto_color << 8) | 0x88))
                .hover(|b| b.bg(rgba((auto_color << 8) | 0x36)))
                .flex()
                .items_center()
                .gap(px(4.))
                .text_size(px(ds.caption()))
                .text_color(rgb(ds.text))
                .cursor_pointer()
                .tooltip(move |window, cx| Tooltip::new(tip_picker.clone()).build(window, cx))
                .child(div().min_w_0().truncate().child(auto_label.clone()))
                .child(div().flex_shrink_0().text_color(rgb(auto_color)).child("▾"))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, event: &MouseDownEvent, window, cx| {
                        this.open_automation_picker(this.cursor_row, event.position, window, cx);
                        cx.stop_propagation();
                    }),
                )
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(|this, _, _, cx| {
                        this.cycle_automation_param();
                        cx.stop_propagation();
                        cx.notify();
                    }),
                ),
        )
        .when_some(last_vst_auto, |row, vst_label| {
            let tip = format!("Automate last touched VST3 parameter: {vst_label}");
            row.child(
                div()
                    .id("arrangement-automation-vst")
                    .px(px(5.))
                    .py(px(2.))
                    .rounded(px(3.))
                    .bg(rgba((ds.accent << 8) | 0x1f))
                    .border_1()
                    .border_color(rgba((ds.accent << 8) | 0x77))
                    .hover(|b| b.bg(rgba((ds.accent << 8) | 0x38)))
                    .text_size(px(ds.caption()))
                    .text_color(rgb(ds.text))
                    .cursor_pointer()
                    .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
                    .child("+ Last VST3")
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.automate_last_touched_vst();
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            )
        })
        .when(selected_track_has_auto, |row| {
            row.child(
                div()
                    .id("arrangement-automation-clear")
                    .px(px(4.))
                    .py(px(2.))
                    .rounded(px(3.))
                    .bg(rgba((ds.danger << 8) | 0x22))
                    .hover(|b| b.bg(rgba((ds.danger << 8) | 0x45)))
                    .text_size(px(ds.caption()))
                    .text_color(rgb(ds.danger))
                    .cursor_pointer()
                    .tooltip(|window, cx| {
                        Tooltip::new("Clear automation on the selected track").build(window, cx)
                    })
                    .child("Clear")
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.clear_selected_track_automation();
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            )
        })
    }

    pub(in crate::ui) fn automation_param_label(
        &self,
        param: elevate::musical::track_automation::AutomationParam,
    ) -> String {
        if let Some(track) = self.tracks.get(self.cursor_row) {
            return self.automation_param_label_for_track(track.id, param);
        }
        param.short_label()
    }

    pub(in crate::ui) fn available_automation_params(
        &self,
        track_index: usize,
    ) -> Vec<(elevate::musical::track_automation::AutomationParam, String)> {
        let components = self.automation_components_for_track(track_index);
        let Some(track) = self.tracks.get(track_index) else {
            return vec![
                (
                    elevate::musical::track_automation::AutomationParam::Volume,
                    "Vol".into(),
                ),
                (
                    elevate::musical::track_automation::AutomationParam::Pan,
                    "Pan".into(),
                ),
            ];
        };
        let mut out = Vec::new();
        for comp in components {
            let (entries, _) = self.automation_params_for_component(track_index, &comp.id);
            for entry in entries {
                if !out.iter().any(|(existing, _)| *existing == entry.param) {
                    let label = self.automation_param_label_for_track(track.id, entry.param);
                    out.push((entry.param, label));
                }
            }
        }
        out
    }

    pub(in crate::ui) fn cycle_automation_param(&mut self) {
        let candidates = self.available_automation_params(self.cursor_row);
        let current = self
            .tracks
            .get(self.cursor_row)
            .map(|t| self.timeline.active_automation_param(t.id))
            .unwrap_or(self.timeline.automation_param);
        if candidates.is_empty() {
            self.set_automation_param(current.toggle());
            return;
        }
        let next = candidates
            .iter()
            .position(|(p, _)| *p == current)
            .map(|idx| candidates[(idx + 1) % candidates.len()].0)
            .unwrap_or(candidates[0].0);
        self.set_automation_param(next);
    }

    fn last_touched_vst_automation_preview(&self) -> Option<String> {
        let (target, label) = self.last_touched_vst_target()?;
        let active = self
            .tracks
            .get(self.cursor_row)
            .map(|t| self.timeline.active_automation_param(t.id))
            .unwrap_or(self.timeline.automation_param);
        let already_selected = match target {
            elevate::musical::midi_map::MidiBindTarget::VstInstrumentParam { param, .. } => {
                active
                    == elevate::musical::track_automation::AutomationParam::InstrumentParam(param)
            }
            elevate::musical::midi_map::MidiBindTarget::FxParam { fx, param, .. } => {
                active == elevate::musical::track_automation::AutomationParam::FxParam { fx, param }
            }
            _ => false,
        };
        (!already_selected).then_some(label)
    }

    pub(in crate::ui) fn automate_last_touched_vst(&mut self) {
        use elevate::musical::{midi_map::MidiBindTarget, track_automation::AutomationParam};
        let Some((target, label)) = self.last_touched_vst_target() else {
            self.status_message =
                "Move a knob inside a VST3 plugin first before automating it".into();
            return;
        };
        match target {
            MidiBindTarget::VstInstrumentParam { instrument, param } => {
                let track_id = self
                    .tracks
                    .iter()
                    .position(|t| t.instrument == Some(instrument))
                    .map(|idx| {
                        self.select_track(idx, false, false);
                        self.tracks[idx].id
                    });
                self.center_view = crate::ui::CenterView::Arrangement;
                if let Some(tid) = track_id {
                    self.timeline
                        .set_track_automation_param(tid, AutomationParam::InstrumentParam(param));
                } else {
                    self.timeline.automation_param = AutomationParam::InstrumentParam(param);
                }
                self.timeline.automation_mode = true;
                self.timeline.region_tool = false;
                self.exit_paint_sample();
                self.status_message =
                    format!("⚡ Automation ready: {label} · click on the track to draw the curve");
            }
            MidiBindTarget::FxParam { track, fx, param } => {
                if let Some(idx) = self.tracks.iter().position(|t| t.id == track) {
                    self.select_track(idx, false, false);
                }
                self.center_view = crate::ui::CenterView::Arrangement;
                self.timeline
                    .set_track_automation_param(track, AutomationParam::FxParam { fx, param });
                self.timeline.automation_mode = true;
                self.timeline.region_tool = false;
                self.exit_paint_sample();
                self.status_message =
                    format!("⚡ Automation ready: {label} · click on the track to draw the curve");
            }
            _ => {}
        }
    }

    pub(in crate::ui) fn toggle_automation_mode(&mut self) {
        self.timeline.automation_mode = !self.timeline.automation_mode;
        if self.timeline.automation_mode {
            self.timeline.region_tool = false;
            self.paint_sample.active = false;
            self.paint_sample.stroke = None;
            self.timeline.paint_preview = None;
            let active_label = self
                .tracks
                .get(self.cursor_row)
                .map(|t| {
                    let p = self.timeline.active_automation_param(t.id);
                    self.automation_param_label_for_track(t.id, p)
                })
                .unwrap_or_else(|| self.automation_param_label(self.timeline.automation_param));
            self.status_message = format!(
                "Automation {active_label} active · click the ▾ selector to choose component/parameter"
            );
        } else {
            self.timeline.end_automation_drag();
            self.status_message = "Automation Mode disabled".into();
        }
    }

    pub(in crate::ui) fn set_automation_param(
        &mut self,
        param: elevate::musical::track_automation::AutomationParam,
    ) {
        if let Some(track_id) = self.tracks.get(self.cursor_row).map(|t| t.id) {
            self.timeline.set_track_automation_param(track_id, param);
        } else {
            self.timeline.automation_param = param;
        }
        self.timeline.automation_mode = true;
        self.timeline.region_tool = false;
        self.paint_sample.active = false;
        self.paint_sample.stroke = None;
        self.timeline.paint_preview = None;
        self.status_message = format!(
            "Automation: {} · click on the track to draw the curve",
            self.automation_param_label(param)
        );
    }

    pub(in crate::ui) fn clear_selected_track_automation(&mut self) {
        let Some(track) = self.tracks.get(self.cursor_row) else {
            return;
        };
        let id = track.id;
        let param = self.timeline.active_automation_param(id);
        self.clear_automation_lane_for_track(id, param);
    }

    /// Ableton-style Ctrl+L: fits the Loop Brace to the selected region or clips and toggles looping.
    pub(in crate::ui) fn toggle_loop_from_selection(&mut self) {
        let Some(range_ticks) = self.timeline.active_region_ticks() else {
            self.toggle_audio_loop();
            return;
        };
        let beats = loop_beats(range_ticks);
        let already_same = self.loop_matches_selection(range_ticks);
        let next = if already_same { None } else { Some(beats) };
        if let Err(error) = self.set_audio_loop(next) {
            self.status_message = error;
        }
    }

    /// Ableton-style Ctrl+Shift+D: duplicates time in the active region, shifting everything after it.
    pub(in crate::ui) fn duplicate_arrangement_time(&mut self) {
        let Some(range_ticks) = self.timeline.active_region_ticks() else {
            self.status_message =
                "Select a region or clips to duplicate time (Ctrl+Shift+D)".into();
            return;
        };
        let (start, end) = loop_beats(range_ticks);
        self.timeline.end_clip_drag();
        let cloned = self.timeline.duplicate_time(start, end);
        self.publish_clip_edit();
        self.refresh_project_dirty();
        self.status_message = format!(
            "Time duplicated ({:.2}–{:.2} beats · {cloned} clips cloned)",
            start, end
        );
    }

    /// Ableton-style Ctrl+Shift+Delete: deletes time in the region and ripples everything after it.
    pub(in crate::ui) fn delete_arrangement_time(&mut self) {
        let Some(range_ticks) = self.timeline.active_region_ticks() else {
            self.status_message = "Select a region to delete time (Ctrl+Shift+Delete)".into();
            return;
        };
        let (start, end) = loop_beats(range_ticks);
        self.timeline.end_clip_drag();
        let affected = self.timeline.delete_time(start, end);
        self.sync_roll_cursor_from_timeline();
        self.publish_clip_edit();
        self.refresh_project_dirty();
        self.status_message = format!(
            "Time deleted ({:.2}–{:.2} beats · {affected} clips adjusted)",
            start, end
        );
    }

    pub(in crate::ui) fn edit_arrangement_marker(
        &mut self,
        beat: f64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let tick = (beat * PPQ as f64).round() as i64;
        let label = self
            .timeline
            .navigation
            .markers
            .get(&tick)
            .cloned()
            .unwrap_or_else(|| format!("Bar {}", self.timeline.meter.bar_at(beat)));
        let field = cx.new(|cx| InputState::new(window, cx).default_value(label));
        field.update(cx, |field, cx| {
            field.focus(window, cx);
            field.select_all(window, cx);
        });
        self.timeline.marker_edit = Some(MarkerEdit { tick, field });
        cx.notify();
    }

    fn close_arrangement_marker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.timeline.marker_edit = None;
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    fn apply_arrangement_marker(
        &mut self,
        remove: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(edit) = &self.timeline.marker_edit else {
            return;
        };
        if remove {
            self.timeline.navigation.markers.remove(&edit.tick);
        } else {
            let label = edit.field.read(cx).value();
            let label = label.trim();
            if label.is_empty() {
                return;
            }
            self.timeline
                .navigation
                .markers
                .insert(edit.tick, label.chars().take(80).collect());
        }
        self.refresh_project_dirty();
        self.close_arrangement_marker(window, cx);
    }

    pub(in crate::ui) fn finish_arrangement_loop(
        &mut self,
        position: gpui::Point<gpui::Pixels>,
    ) -> bool {
        if !self.timeline.move_loop_drag(position) {
            return false;
        }
        if let Some(range) = self.timeline.finish_loop_drag() {
            match self.set_audio_loop(Some(loop_beats(range))) {
                Ok(()) => self.timeline.time_selection = Some(range),
                Err(error) => self.status_message = error,
            }
        }
        true
    }

    pub(in crate::ui) fn finish_arrangement_region(
        &mut self,
        position: gpui::Point<gpui::Pixels>,
    ) -> bool {
        if !self.timeline.move_region_drag(position) {
            return false;
        }
        let seek = self.timeline.pending_ruler_seek();
        if let Some(Some(range)) = self.timeline.finish_region_drag() {
            self.sync_roll_cursor_from_timeline();
            let (a, b) = loop_beats(range);
            self.status_message = format!(
                "Region: {a:.2}–{b:.2} beats · Ctrl+L loop · Ctrl+Shift+D duplicate · Ctrl+Shift+Del delete time"
            );
        } else if let Some(beat) = seek
            && let Err(error) = self.seek_audio(beat)
        {
            self.status_message = error;
        }
        true
    }

    pub(in crate::ui) fn arrangement_marker_key(
        &mut self,
        event: &gpui::KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.timeline.marker_edit.is_none() {
            return false;
        }
        match event.keystroke.key.as_str() {
            "escape" => self.close_arrangement_marker(window, cx),
            "enter" => self.apply_arrangement_marker(false, window, cx),
            _ => return true,
        }
        cx.stop_propagation();
        true
    }

    pub(in crate::ui) fn render_arrangement_marker_editor(
        &self,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let edit = self.timeline.marker_edit.as_ref()?;
        let exists = self.timeline.navigation.markers.contains_key(&edit.tick);
        let close: ModalClose = Rc::new(cx.listener(|this, _, window, cx| {
            this.close_arrangement_marker(window, cx);
            cx.stop_propagation();
        }));
        let card = div()
            .w(px(362.))
            .max_w(gpui::relative(0.92))
            .p_4()
            .rounded(px(self.ds.radius_lg))
            .bg(rgb(self.ds.panel_dark))
            .flex()
            .flex_col()
            .gap_3()
            .child(div().text_lg().child(if exists {
                "Edit Locator"
            } else {
                "New Locator"
            }))
            .child(Input::new(&edit.field).w_full().aria_label("Locator name"))
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .when(exists, |row| {
                        row.child(
                            Button::new("delete-arrangement-marker")
                                .small()
                                .ghost()
                                .label("Delete")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.apply_arrangement_marker(true, window, cx);
                                })),
                        )
                    })
                    .child(
                        Button::new("close-arrangement-marker")
                            .small()
                            .label("Cancel")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.close_arrangement_marker(window, cx)
                            })),
                    )
                    .child(
                        Button::new("save-arrangement-marker")
                            .small()
                            .primary()
                            .label("Save")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.apply_arrangement_marker(false, window, cx)
                            })),
                    ),
            );
        Some(modal_backdrop(0x05070bd9, close, card))
    }
}
