//! Synth window host: Vital-inspired header, presets browser, Voice / Matrix / Stage tabs, and keyboard.
use super::synth_control::{ControlFace, VoiceControl};
use crate::ui::{
    DawApp,
    components::{
        button::pill_button,
        keyboard::{NotePress, midi_keyboard},
    },
    synth::{LabTab, PresetCategory, PresetSource, SynthTab},
};
use elevate::devices::lab440;
use elevate::devices::synth::{
    EnvelopeMode, FACTORY_PRESETS, ModSource, ModTarget, RoomKind, cc, param, vital_factory_presets,
};
use gpui::{
    Bounds, Context, Corners, Edges, FontWeight, IntoElement, MouseButton, canvas, div, fill,
    point, prelude::*, px, quad, rgb, rgba, size,
};
use std::rc::Rc;

impl DawApp {
    pub(in crate::ui) fn render_synth(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        self.render_synth_host(false, cx)
    }

    pub(super) fn render_synth_host(
        &self,
        rack: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let ds = &self.ds;
        let params = &self.synth.params;
        let active_notes = self.synth.active_note_count();
        let last_vel = self.synth.last_velocity;
        let tab = self.synth_ui.tab;
        let lab = params.engine == elevate::devices::synth::SynthEngineKind::Lab440;
        let page = self.synth_ui.lab_tab;

        let active_routes = params
            .voice
            .matrix
            .iter()
            .filter(|s| {
                s.source != ModSource::None && s.target != ModTarget::None && s.amount.abs() > 0.005
            })
            .count();

        let preset_category = if lab {
            lab440::NAMES
                .iter()
                .position(|name| *name == params.preset_name)
                .map(|i| lab440::category(i).split(" ·").next().unwrap_or("Lab 440"))
                .or_else(|| {
                    super::lab_pages::BANK
                        .get(self.synth_ui.lab_page)
                        .filter(|p| p.name == params.preset_name)
                        .map(|p| p.group.as_str())
                })
        } else {
            FACTORY_PRESETS
                .iter()
                .find(|p| p.name.eq_ignore_ascii_case(&params.preset_name))
                .map(|p| p.category)
                .or_else(|| {
                    vital_factory_presets()
                        .into_iter()
                        .find(|(n, _, _)| n.eq_ignore_ascii_case(&params.preset_name))
                        .map(|(_, c, _)| c)
                })
        }
        .unwrap_or("User");
        let preset_label = if params.preset_name.is_empty() {
            "Init".to_owned()
        } else {
            params
                .preset_name
                .strip_prefix("Lab 440 · ")
                .unwrap_or(&params.preset_name)
                .to_owned()
        };

        // ── Top bar: identity, presets (click opens menu), tabs, Reset and Save ──
        let matrix_tab_label = if active_routes > 0 {
            format!("Matrix ({active_routes})")
        } else {
            "Matrix".into()
        };
        let menu_open = self.synth_ui.preset_menu_open;
        let header = div()
            .flex_shrink_0()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_2()
            .px_3()
            .py_2()
            .bg(rgb(ds.panel))
            .border_b_1()
            .border_color(rgb(ds.border))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(5.))
                            .child(
                                div()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(rgb(ds.cyan))
                                    .child(if lab { "LAB 440" } else { "VITALIS" }),
                            )
                            .child(
                                div()
                                    .text_size(px(9.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(ds.muted))
                                    .child("SYNTH"),
                            ),
                    )
                    .child(
                        div()
                            .px(px(6.))
                            .py(px(1.))
                            .rounded(px(3.))
                            .bg(rgb(ds.panel_dark))
                            .border_1()
                            .border_color(rgb(ds.border))
                            .text_center()
                            .text_size(px(9.5))
                            .text_color(rgb(ds.accent))
                            .truncate()
                            .child(if lab {
                                lab440::filter_name(params.get_param(lab440::FILTER_MODEL))
                            } else {
                                params.engine.label()
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .ml_1()
                            .child(
                                pill_button(ds, "◀", false, ds.muted)
                                    .id("synth-preset-prev")
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|this, _, _, cx| {
                                            this.step_synth_preset(-1);
                                            cx.stop_propagation();
                                            cx.notify();
                                        }),
                                    ),
                            )
                            .child(
                                div()
                                    .id("synth-preset-menu-trigger")
                                    .w(px(216.))
                                    .px_2()
                                    .py(px(3.))
                                    .rounded(px(ds.radius_sm))
                                    .bg(rgb(ds.panel_dark))
                                    .border_1()
                                    .border_color(rgb(if menu_open { ds.cyan } else { ds.border }))
                                    .cursor_pointer()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap_2()
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, _, _, cx| {
                                            this.synth_ui.ensure_user_presets_loaded();
                                            if !lab {
                                                this.synth_ui.ensure_external_bank();
                                            }
                                            this.synth_ui.preset_menu_open =
                                                !this.synth_ui.preset_menu_open;
                                            cx.stop_propagation();
                                            cx.notify();
                                        }),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(rgb(ds.text))
                                            .truncate()
                                            .child(preset_label),
                                    )
                                    .child(
                                        div()
                                            .flex_shrink_0()
                                            .text_size(px(9.5))
                                            .text_color(rgb(if menu_open {
                                                ds.cyan
                                            } else {
                                                ds.muted
                                            }))
                                            .child(format!("{preset_category} ▾")),
                                    ),
                            )
                            .child(
                                pill_button(ds, "▶", false, ds.muted)
                                    .id("synth-preset-next")
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|this, _, _, cx| {
                                            this.step_synth_preset(1);
                                            cx.stop_propagation();
                                            cx.notify();
                                        }),
                                    ),
                            ),
                    )
                    .when(lab, |el| {
                        el.child(
                            div().flex().items_center().gap(px(3.)).children(
                                [
                                    (LabTab::Panel, "Panel"),
                                    (LabTab::Circuit, "Circuit"),
                                    (LabTab::Cables, "Cables"),
                                    (LabTab::Matrix, "Matrix"),
                                    (LabTab::Lfo, "LFO"),
                                    (LabTab::Variation, "Variation"),
                                    (LabTab::Fx, "FX"),
                                    (LabTab::Bank, "Bank"),
                                ]
                                .map(|(target, title)| {
                                    pill_button(ds, title, page == target, ds.cyan)
                                        .id(("lab-page", target as usize))
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(move |this, _, _, cx| {
                                                this.synth_ui.lab_tab = target;
                                                this.synth_ui.preset_menu_open = false;
                                                cx.stop_propagation();
                                                cx.notify();
                                            }),
                                        )
                                }),
                            ),
                        )
                        .child({
                            let hq = params.get_param(lab440::HQ) >= 0.5;
                            pill_button(ds, "VCF A 2×", hq, ds.orange)
                                .id("lab-filter-quality")
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _, _, cx| {
                                        this.set_synth_voice_param(lab440::HQ, f32::from(!hq));
                                        this.status_message = if hq {
                                            "Lab 440 · VCF A at host rate · reduced CPU"
                                        } else {
                                            "Lab 440 · VCF A and drive at twice the sample rate"
                                        }
                                        .into();
                                        cx.stop_propagation();
                                        cx.notify();
                                    }),
                                )
                        })
                        .child({
                            let bypassed = self.synth_ui.lab_preview.character_bypassed();
                            pill_button(
                                ds,
                                if bypassed {
                                    "Restore character"
                                } else {
                                    "Bypass character"
                                },
                                bypassed,
                                ds.orange,
                            )
                            .id("lab-character-bypass")
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _, _, cx| {
                                    this.compare_lab_character();
                                    cx.stop_propagation();
                                    cx.notify();
                                }),
                            )
                        })
                        .when(rack, |bar| {
                            bar.child(
                                pill_button(ds, "Track FX →", false, ds.orange)
                                    .id("lab-rack-return")
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|this, _, _, cx| {
                                            if let Some(editor) = &mut this.fx.ports {
                                                editor.lab = false;
                                            }
                                            this.synth_ui.preset_menu_open = false;
                                            cx.stop_propagation();
                                            cx.notify();
                                        }),
                                    ),
                            )
                        })
                    })
                    .when(!lab, |el| {
                        el.child(
                            div()
                                .flex()
                                .items_center()
                                .gap_1()
                                .ml_2()
                                .child(
                                    pill_button(ds, "Voice", tab == SynthTab::Voice, ds.cyan)
                                        .id("synth-tab-voice")
                                        .w(px(58.))
                                        .justify_center()
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(|this, _, _, cx| {
                                                this.synth_ui.tab = SynthTab::Voice;
                                                cx.stop_propagation();
                                                cx.notify();
                                            }),
                                        ),
                                )
                                .child(
                                    pill_button(
                                        ds,
                                        &matrix_tab_label,
                                        tab == SynthTab::Matrix,
                                        ds.accent,
                                    )
                                    .id("synth-tab-matrix")
                                    .w(px(86.))
                                    .justify_center()
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|this, _, _, cx| {
                                            this.synth_ui.tab = SynthTab::Matrix;
                                            cx.stop_propagation();
                                            cx.notify();
                                        }),
                                    ),
                                )
                                .child(
                                    pill_button(ds, "Stage", tab == SynthTab::Stage, ds.accent)
                                        .id("synth-tab-stage")
                                        .w(px(58.))
                                        .justify_center()
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(|this, _, _, cx| {
                                                this.synth_ui.tab = SynthTab::Stage;
                                                cx.stop_propagation();
                                                cx.notify();
                                            }),
                                        ),
                                ),
                        )
                    }),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(self.render_synth_header_scope())
                    .child(
                        pill_button(ds, "Init", false, ds.muted)
                            .id("synth-reset-init")
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _, _, cx| {
                                    this.reset_synth_init();
                                    cx.stop_propagation();
                                    cx.notify();
                                }),
                            ),
                    )
                    .when(!lab, |e| {
                        e.child(
                            pill_button(ds, "Import…", false, ds.accent)
                                .id("synth-import-vital")
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, _, cx| {
                                        this.choose_vital_file(cx);
                                        cx.stop_propagation();
                                        cx.notify();
                                    }),
                                ),
                        )
                    })
                    .child(
                        pill_button(ds, "Save", false, ds.cyan)
                            .id("synth-save-preset")
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _, _, cx| {
                                    this.save_user_synth_preset();
                                    cx.stop_propagation();
                                    cx.notify();
                                }),
                            ),
                    )
                    .when(!rack, |el| el.child(self.render_window_button(cx))),
            );

        let tab_content = if lab {
            match page {
                LabTab::Panel => self.render_lab440(cx).into_any_element(),
                LabTab::Fx => self.render_lab_fx(cx).into_any_element(),
                LabTab::Bank => self.render_lab_bank(cx).into_any_element(),
                LabTab::Variation => self.render_lab_variation(cx).into_any_element(),
                LabTab::Circuit => self.render_lab440_circuit(cx).into_any_element(),
                LabTab::Cables => self.render_lab440_cables(cx).into_any_element(),
                LabTab::Matrix => self.render_lab_matrix(cx).into_any_element(),
                LabTab::Lfo => self.render_lab_lfo(cx).into_any_element(),
            }
        } else {
            match tab {
                SynthTab::Voice => self.render_synth_voice_tab(cx).into_any_element(),
                SynthTab::Matrix => self.render_synth_matrix_tab(cx).into_any_element(),
                SynthTab::Stage => self
                    .render_synth_stage_tab(active_notes, last_vel, cx)
                    .into_any_element(),
            }
        };

        // ── Bottom clickable keyboard ──
        let press: NotePress = Rc::new(cx.listener(|this, note: &u8, _, cx| {
            this.release_mouse_note();
            this.synth.mouse = Some(*note);
            this.follow_played_key(false, *note);
            this.synth_note_on(*note, 102);
            cx.notify();
        }));
        let keyboard = midi_keyboard(
            self.instrument.layout(),
            ds,
            &|note| self.synth.held(note),
            press,
        );

        let mod_menu_overlay = self
            .synth_ui
            .knob_mod_menu
            .map(|menu| self.render_knob_mod_menu(menu, cx));
        let preset_overlay = menu_open.then(|| self.render_synth_preset_menu(cx));

        div()
            .id("hay-synth")
            .relative()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .flex()
            .flex_col()
            .text_size(px(11.))
            .bg(rgb(ds.bg))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    let closed_menu = this.synth_ui.preset_menu_open;
                    let closed_kmod = this.synth_ui.knob_mod_menu.take().is_some();
                    this.synth_ui.preset_menu_open = false;
                    if closed_menu || closed_kmod {
                        cx.notify();
                    }
                }),
            )
            .on_mouse_move(cx.listener(|this, event: &gpui::MouseMoveEvent, _, cx| {
                if !this.instrument_detached() {
                    return;
                }
                if this.update_synth_drag(event.position, event.dragging(), event.modifiers.shift)
                {
                    cx.notify();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    let changed = this.finish_synth_drag();
                    this.release_mouse_note();
                    if changed {
                        cx.notify();
                    }
                }),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    let changed = this.finish_synth_drag();
                    this.release_mouse_note();
                    if changed {
                        cx.notify();
                    }
                }),
            )
            .child(header)
            .child(
                div()
                    .id("synth-body")
                    .overflow_y_scroll()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .child(tab_content)
                    .child(
                        div()
                            .flex_shrink_0()
                            .px_3()
                            .pb_1()
                            .text_size(px(9.5))
                            .text_color(rgb(ds.muted))
                            .child(if lab {match page {
                LabTab::Variation=>"Stable sub zeros pitch spread, pitch drift and start phase · Drop, bend, unison and cables stay as patched · Double-click to reset",
                LabTab::Lfo=>"Hold a key to measure the latest voice · Shift for fine adjustments · Double-click a dial to reset · Save stores the active settings",
                LabTab::Cables=>"Select a module to edit it · Drag a cable between jacks · Right-click to unplug · OUT feeds the track rack",
                LabTab::Matrix=>"Preview from the same dry patch · Keep to layer another color · Save stores the current sound in User",
                _=>"Open Cables for routing, MPE and unison · Shift for fine adjustments · Double-click to reset"
            }}else{"Drag controls or curves · Shift for fine adjustments or wheel edits · Double-click to reset · Right-click to modulate"}),
                    )
                    .child(
                        div()
                            .h(px(104.))
                            .flex_shrink_0()
                            .py_1()
                            .px_3()
                            .flex()
                            .child(keyboard),
                    ),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .px_3()
                    .py_1()
                    .border_t_1()
                    .border_color(rgb(ds.border))
                    .text_color(rgb(ds.muted))
                    .truncate()
                    .child(self.status_message.clone()),
            )
            .when_some(mod_menu_overlay, |root, overlay| root.child(overlay))
            .when_some(preset_overlay, |root, overlay| root.child(overlay))
    }

    // ──────────────────────────────────────────────────────────────────────────
    // Add-style floating menu: tabs separated by source (Hay Synth | Banks | Serum | User | FX)
    // and clean categories within each source.
    // ──────────────────────────────────────────────────────────────────────────
    fn append_bank_rows(
        &self,
        rows: &mut Vec<gpui::AnyElement>,
        query: &str,
        cx: &mut Context<Self>,
    ) {
        const PAGE: usize = 32;
        let ds = &self.ds;
        let bank = &*super::lab_pages::BANK;
        let hits: Vec<_> = bank
            .iter()
            .enumerate()
            .filter(|(_, p)| {
                query.is_empty()
                    || p.name.to_ascii_lowercase().contains(query)
                    || p.group.to_ascii_lowercase().contains(query)
            })
            .collect();
        if hits.is_empty() {
            return;
        }
        let pages = hits.len().div_ceil(PAGE);
        let page = self.synth_ui.bank_results_page.min(pages - 1);
        let mut controls = div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap_2()
            .text_color(rgb(ds.cyan))
            .child(format!("Bank · {}    {}/{}", hits.len(), page + 1, pages));
        if pages > 1 {
            for (dir, (label, next)) in
                [("◀", (page + pages - 1) % pages), ("▶", (page + 1) % pages)]
                    .into_iter()
                    .enumerate()
            {
                controls = controls.child(
                    pill_button(ds, label, false, ds.cyan)
                        .id(("lab-results", dir))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |s, _, _, cx| {
                                s.synth_ui.bank_results_page = next;
                                s.synth_ui.preset_scroll.scroll_to_item(0);
                                cx.stop_propagation();
                                cx.notify();
                            }),
                        ),
                );
            }
        }
        rows.push(controls.into_any_element());
        for (index, item) in hits.into_iter().skip(page * PAGE).take(PAGE) {
            rows.push(
                div()
                    .id(("lab-result", index))
                    .flex_shrink_0()
                    .px_2()
                    .py(px(4.))
                    .flex()
                    .justify_between()
                    .cursor_pointer()
                    .bg(rgb(if item.name == self.synth.params.preset_name {
                        ds.accent
                    } else {
                        ds.panel_dark
                    }))
                    .hover(|e| e.bg(rgb(ds.panel_hover)))
                    .child(div().truncate().child(item.name.clone()))
                    .child(
                        div()
                            .flex_shrink_0()
                            .text_color(rgb(ds.muted))
                            .child(item.group.clone()),
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |s, _, _, cx| {
                            s.synth_ui.lab_page = index;
                            s.install_synth_patch(super::lab_pages::BANK[index].params());
                            s.synth_ui.preset_menu_open = false;
                            s.synth_ui.preset_search_focused = false;
                            s.synth_ui.lab_tab = LabTab::Panel;
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    )
                    .into_any_element(),
            );
        }
    }

    fn render_synth_preset_menu(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let ds = &self.ds;
        let lab = self.synth.params.engine == elevate::devices::synth::SynthEngineKind::Lab440;
        let active_src = match self.synth_ui.preset_source {
            PresetSource::ExternalVital | PresetSource::SerumFxp if lab => PresetSource::HayNative,
            src => src,
        };
        let active_cat = self.synth_ui.preset_category;
        let active_name = self.synth.params.preset_name.clone();
        let all_native = self.synth_ui.presets_for(lab);
        let factory_count = if lab {
            elevate::devices::lab440::NAMES.len()
        } else {
            FACTORY_PRESETS.len() + vital_factory_presets().len()
        };
        let user_count = all_native.len() - factory_count;
        let vital_count = self
            .synth_ui
            .vital_library
            .iter()
            .filter(|e| {
                e.path
                    .extension()
                    .and_then(|x| x.to_str())
                    .is_some_and(|x| x.eq_ignore_ascii_case("vital"))
            })
            .count();
        let serum_count = self
            .synth_ui
            .vital_library
            .iter()
            .filter(|e| {
                e.path
                    .extension()
                    .and_then(|x| x.to_str())
                    .is_some_and(|x| x.eq_ignore_ascii_case("fxp"))
            })
            .count();

        let query_raw = self.synth_ui.preset_query.clone();
        let query_low = query_raw.trim().to_ascii_lowercase();
        let search_focused = self.synth_ui.preset_search_focused;
        let bank_open = lab && self.synth_ui.lab_bank_menu;
        let source_tabs = div()
            .flex_shrink_0()
            .px_2()
            .py(px(5.))
            .bg(rgb(ds.panel_dark))
            .border_b_1()
            .border_color(rgb(ds.border))
            .flex()
            .flex_wrap()
            .items_center()
            .gap_1()
            .children(
                PresetSource::ALL
                    .into_iter()
                    .filter(|s| {
                        !lab || !matches!(s, PresetSource::ExternalVital | PresetSource::SerumFxp)
                    })
                    .map(|src| {
                        let selected = !bank_open && active_src == src;
                        let count_tag = match src {
                            PresetSource::HayNative if lab => format!("Lab 440 ({factory_count})"),
                            PresetSource::HayNative => format!("{} ({factory_count})", src.label()),
                            PresetSource::ExternalVital => {
                                format!("{} ({vital_count})", src.label())
                            }
                            PresetSource::SerumFxp => format!("{} ({serum_count})", src.label()),
                            PresetSource::User => format!("{} ({user_count})", src.label()),
                            PresetSource::Components => src.label().to_owned(),
                        };
                        let color = match src {
                            PresetSource::HayNative => ds.accent,
                            PresetSource::ExternalVital | PresetSource::SerumFxp => ds.cyan,
                            PresetSource::User => ds.text,
                            PresetSource::Components => ds.cyan,
                        };
                        pill_button(ds, &count_tag, selected, color)
                            .id(("synth-menu-src", src as usize))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, _, cx| {
                                    this.synth_ui.lab_bank_menu = false;
                                    this.synth_ui.preset_source = src;
                                    this.synth_ui.preset_category = PresetCategory::All;
                                    this.synth_ui.preset_scroll.scroll_to_item(0);
                                    cx.stop_propagation();
                                    cx.notify();
                                }),
                            )
                    }),
            )
            .when(lab, |tabs| {
                tabs.child(
                    pill_button(
                        ds,
                        &format!("Bank ({})", super::lab_pages::BANK.len()),
                        bank_open,
                        ds.cyan,
                    )
                    .id("lab-bank-browser")
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|s, _, _, cx| {
                            s.synth_ui.preset_source = PresetSource::HayNative;
                            s.synth_ui.lab_bank_menu = true;
                            s.synth_ui.bank_results_page = 0;
                            s.synth_ui.preset_scroll.scroll_to_item(0);
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
                )
            });

        let search_bar = div()
            .flex_shrink_0()
            .px_2()
            .py(px(5.))
            .bg(rgb(ds.bg))
            .border_b_1()
            .border_color(rgb(ds.border))
            .flex()
            .items_center()
            .gap_2()
            .child(
                div()
                    .id("synth-preset-search-box")
                    .flex_1()
                    .min_w_0()
                    .h(px(24.))
                    .px_2()
                    .rounded(px(ds.radius_sm))
                    .bg(rgb(ds.panel_dark))
                    .border_1()
                    .border_color(rgb(if search_focused { ds.cyan } else { ds.border }))
                    .cursor_text()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.synth_ui.preset_search_focused = true;
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(10.5))
                            .text_color(rgb(if query_raw.is_empty() {
                                ds.muted
                            } else {
                                ds.text
                            }))
                            .truncate()
                            .child(if query_raw.is_empty() {
                                if search_focused {
                                    "Type to filter presets or banks… |".to_owned()
                                } else {
                                    "🔍 Search preset or bank (↑/↓ navigate · Esc close)".to_owned()
                                }
                            } else if search_focused {
                                format!("{query_raw}|")
                            } else {
                                query_raw.clone()
                            }),
                    )
                    .when(!query_raw.is_empty(), |box_el| {
                        box_el.child(
                            div()
                                .id("synth-preset-search-clear")
                                .px(px(4.))
                                .text_size(px(10.))
                                .text_color(rgb(ds.muted))
                                .cursor_pointer()
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, _, cx| {
                                        this.synth_ui.preset_query.clear();
                                        this.synth_ui.bank_results_page = 0;
                                        this.synth_ui.preset_scroll.scroll_to_item(0);
                                        cx.stop_propagation();
                                        cx.notify();
                                    }),
                                )
                                .child("✕"),
                        )
                    }),
            );

        let show_categories = !lab && active_src != PresetSource::Components;
        let categories_col = div()
            .id("synth-menu-categories")
            .w(px(136.))
            .flex_shrink_0()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.synth_ui.category_scroll)
            .p_2()
            .border_r_1()
            .border_color(rgb(ds.border))
            .bg(rgb(ds.panel_dark))
            .flex()
            .flex_col()
            .gap(px(3.))
            .children(PresetCategory::ALL.into_iter().map(|cat| {
                let selected = active_cat == cat;
                let cat_label = match active_src {
                    PresetSource::HayNative | PresetSource::User => {
                        let count = all_native
                            .iter()
                            .enumerate()
                            .filter(|(idx, p)| {
                                let is_user = *idx >= factory_count;
                                ((active_src == PresetSource::User && is_user)
                                    || (active_src == PresetSource::HayNative && !is_user))
                                    && cat.matches(&p.name, &p.category)
                            })
                            .count();
                        format!("{} ({count})", cat.label())
                    }
                    _ => cat.label().to_owned(),
                };
                div()
                    .id(("synth-menu-cat", cat as usize))
                    .w_full()
                    .px_2()
                    .py(px(4.))
                    .rounded(px(ds.radius_sm))
                    .cursor_pointer()
                    .bg(rgb(if selected { ds.panel } else { ds.panel_dark }))
                    .border_1()
                    .border_color(rgb(if selected { ds.accent } else { ds.panel_dark }))
                    .text_size(px(10.5))
                    .font_weight(if selected {
                        FontWeight::BOLD
                    } else {
                        FontWeight::NORMAL
                    })
                    .text_color(rgb(if selected { ds.accent } else { ds.text }))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.synth_ui.preset_category = cat;
                            this.synth_ui.preset_search_focused = false;
                            this.synth_ui.preset_scroll.scroll_to_item(0);
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    )
                    .child(cat_label)
            }));

        let list_body: gpui::AnyElement = match active_src {
            PresetSource::Components => {
                let track_chain = self
                    .synth_track()
                    .and_then(|idx| self.tracks.get(idx))
                    .map(|t| &t.chain);
                let mut components: Vec<(String, String, String)> = self
                    .lua_components
                    .registry
                    .values()
                    .map(|c| (c.id.clone(), c.name.clone(), c.description.clone()))
                    .collect();
                components.push((
                    elevate::musical::fx::cabinet::ID.to_owned(),
                    "Hey Convolver".into(),
                    "Cabinet and IR impulse convolution".into(),
                ));
                components.sort_by(|a, b| a.1.cmp(&b.1));
                div()
                    .id("synth-menu-fx-list")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.synth_ui.preset_scroll)
                    .p_2()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(
                        div()
                            .text_size(px(9.5))
                            .text_color(rgb(ds.muted))
                            .pb_1()
                            .child("Click a component to insert it into this track's FX chain:"),
                    )
                    .children(
                        components
                            .into_iter()
                            .enumerate()
                            .map(|(i, (id, name, desc))| {
                                let already = track_chain.is_some_and(|chain| {
                                    chain.nodes().iter().any(|n| match &n.kind {
                                elevate::musical::fx::FxKind::Effect {
                                    plugin_id:
                                        elevate::musical::track::TrackDevice::Hay { catalog_id },
                                    ..
                                } => catalog_id == &id,
                                _ => false,
                            })
                                });
                                let fx_id = id.clone();
                                div()
                                    .id(("synth-menu-fx", i))
                                    .w_full()
                                    .px_2()
                                    .py(px(6.))
                                    .rounded(px(ds.radius_sm))
                                    .bg(rgb(ds.panel_dark))
                                    .border_1()
                                    .border_color(rgb(if already { ds.cyan } else { ds.border }))
                                    .cursor_pointer()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap_2()
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, _, _, cx| {
                                            this.add_synth_track_fx(&fx_id);
                                            cx.stop_propagation();
                                            cx.notify();
                                        }),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .flex()
                                            .flex_col()
                                            .child(
                                                div()
                                                    .font_weight(FontWeight::MEDIUM)
                                                    .text_color(rgb(ds.text))
                                                    .child(name),
                                            )
                                            .child(
                                                div()
                                                    .text_size(px(9.))
                                                    .text_color(rgb(ds.muted))
                                                    .truncate()
                                                    .child(desc),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .flex_shrink_0()
                                            .px(px(6.))
                                            .py(px(2.))
                                            .rounded(px(3.))
                                            .bg(rgb(ds.bg))
                                            .text_size(px(9.5))
                                            .text_color(rgb(if already {
                                                ds.cyan
                                            } else {
                                                ds.accent
                                            }))
                                            .child(if already { "+ Another" } else { "+ Add" }),
                                    )
                            }),
                    )
                    .into_any_element()
            }
            PresetSource::HayNative | PresetSource::User => {
                let mut rows: Vec<gpui::AnyElement> = Vec::new();
                for row in 0..if bank_open { 0 } else { all_native.len() } {
                    let idx = if lab && row < factory_count {
                        factory_count - 1 - row
                    } else {
                        row
                    };
                    let p = &all_native[idx];
                    let is_user = idx >= factory_count;
                    if (active_src == PresetSource::User && !is_user)
                        || (active_src == PresetSource::HayNative && is_user)
                    {
                        continue;
                    }
                    if !lab && !active_cat.matches(&p.name, &p.category) {
                        continue;
                    }
                    if !query_low.is_empty()
                        && !p.name.to_ascii_lowercase().contains(&query_low)
                        && !p.category.to_ascii_lowercase().contains(&query_low)
                    {
                        continue;
                    }
                    let is_cur = p.name.eq_ignore_ascii_case(&active_name);
                    let name = p.name.trim_start_matches("Lab 440 · ").to_owned();
                    let cat_lbl = p.category.clone();
                    let eng_lbl = p.params.engine.label();
                    rows.push(
                        div()
                            .id(("synth-menu-native", idx))
                            .w_full()
                            .px_2()
                            .py(px(if lab { 2. } else { 5. }))
                            .rounded(px(ds.radius_sm))
                            .bg(rgb(if is_cur { ds.panel } else { ds.panel_dark }))
                            .border_1()
                            .border_color(rgb(if is_cur { ds.accent } else { ds.border }))
                            .cursor_pointer()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, _, cx| {
                                    this.synth_ui.vital_index = None;
                                    this.apply_synth_preset_index(idx);
                                    if lab {
                                        this.synth_ui.preset_menu_open = false;
                                        this.synth_ui.preset_search_focused = false;
                                    }
                                    cx.stop_propagation();
                                    cx.notify();
                                }),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_color(rgb(if is_cur { ds.accent } else { ds.text }))
                                    .font_weight(if is_cur {
                                        FontWeight::BOLD
                                    } else {
                                        FontWeight::NORMAL
                                    })
                                    .truncate()
                                    .child(name),
                            )
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .text_size(px(9.))
                                    .text_color(rgb(ds.muted))
                                    .child(if lab {
                                        format!(
                                            "{cat_lbl}  ·  {} VCO",
                                            1 + lab440::LabPatch::from_params(&p.params)
                                                .layers()
                                                .iter()
                                                .filter(|osc| osc.level != 0.)
                                                .count()
                                        )
                                    } else {
                                        format!("{cat_lbl} · {eng_lbl}")
                                    }),
                            )
                            .into_any_element(),
                    );
                }
                if lab
                    && active_src == PresetSource::HayNative
                    && (bank_open || !query_low.is_empty())
                {
                    self.append_bank_rows(&mut rows, &query_low, cx);
                }
                if rows.is_empty() {
                    rows.push(
                        div()
                            .p_3()
                            .text_color(rgb(ds.muted))
                            .child(if active_src == PresetSource::User {
                                "No user presets saved yet · click 'Save'"
                            } else {
                                "No presets in this category"
                            })
                            .into_any_element(),
                    );
                }
                div()
                    .id("synth-menu-preset-list")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.synth_ui.preset_scroll)
                    .p_2()
                    .flex()
                    .flex_col()
                    .gap(px(if lab { 2. } else { 4. }))
                    .children(rows)
                    .into_any_element()
            }
            PresetSource::ExternalVital | PresetSource::SerumFxp => {
                let want_ext = if active_src == PresetSource::SerumFxp {
                    "fxp"
                } else {
                    "vital"
                };
                let mut rows: Vec<gpui::AnyElement> = Vec::new();
                let mut total_matches = 0usize;
                let max_show = if query_low.is_empty() { 300 } else { 500 };
                for (vidx, entry) in self.synth_ui.vital_library.iter().enumerate() {
                    let ext_ok = entry
                        .path
                        .extension()
                        .and_then(|x| x.to_str())
                        .is_some_and(|x| x.eq_ignore_ascii_case(want_ext));
                    if !ext_ok || !active_cat.matches(&entry.name, &entry.pack) {
                        continue;
                    }
                    if !query_low.is_empty()
                        && !entry.name.to_ascii_lowercase().contains(&query_low)
                        && !entry.pack.to_ascii_lowercase().contains(&query_low)
                    {
                        continue;
                    }
                    total_matches += 1;
                    if rows.len() >= max_show {
                        continue;
                    }
                    let is_cur = self.synth_ui.vital_index == Some(vidx);
                    let path = entry.path.clone();
                    let name = entry.name.clone();
                    let pack = entry.pack.clone();
                    rows.push(
                        div()
                            .id(("synth-menu-lib", vidx))
                            .w_full()
                            .px_2()
                            .py(px(5.))
                            .rounded(px(ds.radius_sm))
                            .bg(rgb(if is_cur { ds.panel } else { ds.panel_dark }))
                            .border_1()
                            .border_color(rgb(if is_cur { ds.cyan } else { ds.border }))
                            .cursor_pointer()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, _, cx| {
                                    this.synth_ui.vital_index = Some(vidx);
                                    this.synth_ui.preset_search_focused = false;
                                    this.import_vital_path(path.clone());
                                    cx.stop_propagation();
                                    cx.notify();
                                }),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_color(rgb(if is_cur { ds.cyan } else { ds.text }))
                                    .truncate()
                                    .child(name),
                            )
                            .child(
                                div()
                                    .w(px(140.))
                                    .flex_shrink_0()
                                    .text_right()
                                    .text_size(px(9.))
                                    .text_color(rgb(ds.muted))
                                    .truncate()
                                    .child(pack),
                            )
                            .into_any_element(),
                    );
                }
                if total_matches > rows.len() {
                    rows.push(
                        div()
                            .px_2()
                            .py(px(4.))
                            .text_size(px(9.5))
                            .text_color(rgb(ds.muted))
                            .child(format!(
                                "Showing {} of {total_matches} · type in the search box to filter further",
                                rows.len()
                            ))
                            .into_any_element(),
                    );
                }
                if rows.is_empty() {
                    rows.push(
                        div()
                            .p_3()
                            .text_color(rgb(ds.muted))
                            .child(
                                "No presets match that filter · clear the search or use 'Import…'",
                            )
                            .into_any_element(),
                    );
                }
                div()
                    .id("synth-menu-preset-list")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.synth_ui.preset_scroll)
                    .p_2()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .children(rows)
                    .into_any_element()
            }
        };

        // Absolutely positioned overlay: captures clicks and scroll so the background never moves.
        div()
            .id("synth-preset-overlay")
            .occlude()
            .absolute()
            .top(px(40.))
            .left(px(12.))
            .w(px(640.))
            .max_w(gpui::relative(0.94))
            .h(px(380.))
            .max_h(gpui::relative(0.86))
            .rounded(px(ds.radius_md))
            .bg(rgb(ds.bg))
            .border_1()
            .border_color(rgb(ds.cyan))
            .flex()
            .flex_col()
            .overflow_hidden()
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.synth_ui.preset_search_focused = false;
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .px_3()
                    .py(px(6.))
                    .bg(rgb(ds.panel))
                    .border_b_1()
                    .border_color(rgb(ds.border))
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .font_weight(FontWeight::BOLD)
                            .text_size(px(10.5))
                            .text_color(rgb(ds.cyan))
                            .child(format!(
                                "BROWSER · {}",
                                if lab { "Lab 440" } else { active_src.label() }
                            )),
                    )
                    .child(
                        pill_button(ds, "Close ✕", false, ds.muted)
                            .id("synth-menu-close")
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _, _, cx| {
                                    this.synth_ui.preset_menu_open = false;
                                    this.synth_ui.preset_search_focused = false;
                                    cx.stop_propagation();
                                    cx.notify();
                                }),
                            ),
                    ),
            )
            .child(source_tabs)
            .child(search_bar)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .when(show_categories, |row| row.child(categories_col))
                    .child(list_body),
            )
    }

    // ──────────────────────────────────────────────────────────────────────────
    // Tab 1: STAGE (XY Space + Body + Intention)
    // ──────────────────────────────────────────────────────────────────────────
    fn render_synth_stage_tab(
        &self,
        active_notes: usize,
        last_vel: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let ds = &self.ds;
        let params = &self.synth.params;

        let stage = self.render_synth_stage(active_notes, last_vel, cx);

        let room_pills = div()
            .flex()
            .flex_wrap()
            .gap_1()
            .children(RoomKind::ALL.into_iter().map(|room| {
                let active = params.room == room;
                pill_button(ds, room.label(), active, ds.cyan)
                    .id(("synth-room", room as usize))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.set_synth_room(room);
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    )
            }));

        let mode_pills =
            div()
                .flex()
                .flex_wrap()
                .gap_1()
                .children(EnvelopeMode::ALL.into_iter().map(|mode| {
                    let active = params.mode == mode;
                    pill_button(ds, mode.label(), active, ds.accent)
                        .id(("synth-mode", mode as usize))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                this.set_synth_mode(mode);
                                cx.stop_propagation();
                                cx.notify();
                            }),
                        )
                }));

        let space_card =
            div()
                .flex()
                .flex_col()
                .gap_2()
                .p(px(10.))
                .rounded(px(ds.radius_md))
                .bg(rgb(ds.panel_dark))
                .border_1()
                .border_color(rgb(ds.border))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_size(px(10.))
                                .font_weight(FontWeight::BOLD)
                                .text_color(rgb(ds.cyan))
                                .child("SPACE"),
                        )
                        .child(room_pills),
                )
                .child(div().flex().flex_wrap().items_center().gap_3().child(
                    self.synth_param_knob(
                        param::DISTANCE,
                        "Distance",
                        0.0,
                        1.0,
                        0.25,
                        false,
                        ds.cyan,
                        cx,
                    ),
                ));

        let body_card = div()
            .flex()
            .flex_col()
            .gap_2()
            .p(px(10.))
            .rounded(px(ds.radius_md))
            .bg(rgb(ds.panel_dark))
            .border_1()
            .border_color(rgb(ds.border))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(10.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(ds.accent))
                            .child("BODY"),
                    )
                    .child(
                        div()
                            .text_size(px(9.5))
                            .text_color(rgb(ds.muted))
                            .child(format!(
                                "{} · Shape = {}",
                                params.engine.label(),
                                params.engine.shape_hint()
                            )),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .child(self.synth_param_knob(
                        param::SHAPE,
                        "Shape",
                        0.0,
                        1.0,
                        0.45,
                        false,
                        ds.accent,
                        cx,
                    ))
                    .child(self.synth_param_knob(
                        param::TONE,
                        "Tone",
                        0.0,
                        1.0,
                        0.55,
                        false,
                        ds.accent,
                        cx,
                    ))
                    .child(self.synth_param_knob(
                        param::BODY,
                        "Body",
                        0.0,
                        1.0,
                        0.55,
                        false,
                        ds.accent,
                        cx,
                    ))
                    .child(self.synth_param_knob(
                        param::MOTION,
                        "Motion",
                        0.0,
                        1.0,
                        0.30,
                        false,
                        ds.cyan,
                        cx,
                    )),
            );

        let intention_card = div()
            .flex()
            .flex_col()
            .gap_2()
            .p(px(10.))
            .rounded(px(ds.radius_md))
            .bg(rgb(ds.panel_dark))
            .border_1()
            .border_color(rgb(ds.border))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(10.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(ds.text))
                            .child("INTENTION"),
                    )
                    .child(mode_pills),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .child(self.synth_param_knob(
                        param::TIME,
                        "Time",
                        0.0,
                        1.0,
                        0.50,
                        false,
                        ds.accent,
                        cx,
                    ))
                    .child(self.synth_param_knob(
                        param::TOUCH,
                        "Touch",
                        0.0,
                        1.0,
                        0.55,
                        false,
                        ds.cyan,
                        cx,
                    ))
                    .child(self.synth_param_knob(
                        param::GLIDE,
                        "Glide",
                        0.0,
                        1.0,
                        0.0,
                        false,
                        ds.muted,
                        cx,
                    ))
                    .child(self.synth_param_knob(
                        param::GAIN,
                        "Out",
                        0.0,
                        1.0,
                        0.80,
                        false,
                        ds.text,
                        cx,
                    )),
            );

        let controls_col = div()
            .flex_1()
            .min_w(px(340.))
            .flex()
            .flex_col()
            .gap_2()
            .child(body_card)
            .child(intention_card)
            .child(space_card);

        div()
            .flex()
            .flex_wrap()
            .items_stretch()
            .gap_3()
            .p_3()
            .child(stage)
            .child(controls_col)
    }

    // Tab 3: MOD MATRIX (12 bipolar routing slots + templates)
    // ──────────────────────────────────────────────────────────────────────────
    // Interactive XY pad (Stage)
    // ──────────────────────────────────────────────────────────────────────────
    fn render_synth_stage(
        &self,
        active_notes: usize,
        last_vel: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let ds = &self.ds;
        let params = self.synth.params.clone();
        let bounds_cell = self.synth_ui.stage_bounds.clone();
        let bg_col = ds.arrangement_surface();
        let grid_col = ds.border;
        let accent = ds.accent;
        let cyan = ds.cyan;
        let pulse = if active_notes > 0 {
            0.35 + last_vel * 0.65
        } else {
            0.0
        };

        let xy_canvas = div()
            .id("synth-xy-stage")
            .w_full()
            .h(px(230.))
            .rounded(px(ds.radius_md))
            .bg(rgb(bg_col))
            .border_1()
            .border_color(rgb(ds.border))
            .overflow_hidden()
            .cursor(gpui::CursorStyle::Crosshair)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &gpui::MouseDownEvent, _, cx| {
                    if event.click_count == 2 {
                        this.set_synth_param(cc::TONE, 0.55);
                        this.set_synth_param(cc::DISTANCE, 0.25);
                        this.synth_ui.stage_drag = false;
                    } else {
                        this.synth_ui.stage_drag = true;
                        this.update_synth_stage_drag(event.position);
                    }
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .child(
                canvas(
                    move |bounds, _, _| {
                        bounds_cell.set(Some(bounds));
                    },
                    move |bounds, _, window, _| {
                        let w = f32::from(bounds.size.width).max(1.0);
                        let h = f32::from(bounds.size.height).max(1.0);

                        for step in 1..4 {
                            let f = step as f32 / 4.0;
                            let x = bounds.left() + px(w * f);
                            let y = bounds.top() + px(h * f);
                            window.paint_quad(fill(
                                Bounds::new(
                                    point(x, bounds.top()),
                                    size(px(1.0), bounds.size.height),
                                ),
                                rgba((grid_col << 8) | 0x38),
                            ));
                            window.paint_quad(fill(
                                Bounds::new(
                                    point(bounds.left(), y),
                                    size(bounds.size.width, px(1.0)),
                                ),
                                rgba((grid_col << 8) | 0x38),
                            ));
                        }

                        let cx_px =
                            (params.tone.clamp(0.0, 1.0) * w).clamp(12.0, (w - 12.0).max(12.0));
                        let cy_px = ((1.0 - params.distance.clamp(0.0, 1.0)) * h)
                            .clamp(12.0, (h - 12.0).max(12.0));

                        window.paint_quad(fill(
                            Bounds::new(
                                point(bounds.left() + px(cx_px), bounds.top()),
                                size(px(1.0), bounds.size.height),
                            ),
                            rgba((accent << 8) | 0x32),
                        ));
                        window.paint_quad(fill(
                            Bounds::new(
                                point(bounds.left(), bounds.top() + px(cy_px)),
                                size(bounds.size.width, px(1.0)),
                            ),
                            rgba((cyan << 8) | 0x32),
                        ));

                        let room_scale = match params.room {
                            RoomKind::Close => 0.55,
                            RoomKind::Wood => 0.85,
                            RoomKind::Hall => 1.20,
                            RoomKind::Open => 1.45,
                        };
                        let halo_r = (20.0
                            + params.distance * 36.0 * room_scale
                            + params.body * 14.0
                            + pulse * 14.0)
                            .min(w.min(h) * 0.45);
                        let halo_alpha = ((0x16 as f32) + params.distance * 24.0 + pulse * 36.0)
                            .clamp(16.0, 110.0) as u32;
                        window.paint_quad(quad(
                            Bounds::new(
                                point(
                                    bounds.left() + px(cx_px - halo_r),
                                    bounds.top() + px(cy_px - halo_r),
                                ),
                                size(px(halo_r * 2.0), px(halo_r * 2.0)),
                            ),
                            Corners::all(px(halo_r)),
                            rgba((cyan << 8) | halo_alpha),
                            Edges::all(px(1.0)),
                            rgba((cyan << 8) | (halo_alpha + 0x24).min(0xaa)),
                            Default::default(),
                        ));

                        let body_r = 10.0 + params.body * 14.0 + pulse * 6.0;
                        let body_alpha = ((0x2c as f32) + pulse * 52.0).clamp(32.0, 150.0) as u32;
                        window.paint_quad(quad(
                            Bounds::new(
                                point(
                                    bounds.left() + px(cx_px - body_r),
                                    bounds.top() + px(cy_px - body_r),
                                ),
                                size(px(body_r * 2.0), px(body_r * 2.0)),
                            ),
                            Corners::all(px(body_r)),
                            rgba((accent << 8) | body_alpha),
                            Edges::all(px(1.0)),
                            rgba((accent << 8) | 0x99),
                            Default::default(),
                        ));

                        let core_r = 5.5 + pulse * 2.5;
                        window.paint_quad(quad(
                            Bounds::new(
                                point(
                                    bounds.left() + px(cx_px - core_r),
                                    bounds.top() + px(cy_px - core_r),
                                ),
                                size(px(core_r * 2.0), px(core_r * 2.0)),
                            ),
                            Corners::all(px(core_r)),
                            rgb(if active_notes > 0 { 0xffffff } else { accent }),
                            Edges::all(px(1.5)),
                            rgb(0x111318),
                            Default::default(),
                        ));
                    },
                )
                .size_full(),
            );

        div()
            .w(px(270.))
            .flex_shrink_0()
            .flex()
            .flex_col()
            .gap_2()
            .p(px(10.))
            .rounded(px(ds.radius_md))
            .bg(rgb(ds.panel_dark))
            .border_1()
            .border_color(rgb(ds.border))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(10.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(ds.cyan))
                            .child("STAGE XY · SPACE × TONE"),
                    )
                    .child(
                        div()
                            .w(px(58.))
                            .flex_shrink_0()
                            .text_right()
                            .font_family("monospace")
                            .text_size(px(9.5))
                            .text_color(rgb(if active_notes > 0 {
                                ds.accent
                            } else {
                                ds.muted
                            }))
                            .child(if active_notes > 0 {
                                format!("{active_notes} voice")
                            } else {
                                params.room.label().to_owned()
                            }),
                    ),
            )
            .child(
                div()
                    .flex()
                    .justify_between()
                    .text_size(px(9.))
                    .text_color(rgb(ds.muted))
                    .child("FAR · Air")
                    .child(
                        div()
                            .w(px(64.))
                            .text_right()
                            .font_family("monospace")
                            .child(format!("Dist {:3.0}%", params.distance * 100.0)),
                    ),
            )
            .child(xy_canvas)
            .child(
                div()
                    .flex()
                    .justify_between()
                    .text_size(px(9.))
                    .text_color(rgb(ds.muted))
                    .child("DARK")
                    .child("CLOSE · Chest")
                    .child("BRIGHT"),
            )
            .child(
                div()
                    .flex()
                    .justify_between()
                    .font_family("monospace")
                    .text_size(px(9.5))
                    .text_color(rgb(ds.cyan))
                    .child(
                        div()
                            .w(px(76.))
                            .child(format!("Tone {:3.0}%", params.tone * 100.0)),
                    )
                    .child(
                        div()
                            .w(px(76.))
                            .text_center()
                            .child(format!("Body {:3.0}%", params.body * 100.0)),
                    )
                    .child(
                        div()
                            .w(px(84.))
                            .text_right()
                            .child(format!("Motion {:3.0}%", params.motion * 100.0)),
                    ),
            )
    }

    // ──────────────────────────────────────────────────────────────────────────
    // Reusable controls (parameter knob + ◀ Value ▶ selector)
    // ──────────────────────────────────────────────────────────────────────────
    pub(super) fn step_selector<F: Fn(&mut DawApp, isize) + Copy + 'static>(
        &self,
        id: &'static str,
        label: &str,
        color: u32,
        cx: &mut Context<Self>,
        step: F,
    ) -> impl IntoElement + use<F> {
        let ds = &self.ds;
        div()
            .w_full()
            .min_w_0()
            .overflow_hidden()
            .flex()
            .items_center()
            .gap(px(2.))
            .rounded(px(ds.radius_sm))
            .bg(rgb(ds.bg))
            .border_1()
            .border_color(rgb(ds.border))
            .px(px(3.))
            .py(px(2.))
            .child(
                div()
                    .id((id, 0usize))
                    .flex_shrink_0()
                    .px(px(4.))
                    .cursor_pointer()
                    .text_size(px(10.))
                    .text_color(rgb(ds.muted))
                    .child("◀")
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            step(this, -1);
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            )
            .child(
                div()
                    .id((id, 1usize))
                    .flex_1()
                    .min_w_0()
                    .cursor_pointer()
                    .text_center()
                    .text_size(px(10.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(color))
                    .truncate()
                    .child(label.to_owned())
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            step(this, 1);
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            )
            .child(
                div()
                    .id((id, 2usize))
                    .flex_shrink_0()
                    .px(px(4.))
                    .cursor_pointer()
                    .text_size(px(10.))
                    .text_color(rgb(ds.muted))
                    .child("▶")
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            step(this, 1);
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            )
    }

    #[allow(clippy::too_many_arguments)]
    fn synth_param_knob(
        &self,
        param_id: u16,
        label: &'static str,
        min: f32,
        max: f32,
        default_val: f32,
        bipolar: bool,
        color: u32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        self.render_voice_control(
            VoiceControl {
                param_id,
                label,
                min,
                max,
                default_val,
                color,
                face: ControlFace::Dial {
                    diameter: 26.,
                    bipolar,
                },
                width: 76.,
            },
            cx,
        )
    }
}
