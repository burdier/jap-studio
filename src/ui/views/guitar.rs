//! Native artwork and controls share the prototype's 1250 × 436 coordinate system.
use crate::ui::{
    DawApp, DesignSystem,
    components::button::{choice_control, hardware_lcd},
    guitar::{chord, fret_x, name, spacing},
};
use elevate::devices::synth::guitar as g;
use gpui::{
    Bounds, Context, Div, FontWeight, Image, ImageFormat, IntoElement, MouseButton, MouseDownEvent,
    MouseMoveEvent, Pixels, canvas, div, img, prelude::*, px, rgb,
};
use std::{
    cell::Cell,
    rc::Rc,
    sync::{Arc, LazyLock},
};

static BODY: LazyLock<Arc<Image>> = LazyLock::new(|| {
    Arc::new(Image::from_bytes(
        ImageFormat::Png,
        include_bytes!("../../../assets/guitar/acoustic.png").to_vec(),
    ))
});
static CAPO: LazyLock<Arc<Image>> = LazyLock::new(|| {
    Arc::new(Image::from_bytes(
        ImageFormat::Png,
        include_bytes!("../../../assets/guitar/capo.png").to_vec(),
    ))
});
fn row() -> Div {
    div().flex().items_center().flex_shrink_0().gap(px(5.))
}
fn caption(ds: &DesignSystem, label: impl IntoElement) -> Div {
    div()
        .font_family("monospace")
        .text_size(px(10.))
        .text_color(rgb(ds.muted))
        .child(label)
}
fn button(
    ds: &DesignSystem,
    label: impl IntoElement,
    selected: bool,
    cx: &mut Context<DawApp>,
    action: impl Fn(&mut DawApp, &mut Context<DawApp>) + 'static,
) -> Div {
    choice_control(ds, selected, ds.accent)
        .h(px(26.))
        .px(px(10.))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, _, _, cx| {
                action(this, cx);
                cx.stop_propagation();
                cx.notify();
            }),
        )
        .child(label)
}

impl DawApp {
    fn guitar_art(&self, capo: u8, frets: [Option<u8>; 6], cx: &mut Context<Self>) -> Div {
        let ds = &self.ds;
        let cell = Rc::new(Cell::new(Bounds::<Pixels>::default()));
        let painted = cell.clone();
        let pressed = cell.clone();
        let entity = cx.weak_entity();
        let (w, h) = self.synth_ui.guitar.size;
        let k = (w / 1250.).min(h / 436.);
        let x = |x: f32| px(w * 0.5 + (x - 625.) * k);
        let y = |y: f32| px(h * 0.5 + (y - 218.) * k);
        div()
            .relative()
            .w_full()
            .flex_1()
            .min_h(px(155.))
            .overflow_hidden()
            .cursor_pointer()
            .child(
                canvas(
                    move |bounds, window, _| {
                        painted.set(bounds);
                        let size = (f32::from(bounds.size.width), f32::from(bounds.size.height));
                        if size != (w, h) {
                            window.on_next_frame(move |_, cx| {
                                let _ = entity.update(cx, |this, cx| {
                                    this.synth_ui.guitar.size = size;
                                    cx.notify();
                                });
                            });
                        }
                    },
                    |_, (), _, _| {},
                )
                .absolute()
                .size_full(),
            )
            .child(
                img(BODY.clone())
                    .absolute()
                    .inset_0()
                    .size_full()
                    .object_fit(gpui::ObjectFit::Contain),
            )
            .when(capo > 0 && k > 0., |b| {
                b.child(
                    img(CAPO.clone())
                        .absolute()
                        .left(x(fret_x(capo) - 14.))
                        .top(y(160.))
                        .w(px(60. * k))
                        .h(px(150. * k)),
                )
            })
            .children(frets.into_iter().enumerate().filter_map(|(s, fret)| {
                let f = fret?;
                let mx = if f == 0 {
                    fret_x(capo) - 14.
                } else {
                    (fret_x(capo + f - 1) + fret_x(capo + f)) * 0.5
                };
                Some(
                    div()
                        .absolute()
                        .rounded_full()
                        .size(px(9.))
                        .border_1()
                        .border_color(rgb(ds.bg))
                        .bg(rgb(ds.accent))
                        .left(x(mx) - px(4.5))
                        .top(y(218. + (s as f32 - 2.5) * spacing(mx)) - px(4.5)),
                )
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                    this.guitar_touch(pressed.get(), e.position, true);
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, _| this.end_guitar_touch()),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, _| this.end_guitar_touch()),
            )
            .on_mouse_move(cx.listener(move |this, e: &MouseMoveEvent, _, cx| {
                if e.dragging() {
                    this.guitar_touch(cell.get(), e.position, false);
                    cx.notify();
                }
            }))
    }

    pub(super) fn guitar_panel(
        &self,
        rack: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let ds = &self.ds;
        let p = &self.synth.params;
        let capo = g::capo(p);
        let panel = &self.synth_ui.guitar;
        let playing = panel.playing;
        let mut positions = self
            .player
            .as_ref()
            .and_then(|p| p.guitar_frets(self.active_synth_id))
            .unwrap_or_else(|| self.synth.guitar_frets());
        let midi = positions.iter().any(Option::is_some);
        if let Some((s, f)) = panel.last {
            positions[s] = Some(f);
        }
        let phase = playing.then(|| {
            self.player
                .as_ref()
                .and_then(|p| p.guitar_phase(self.active_synth_id))
                .or_else(|| self.synth.guitar_phase())
                .unwrap_or_default()
        });
        let header = row()
            .flex_wrap()
            .gap_2()
            .child(
                div()
                    .font_family("Liberation Serif")
                    .font_weight(FontWeight::BOLD)
                    .italic()
                    .text_size(px(23.))
                    .child("Hay Guitar"),
            )
            .child(
                button(
                    ds,
                    if playing {
                        "■   Detener"
                    } else {
                        "▶   Tocar"
                    },
                    playing,
                    cx,
                    move |app, _| app.guitar_command(g::PLAY, if playing { 0. } else { 1. }),
                )
                .font_weight(FontWeight::BOLD)
                .w(px(100.)),
            )
            .child(button(ds, "Afrobeats", p.motion < 0.5, cx, |app, _| {
                app.guitar_param(g::FUNK, 0.)
            }))
            .child(button(
                ds,
                "Afrobeat funk",
                p.motion >= 0.5,
                cx,
                |app, _| app.guitar_param(g::FUNK, 1.),
            ))
            .child(caption(ds, "100 BPM   ·   4/4   ·   2 COMPASES").text_color(rgb(ds.accent)))
            .child(div().flex_1())
            .child(button(ds, "Acero", p.body < 0.5, cx, |app, _| {
                app.guitar_param(g::NYLON, 0.)
            }))
            .child(button(ds, "Nailon", p.body >= 0.5, cx, |app, _| {
                app.guitar_param(g::NYLON, 1.)
            }))
            .child(self.render_midi_button(cx))
            .when(!rack, |b| b.child(self.render_window_button(cx)));
        let tuning = g::OPEN
            .into_iter()
            .rev()
            .map(|n| name(n + capo))
            .collect::<Vec<_>>()
            .join("  ·  ");
        let modes = row()
            .flex_wrap()
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(14.))
                    .child("Capotraste"),
            )
            .child(div().text_color(rgb(ds.accent)).child(if capo == 0 {
                "Sin cejilla".into()
            } else {
                format!("Traste {capo}")
            }))
            .child(div().flex_1())
            .child(caption(ds, tuning).text_size(px(12.)))
            .child(div().flex_1())
            .child(button(ds, "Mover cejilla", !panel.pick, cx, |a, _| {
                a.synth_ui.guitar.pick = false
            }))
            .child(button(ds, "Puntear", panel.pick, cx, |a, _| {
                a.synth_ui.guitar.pick = true
            }));
        let mut frets = row()
            .flex_wrap()
            .justify_center()
            .child(caption(ds, "TRASTE  "));
        for f in 0..=12 {
            let active = capo == f;
            frets = frets.child(
                button(
                    ds,
                    if f == 0 {
                        "Sin".to_owned()
                    } else {
                        f.to_string()
                    },
                    active,
                    cx,
                    move |a, _| a.guitar_param(g::CAPO, f as f32 / 12.),
                )
                .w(px(39.))
                .font_family("monospace")
                .when(active, |b| b.font_weight(FontWeight::BOLD)),
            );
        }
        let stage = hardware_lcd(ds)
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(231.))
            .px_3()
            .py_2()
            .child(modes)
            .child(self.guitar_art(capo, positions, cx))
            .child(frets);
        let mut strings = row().flex_1();
        for i in (0..6).rev() {
            let label = row().child(caption(ds, (i + 1).to_string())).child(
                div()
                    .font_weight(FontWeight::BOLD)
                    .text_size(px(14.))
                    .child(name(g::OPEN[i] + capo)),
            );
            strings = strings.child(
                button(ds, label, positions[i].is_some(), cx, move |a, _| {
                    a.guitar_pluck(i, 0)
                })
                .flex_1()
                .h(px(36.)),
            );
        }
        let mut chords = row().flex_1();
        for i in 0..4 {
            let label = div()
                .flex()
                .flex_col()
                .items_center()
                .child(div().font_weight(FontWeight::BOLD).child(chord(i, capo)))
                .child(caption(ds, chord(i, 0)));
            chords = chords.child(
                button(
                    ds,
                    label,
                    phase.is_some_and(|p| (4. * p) as usize == i),
                    cx,
                    move |a, _| a.guitar_command(g::STRUM, i as f32),
                )
                .flex_1()
                .h(px(36.)),
            );
        }
        let keys = row()
            .gap_4()
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(caption(ds, "CUERDAS AL AIRE   ·   6 → 1"))
                    .child(strings),
            )
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(caption(ds, "ACORDES REALES   ·   POSICIÓN DEBAJO"))
                    .child(chords),
            );
        let hint = if midi {
            let keys = positions
                .iter()
                .enumerate()
                .rev()
                .filter_map(|(s, f)| {
                    let fret = capo + (*f)?;
                    Some(format!(
                        "{} · {} / {}",
                        name(g::OPEN[s] + fret),
                        s + 1,
                        fret
                    ))
                })
                .collect::<Vec<_>>()
                .join("    ");
            format!("MIDI   {keys}")
        } else if let Some((s, f)) = panel.last {
            format!(
                "Cuerda {}   ·   Traste {}   ·   {}",
                s + 1,
                capo + f,
                name(g::OPEN[s] + capo + f)
            )
        } else if panel.pick {
            "Puntea a la izquierda de la cejilla o rasguea sobre la boca.".into()
        } else {
            "Arrastra la cejilla en el mástil o rasguea sobre la boca.".into()
        };
        let footer = row()
            .child(caption(ds, "GuitarPhys  ·  DSP EN VIVO").text_color(rgb(ds.accent)))
            .child(
                div()
                    .ml_2()
                    .text_color(rgb(ds.muted))
                    .truncate()
                    .child(hint),
            )
            .child(div().flex_1())
            .child(button(ds, "Silenciar", false, cx, |a, _| {
                a.guitar_command(g::MUTE, 0.)
            }))
            .child(button(ds, "↓   Guardar bucle WAV", false, cx, |a, cx| {
                a.save_guitar_loop(cx)
            }));
        div()
            .id("hay-guitar")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .overflow_y_scroll()
            .bg(rgb(ds.bg))
            .text_color(rgb(ds.text))
            .text_size(px(12.))
            .px_4()
            .py_2()
            .gap_2()
            .child(header)
            .child(
                div()
                    .w_full()
                    .h(px(2.))
                    .flex_shrink_0()
                    .bg(rgb(ds.border))
                    .child(
                        div()
                            .h_full()
                            .w(gpui::relative(phase.unwrap_or_default()))
                            .bg(rgb(ds.accent)),
                    ),
            )
            .child(stage)
            .child(keys)
            .child(footer)
    }
}
