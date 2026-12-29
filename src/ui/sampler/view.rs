use crate::ui::{
    DawApp,
    components::{
        button::pill_button,
        keyboard::{NotePress, midi_keyboard},
    },
    explorer::ExplorerSampleDrag,
};
use elevate::devices::sampler::{
    ATTACK, CUTOFF, DECAY, END, EQ_HIGH_GAIN, EQ_LOW_GAIN, EQ_MID_GAIN, GAIN, HOLD, LOOP_END,
    LOOP_START, LOOP_XFADE, PAN, PITCH_DECAY, PITCH_ENV, PlayMode, RELEASE, RESONANCE, ROOT, START,
    SUSTAIN, TUNE, VEL_FILTER, VEL_VOLUME, VOICES,
};
use elevate::musical::keyboard::{KeyboardLayout, is_black};
use gpui::{Context, IntoElement, MouseButton, canvas, div, prelude::*, px, rgb, rgba};
use std::rc::Rc;

impl DawApp {
    pub(in crate::ui) fn render_sampler(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let ds = &self.ds;
        let params = &self.sampler.params;
        let loaded = self.sampler.asset.is_some();
        let info = self
            .sampler
            .asset
            .as_ref()
            .map(|a| format!("{:.2} s · {} Hz", a.file.duration(), a.file.sample_rate))
            .unwrap_or_else(|| "WAV · FLAC · MP3 · OGG · AAC".into());
        let destination = self.active_sampler_target();
        let accent = ds.cyan;
        let header = div().flex_shrink_0().flex().flex_wrap().items_center().justify_between().gap_3().px_3().py_2().bg(rgb(ds.panel))
            .child(div().flex().items_center().gap_3()
                .child(div().text_color(rgb(ds.accent)).child(if params.chop.is_some(){"HAY CHOP"}else{"HAY SAMPLER"}))
                .child(div().text_color(rgb(ds.text)).child(self.sampler.name().to_owned()))
                .child(div().text_color(rgb(ds.muted)).child(info)))
            .child(div().flex().gap_2()
                .child(pill_button(ds, if self.sampler_ui.busy { "Preparing…" } else { "Load sample…" }, false, ds.accent)
                    .id("sampler-load").on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| { this.choose_sample(cx); cx.stop_propagation(); })))
                .child(pill_button(ds, "Reload", false, ds.muted).id("sampler-reload")
                    .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| { this.prepare_sampler(cx); cx.stop_propagation(); cx.notify(); })))
                .child(pill_button(ds, "From library", false, ds.accent).id("sampler-library")
                    .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
                        if let Some(path) = this.explorer.view.read(cx).selected_file() { this.load_sample(path, cx); }
                        else { this.status_message = "Select an audio file in the explorer and return to the sampler".into(); }
                        cx.stop_propagation(); cx.notify();
                    }))));
        let wave = div()
            .flex_1()
            .min_w_0()
            .relative()
            .h(px(if params.chop.is_some() { 182. } else { 210. }))
            .bg(rgb(ds.bg))
            .child(self.sample_waveform(cx))
            .when(!loaded, |el| {
                el.child(
                    div()
                        .absolute()
                        .inset_0()
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_center()
                        .gap_2()
                        .child(div().text_color(rgb(ds.accent)).child("Drop a sample here"))
                        .child(div().text_color(rgb(ds.muted)).child("or use Load sample…")),
                )
            });
        let slice_layout = params.slices().map(|map| {
            let first = map.first_key;
            let last = first + params.active_cuts().count() as u8;
            // A black key sits on its preceding white key, even for a custom map.
            KeyboardLayout::new(first - u8::from(is_black(first)), last)
        });
        let press: NotePress = Rc::new(cx.listener(|this, note: &u8, _, cx| {
            if let Some(map) = this.sampler.params.slices() {
                if let Some(index) = note.checked_sub(map.first_key) {
                    this.play_chop(usize::from(index));
                }
            } else {
                this.press_sampler_key(*note, 100);
            }
            cx.notify();
        }));
        let keyboard = midi_keyboard(
            slice_layout
                .as_ref()
                .unwrap_or_else(|| self.instrument.layout()),
            ds,
            &|note| self.sampler.held(note),
            press,
        );
        let keyboard = if let Some(layout) = slice_layout {
            div()
                .id("hay-chop-keyboard")
                .flex_1()
                .min_w_0()
                .overflow_x_scroll()
                .child(
                    div()
                        .size_full()
                        .min_w(px(layout.keys().len() as f32 * 24.))
                        .flex()
                        .child(keyboard),
                )
                .into_any_element()
        } else {
            keyboard.into_any_element()
        };
        let body = if params.chop.is_some() {
            self.chop_view(wave.into_any_element(), keyboard, cx)
                .into_any_element()
        } else {
            let modes = div()
                .w(px(92.))
                .flex_shrink_0()
                .flex()
                .flex_col()
                .gap_1()
                .p_2()
                .child(
                    pill_button(
                        ds,
                        "Drum Kit",
                        !params.keytrack && params.mode == PlayMode::OneShot,
                        ds.cyan,
                    )
                    .id("sampler-drum-preset")
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.sampler.params.apply_drum_preset();
                            this.prepare_sampler(cx);
                            this.status_message =
                            "Simpler Drum · 1-Shot + Fixed pitch + Choke + AHD ready to program"
                                .into();
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
                )
                .child(
                    pill_button(ds, "Classic", params.mode == PlayMode::Classic, ds.accent)
                        .id("sampler-classic")
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                this.sample_mode(PlayMode::Classic, cx);
                                cx.stop_propagation();
                            }),
                        ),
                )
                .child(
                    pill_button(ds, "1-Shot", params.mode == PlayMode::OneShot, ds.accent)
                        .id("sampler-oneshot")
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                this.sample_mode(PlayMode::OneShot, cx);
                                cx.stop_propagation();
                            }),
                        ),
                )
                .child(
                    pill_button(
                        ds,
                        "Loop",
                        params.looped && params.mode == PlayMode::Classic,
                        ds.cyan,
                    )
                    .id("sampler-loop")
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.sampler.params.mode = PlayMode::Classic;
                            this.sampler.params.looped = !this.sampler.params.looped;
                            this.prepare_sampler(cx);
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
                )
                .child(
                    pill_button(ds, "Keytrack", params.keytrack, ds.accent)
                        .id("sampler-keytrack")
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                this.sampler.params.keytrack = !this.sampler.params.keytrack;
                                this.prepare_sampler(cx);
                                cx.stop_propagation();
                                cx.notify();
                            }),
                        ),
                )
                .child(
                    pill_button(ds, "Choke", params.choke, ds.cyan)
                        .id("sampler-choke")
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                this.sampler.params.choke = !this.sampler.params.choke;
                                this.prepare_sampler(cx);
                                cx.stop_propagation();
                                cx.notify();
                            }),
                        ),
                )
                .child(
                    pill_button(ds, "Reverse", params.reverse, ds.accent)
                        .id("sampler-reverse")
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                this.sampler.params.reverse = !this.sampler.params.reverse;
                                this.prepare_sampler(cx);
                                cx.stop_propagation();
                                cx.notify();
                            }),
                        ),
                );
            let playback = div()
                .flex_shrink_0()
                .flex()
                .flex_wrap()
                .gap_2()
                .p_2()
                .bg(rgb(ds.panel_dark))
                .children(
                    [
                        START,
                        END,
                        LOOP_START,
                        LOOP_END,
                        LOOP_XFADE,
                        TUNE,
                        ROOT,
                        VOICES,
                        PITCH_ENV,
                        PITCH_DECAY,
                        VEL_VOLUME,
                        VEL_FILTER,
                    ]
                    .map(|id| self.sample_knob(id, cx).into_any_element()),
                );
            let filter = div()
                .flex()
                .items_start()
                .gap_2()
                .p_2()
                .child(self.sample_filter_card(cx))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .child(
                            div()
                                .flex()
                                .gap_2()
                                .child(self.sample_knob(CUTOFF, cx))
                                .child(self.sample_knob(RESONANCE, cx)),
                        )
                        .child(
                            div()
                                .flex()
                                .gap_2()
                                .child(self.sample_knob(EQ_LOW_GAIN, cx))
                                .child(self.sample_knob(EQ_MID_GAIN, cx))
                                .child(self.sample_knob(EQ_HIGH_GAIN, cx)),
                        ),
                );
            let envelope = div().flex().flex_wrap().gap_2().p_2().children(
                [ATTACK, HOLD, DECAY, SUSTAIN, RELEASE, GAIN, PAN]
                    .map(|id| self.sample_knob(id, cx).into_any_element()),
            );
            div().id("sampler-body").overflow_y_scroll().flex_1().min_h_0().flex().flex_col()
                .child(div().flex().flex_shrink_0().child(modes).child(wave))
                .child(playback)
                .child(div().flex().flex_wrap().border_t_1().border_color(rgb(ds.border)).bg(rgb(ds.panel)).child(filter).child(envelope))
                .child(div().px_3().py_2().text_color(rgb(ds.muted)).child("Wave: wheel=zoom · Shift+drag=slide range · Alt or bottom zone=Loop · EQ curve: choose Flt/Low/Mid/High and drag Hz/dB"))
                .child(div().h(px(135.)).flex_shrink_0().p_3().flex().child(keyboard)).into_any_element()
        };
        let panel_bounds = self.sampler_ui.panel_bounds.clone();
        let drop_hover = self.sampler_ui.drop_hover;
        div()
            .id("hay-sampler")
            .when(params.chop.is_some() && self.instrument_detached(), |el| {
                el.h_full()
            })
            .relative()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .flex()
            .flex_col()
            .text_size(px(11.))
            .bg(rgb(ds.bg))
            .child(
                div().absolute().inset_0().child(
                    canvas(
                        move |bounds, _, _| panel_bounds.set(Some(bounds)),
                        |_, _, _, _| {},
                    )
                    .size_full(),
                ),
            )
            .on_mouse_move(cx.listener(|this, event: &gpui::MouseMoveEvent, _, cx| {
                if !this.instrument_detached() {
                    return;
                }
                this.cursor_fx.on_mouse_move(event.position);
                this.update_sampler_wave_drag(event.position, event.dragging(), cx);
                this.update_sample_knob_drag(event, cx);
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.finish_sample_drag(cx);
                    this.release_mouse_note();
                    cx.notify();
                }),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.finish_sample_drag(cx);
                    this.release_mouse_note();
                    cx.notify();
                }),
            )
            .drag_over::<ExplorerSampleDrag>(move |s, _, _, _| {
                s.border_2().border_color(rgb(accent))
            })
            .drag_over::<gpui::ExternalPaths>(move |s, _, _, _| {
                s.border_2().border_color(rgb(accent))
            })
            .on_drop(
                cx.listener(move |this, paths: &gpui::ExternalPaths, _, cx| {
                    if paths.paths().len() == 1 {
                        if let Some((track, id)) = destination {
                            this.drop_on_sampler(track, id, paths.paths()[0].clone(), cx);
                        }
                    } else {
                        this.status_message = "Load one sample at a time".into();
                    }
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .on_drop(
                cx.listener(move |this, sample: &ExplorerSampleDrag, _, cx| {
                    if let Some((track, id)) = destination {
                        this.drop_on_sampler(track, id, sample.path.clone(), cx);
                    }
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .child(header)
            .when(loaded, |el| {
                el.child(
                    div().px_3().py_1().text_color(rgb(ds.muted)).child(
                        self.sampler
                            .asset
                            .as_ref()
                            .unwrap()
                            .source
                            .display()
                            .to_string(),
                    ),
                )
            })
            .child(body)
            .child(
                div()
                    .px_3()
                    .py_2()
                    .text_color(rgb(ds.muted))
                    .child(self.status_message.clone()),
            )
            .when_some(drop_hover, |root, kind| {
                let is_midi = kind == crate::ui::timeline::DragKind::Midi;
                let border_col = if is_midi { ds.warning } else { ds.cyan };
                let label = if is_midi {
                    "⚡ Drop MIDI clip → Bounce to WAV and load sample"
                } else if params.chop.is_some() {
                    "Drop audio into Hay Chop"
                } else {
                    "⬇ Drop audio clip into Hay Sampler"
                };
                root.child(
                    div()
                        .absolute()
                        .inset_0()
                        .bg(rgba((border_col << 8) | 0x24))
                        .border_2()
                        .border_color(rgb(border_col))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(
                            div()
                                .px_4()
                                .py_2()
                                .rounded(px(ds.radius_md))
                                .bg(rgb(ds.panel_dark))
                                .border_1()
                                .border_color(rgb(border_col))
                                .text_sm()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(rgb(border_col))
                                .child(label),
                        ),
                )
            })
    }
}
