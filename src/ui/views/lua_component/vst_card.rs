//! Studio UI-Kit VST3 FX card: `Open GUI`, live `Last Touched` amber knob
//! (for 1-click LFO/Env mapping & MIDI Learn), paged rotary `fx_knob` bank, and Sidechain wing.
use super::{knobs::collect_mod_arcs, sidechain::SidechainDrawerCtx};
use crate::ui::{
    DawApp,
    automation_picker::{VstParamCacheEntry, VstParamCacheKey},
    components::{
        button::{badge_tag, choice_button, choice_control},
        fx_knob::{FxKnobConfig, fx_knob},
        slider::{FractionSet, Reset},
    },
    fx::FxTarget,
};
use elevate::musical::{
    fx::FxId,
    midi_map::MidiBindTarget,
    track::{MASTER_TRACK_ID, TrackId},
    track_automation::AutomationParam,
};
use gpui::{Context, Div, ElementId, FontWeight, MouseButton, div, prelude::*, px, rgb};
use std::rc::Rc;

const AMBER: u32 = 0xf59e0b;
const PAGE_SIZE: usize = 4;

impl DawApp {
    pub(in crate::ui::views) fn render_vst3_fx_controls(
        &self,
        target: FxTarget,
        cx: &mut Context<Self>,
    ) -> Div {
        let id = target.node.unwrap();
        let node = self.fx_node(target).unwrap();
        let track = target.track;
        let ds = &self.ds;

        let touched = self
            .vst_effects
            .instances
            .get(&id)
            .and_then(|eff| eff.editor.last_touched());

        let cache_entry = self.vst_param_cache.get(&VstParamCacheKey::Fx(id));
        let cached_params = match cache_entry {
            Some(VstParamCacheEntry::Loaded(list)) => Some(list.as_slice()),
            _ => None,
        };
        let is_loading = matches!(cache_entry, Some(VstParamCacheEntry::Loading));

        // Top action row: Open GUI + Load/Page controls
        let mut top_row = div()
            .w_full()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(5.0))
            .child(
                choice_control(ds, true, ds.cyan)
                    .id(("vst3-gui-open", id.0 as usize))
                    .h(px(24.0))
                    .px(px(9.0))
                    .text_size(px(10.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Open GUI ↗")
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            if let Err(e) = this.execute_fx_at(target, "fx.parameters") {
                                this.status_message = e;
                            }
                            this.ensure_vst_params_loaded(VstParamCacheKey::Fx(id), cx);
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            );

        if let Some(params) = cached_params {
            let pages = params.len().div_ceil(PAGE_SIZE).max(1);
            let cur_page = self
                .fx
                .vst_param_page
                .get(&id)
                .copied()
                .unwrap_or(0)
                .min(pages - 1);
            if pages > 1 {
                top_row = top_row.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(3.0))
                        .child(
                            choice_button(ds, "‹", false, ds.accent)
                                .id(("vst3-pg-prev", id.0 as usize))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _, _, cx| {
                                        let next = if cur_page == 0 {
                                            pages - 1
                                        } else {
                                            cur_page - 1
                                        };
                                        this.fx.vst_param_page.insert(id, next);
                                        cx.stop_propagation();
                                        cx.notify();
                                    }),
                                ),
                        )
                        .child(
                            div()
                                .font_family("monospace")
                                .text_size(px(9.0))
                                .text_color(rgb(ds.muted))
                                .child(format!("{}/{pages}", cur_page + 1)),
                        )
                        .child(
                            choice_button(ds, "›", false, ds.accent)
                                .id(("vst3-pg-next", id.0 as usize))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _, _, cx| {
                                        let next = (cur_page + 1) % pages;
                                        this.fx.vst_param_page.insert(id, next);
                                        cx.stop_propagation();
                                        cx.notify();
                                    }),
                                ),
                        ),
                );
            }
        } else {
            let load_lbl = if is_loading {
                "Loading…"
            } else {
                "Load Knobs"
            };
            top_row = top_row.child(
                choice_button(ds, load_lbl, false, ds.accent)
                    .id(("vst3-load-knobs", id.0 as usize))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.ensure_vst_params_loaded(VstParamCacheKey::Fx(id), cx);
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            );
        }

        // Knobs area: Last Touched (amber) + up to 4 paged parameters
        let mut knobs_row = div()
            .flex_1()
            .w_full()
            .flex()
            .items_center()
            .flex_wrap()
            .gap(px(6.0));

        let mut shown_id = None;
        if let Some(t) = &touched {
            shown_id = Some(t.id);
            let frac = self
                .fx
                .vst_knob_overrides
                .get(&(id, t.id))
                .copied()
                .unwrap_or(t.normalized as f32)
                .clamp(0.0, 1.0);
            knobs_row = knobs_row.child(self.render_vst3_param_knob(
                track,
                id,
                t.id,
                &t.title,
                frac,
                t.normalized as f32,
                AMBER,
                cx,
            ));
        }

        if let Some(params) = cached_params {
            let pages = params.len().div_ceil(PAGE_SIZE).max(1);
            let cur_page = self
                .fx
                .vst_param_page
                .get(&id)
                .copied()
                .unwrap_or(0)
                .min(pages - 1);
            let start = cur_page * PAGE_SIZE;
            for info in params.iter().skip(start).take(PAGE_SIZE) {
                if Some(info.id) == shown_id {
                    continue;
                }
                let frac = self
                    .fx
                    .vst_knob_overrides
                    .get(&(id, info.id))
                    .copied()
                    .unwrap_or(info.normalized as f32)
                    .clamp(0.0, 1.0);
                knobs_row = knobs_row.child(self.render_vst3_param_knob(
                    track,
                    id,
                    info.id,
                    &info.title,
                    frac,
                    info.normalized as f32,
                    ds.cyan,
                    cx,
                ));
            }
        } else if touched.is_none() {
            knobs_row = knobs_row.child(div().text_size(px(10.0)).text_color(rgb(ds.muted)).child(
                "Touch any control in the VST3 GUI or click Load Knobs to map LFO / Env / MIDI.",
            ));
        }

        let footer_hint = if let Some(t) = &touched {
            badge_tag(ds, format!("Last: {}", t.title), AMBER)
        } else {
            badge_tag(ds, "VST3 · Aux #2", ds.muted)
        };

        let main_col = div()
            .flex_1()
            .min_w(px(230.0))
            .flex()
            .flex_col()
            .justify_between()
            .gap(px(6.0))
            .child(top_row)
            .child(knobs_row)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(footer_hint),
            );

        let mut panel = div()
            .p(px(8.0))
            .h_full()
            .flex()
            .flex_row()
            .items_stretch()
            .gap(px(8.0))
            .bg(rgb(ds.panel_dark))
            .child(main_col);

        if track != MASTER_TRACK_ID {
            panel = panel.child(self.render_sidechain_drawer(
                SidechainDrawerCtx {
                    track,
                    fx_id: id,
                    current: node.sidechain,
                    title: "SIDECHAIN · VST3 AUX",
                    is_comp: false,
                    parameters: None,
                    sc_controls: &[],
                },
                cx,
            ));
        }
        panel
    }

    #[allow(clippy::too_many_arguments)]
    fn render_vst3_param_knob(
        &self,
        track: TrackId,
        fx_id: FxId,
        param_id: u32,
        title: &str,
        frac: f32,
        default_frac: f32,
        color: u32,
        cx: &mut Context<Self>,
    ) -> Div {
        let ds = &self.ds;
        let mods = collect_mod_arcs(self, ds, track, fx_id, param_id, frac);
        let armed = self.lfo_map_armed();
        let short_lbl: String = title.chars().take(10).collect();

        let on_set: FractionSet = Rc::new(cx.listener(move |this, &f: &f32, _, cx| {
            if this.lfo_map_armed() {
                this.complete_lfo_map(
                    track,
                    AutomationParam::FxParam {
                        fx: fx_id,
                        param: param_id,
                    },
                );
                cx.notify();
                return;
            }
            if this.midi_mapper.learn_mode() {
                this.arm_midi_learn(MidiBindTarget::FxParam {
                    track,
                    fx: fx_id,
                    param: param_id,
                });
                cx.notify();
                return;
            }
            let clamped = f.clamp(0.0, 1.0);
            this.fx
                .vst_knob_overrides
                .insert((fx_id, param_id), clamped);
            if let Some(effect) = this.vst_effects.instances.get(&fx_id) {
                effect.editor.set_parameter(param_id, f64::from(clamped));
            }
            cx.notify();
        }));

        let on_reset: Reset = Rc::new(cx.listener(move |this, _: &(), _, cx| {
            let clamped = default_frac.clamp(0.0, 1.0);
            this.fx
                .vst_knob_overrides
                .insert((fx_id, param_id), clamped);
            if let Some(effect) = this.vst_effects.instances.get(&fx_id) {
                effect.editor.set_parameter(param_id, f64::from(clamped));
            }
            cx.notify();
        }));

        div().child(fx_knob(
            ds,
            FxKnobConfig {
                id: ElementId::from(("vst3-fx-knob", fx_id.0 as usize * 4096 + param_id as usize)),
                label: short_lbl.into(),
                value_text: format!("{:.0}%", frac * 100.0),
                fraction: frac,
                bipolar: false,
                color,
                width: 56.0,
                diameter: 28.0,
                map_armed: armed,
                mods: &mods,
            },
            on_set,
            on_reset,
        ))
    }
}
