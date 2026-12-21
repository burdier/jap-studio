//! Studio UI-Kit VST3 FX card: `Open GUI`, live `Last Touched` amber knob
//! (for 1-click LFO/Env mapping & MIDI Learn), paged rotary `fx_knob` bank, and Sidechain wing.
use super::{knobs::collect_mod_arcs, sidechain::SidechainDrawerCtx};
use crate::ui::{
    DawApp,
    automation_picker::{VstParamCacheEntry, VstParamCacheKey},
    components::{
        button::{badge_tag, choice_button, choice_control},
        device_layout::{
            ChoiceStepperConfig, DEVICE_KNOB_D, DEVICE_KNOB_W, StepCallback, choice_stepper,
            device_knob_grid, device_mode_row, device_split_body, device_stack_body,
        },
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

        let mut top_row = device_mode_row(ds).justify_between().child(
            choice_control(ds, true, ds.cyan)
                .id(("vst3-gui-open", id.0 as usize))
                .h(px(19.0))
                .px(px(7.0))
                .text_size(px(9.5))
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
                let on_prev: StepCallback = Rc::new(cx.listener(move |this, _, _, cx| {
                    let next = if cur_page == 0 {
                        pages - 1
                    } else {
                        cur_page - 1
                    };
                    this.fx.vst_param_page.insert(id, next);
                    cx.stop_propagation();
                    cx.notify();
                }));
                let on_next: StepCallback = Rc::new(cx.listener(move |this, _, _, cx| {
                    let next = (cur_page + 1) % pages;
                    this.fx.vst_param_page.insert(id, next);
                    cx.stop_propagation();
                    cx.notify();
                }));
                top_row = top_row.child(choice_stepper(
                    ds,
                    ChoiceStepperConfig {
                        id: ElementId::from(("vst3-pg", id.0 as usize)),
                        prefix: None,
                        value: format!("{}/{pages}", cur_page + 1).into(),
                        tooltip: Some("Parameter bank (L-click next / R-click prev)".into()),
                        active: false,
                        accent: ds.accent,
                        max_val_w: 44.0,
                    },
                    on_prev,
                    on_next.clone(),
                    on_next,
                ));
            }
        } else {
            let load_lbl = if is_loading { "Loading…" } else { "Knobs" };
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

        let mut knobs_row = device_knob_grid();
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
            knobs_row = knobs_row.child(
                div()
                    .text_size(px(9.5))
                    .text_color(rgb(ds.muted))
                    .child("Touch a VST3 knob or click Knobs to map LFO / Env / MIDI."),
            );
        }

        let effect = self.vst_effects.instances.get(&id);
        let status_badge = if let Some(t) = &touched {
            badge_tag(ds, format!("Last: {}", t.title), AMBER)
        } else {
            let label = effect.map_or_else(
                || "Ports unavailable".to_owned(),
                |fx| {
                    let [inputs, outputs] = &fx.buses;
                    let channels = |buses: &[crate::audio::vst3::Bus]| {
                        buses
                            .iter()
                            .filter(|b| !b.auxiliary && !b.sidechain)
                            .map(|b| usize::from(b.channels))
                            .sum::<usize>()
                    };
                    let mut label = format!("{} in · {} out", channels(inputs), channels(outputs));
                    for (buses, dir) in [(inputs, "in"), (outputs, "out")] {
                        let count = buses.iter().filter(|b| b.auxiliary && !b.sidechain).count();
                        if count > 0 {
                            label.push_str(&format!(" · Aux {dir} ×{count}"));
                        }
                    }
                    label
                },
            );
            badge_tag(ds, label, ds.muted)
        };

        let sc_open = self.fx.sidechain_open.contains(&id);
        let sc_drawer = (track != MASTER_TRACK_ID && effect.is_some_and(|fx| fx.has_sidechain()))
            .then(|| {
                self.render_sidechain_drawer(
                    SidechainDrawerCtx {
                        track,
                        fx_id: id,
                        current: node.sidechain,
                        title: "SIDECHAIN · VST3",
                        is_comp: false,
                        parameters: None,
                        sc_controls: &[],
                    },
                    cx,
                )
            });

        let mut main_col = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .justify_start()
            .gap(px(4.0))
            .child(top_row)
            .child(knobs_row)
            .child(div().flex().items_center().child(status_badge));

        if sc_open && let Some(drawer) = sc_drawer {
            device_split_body(ds).child(main_col).child(drawer)
        } else {
            if let Some(drawer) = sc_drawer {
                main_col = main_col.child(drawer);
            }
            device_stack_body(ds).child(main_col)
        }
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
        let short_lbl: String = title.chars().take(9).collect();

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
                id: ElementId::Name(format!("vst3-fx-knob-{}-{param_id}", fx_id.0).into()),
                label: short_lbl.into(),
                value_text: format!("{:.0}%", frac * 100.0),
                fraction: frac,
                bipolar: false,
                color,
                width: DEVICE_KNOB_W,
                diameter: DEVICE_KNOB_D,
                map_armed: armed,
                mods: &mods,
            },
            on_set,
            on_reset,
        ))
    }
}
