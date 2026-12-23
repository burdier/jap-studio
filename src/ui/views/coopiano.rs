//! The model's own Sevenpitch faceplate, independent of the workspace theme.
use crate::ui::components::keyboard::{NotePress, midi_keyboard};
use crate::{
    instruments::{piano::ChoppinPreset, piano_params::ParamId::*},
    ui::{
        DawApp,
        components::button::{choice_button, led_dot},
        design::ThemePreset,
    },
};
use gpui::{Context, FontWeight, IntoElement, MouseButton, div, prelude::*, px, rgb};

use gpui::{Bounds, MouseDownEvent, Pixels, Point, canvas};
use std::{
    cell::Cell,
    rc::Rc,
    sync::{Arc, LazyLock},
};

// Keep one immutable image across window resizes and keyboard redraws.
static BAY: LazyLock<Arc<gpui::Image>> = LazyLock::new(|| {
    Arc::new(gpui::Image::from_bytes(
        gpui::ImageFormat::Jpeg,
        include_bytes!("../../../assets/textures/choppin-bahia.jpg").to_vec(),
    ))
});

const PAD_W: f32 = 186.;
const PAD_H: f32 = 54.;
const X_INSET: f32 = 15.;
const Y_INSET: f32 = 6.;

impl DawApp {
    pub(super) fn move_coopiano_mics(&mut self, bounds: Bounds<Pixels>, pos: Point<Pixels>) {
        let x = (f32::from(pos.x - bounds.origin.x) - X_INSET) / (PAD_W - 2. * X_INSET);
        let y = (f32::from(bounds.origin.y + bounds.size.height - pos.y) - Y_INSET)
            / (PAD_H - 2. * Y_INSET);
        self.set_coopiano_mics([x, y].map(|p| (p.clamp(0., 1.) * 127.).round() as u8));
    }

    fn mic_pad(
        &self,
        ds: &crate::ui::design::DesignSystem,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let [x, y] = self.instrument.virtual_mics();
        let x = X_INSET + x as f32 / 127. * (PAD_W - 2. * X_INSET);
        let y = Y_INSET + (127 - y) as f32 / 127. * (PAD_H - 2. * Y_INSET);
        let geometry = Rc::new(Cell::new(Bounds::<Pixels>::default()));
        let painted = geometry.clone();
        let labels = div()
            .flex()
            .flex_col()
            .justify_between()
            .h(px(PAD_H))
            .text_size(px(10.))
            .child("Far")
            .child("Close");
        let pad=div().id("coopiano-mic-pad").relative().flex_shrink_0().w(px(PAD_W)).h(px(PAD_H))
            .rounded_md().bg(rgb(ds.bg)).cursor_pointer()
            .tooltip(|w,cx| gpui::component::tooltip::Tooltip::new("Drag the stereo pair across the soundboard or change its distance. Double-click to reset.").build(w,cx))
            .on_mouse_down(MouseButton::Left,cx.listener(move|this,event:&MouseDownEvent,_,cx|{
                if event.click_count==2 {
                    this.set_coopiano_mics([64,64]);
                    this.refresh_project_dirty();
                } else {
                    this.piano_ui.mic_drag=Some(geometry.get());
                    this.move_coopiano_mics(geometry.get(),event.position);
                }
                cx.stop_propagation();
                cx.notify();
            }))
            .child(canvas(move|bounds,_,_| painted.set(bounds),|_,(),_,_|{}).absolute().size_full())
            .children((1..4).map(|i| div().absolute().left(px(PAD_W*i as f32/4.)).w(px(1.)).h_full().bg(rgb(ds.border))))
            .child(div().absolute().top(px(PAD_H/2.)).w_full().h(px(1.)).bg(rgb(ds.border)))
            .child(div().absolute().top(px(y-1.)).left(px(x-9.)).w(px(18.)).h(px(2.)).bg(rgb(ds.text)))
            .children([-9.,9.].map(|dx| div().absolute().left(px(x+dx-5.)).top(px(y-5.)).rounded_full()
                .size(px(10.)).bg(rgb(ds.orange)).border_1().border_color(rgb(ds.text))));
        div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .gap(px(3.))
            .text_color(rgb(ds.muted))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .w(px(PAD_W))
                    .child("Bass")
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(ds.text))
                            .child("Virtual mics"),
                    )
                    .child("Treble"),
            )
            .child(
                div()
                    .flex()
                    .gap(px(6.))
                    .items_center()
                    .child(pad)
                    .child(labels),
            )
    }

    fn choppin_presets(
        &self,
        ds: &crate::ui::design::DesignSystem,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let selected = self.instrument.choppin_preset();
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(4.))
            .child(
                div()
                    .mr(px(3.))
                    .text_color(rgb(ds.muted))
                    .child(self.tr("choppin.preset")),
            )
            .children(ChoppinPreset::ALL.map(|preset| {
                let hint = self.tr(match preset {
                    ChoppinPreset::Grand => "choppin.grand",
                    ChoppinPreset::Felt => "choppin.felt",
                    ChoppinPreset::Vocal => "choppin.vocal",
                    ChoppinPreset::Pop => "choppin.pop",
                    ChoppinPreset::Cinema => "choppin.cinema",
                    ChoppinPreset::Original => "choppin.original",
                });
                choice_button(ds, preset.name(), selected == preset, ds.accent)
                    .when(selected == preset, |b| {
                        b.bg(rgb(ds.text))
                            .text_color(rgb(ds.panel))
                            .hover(|s| s.bg(rgb(0x34342f)))
                    })
                    .id(("choppin-preset", preset as usize))
                    .tooltip(move |w, cx| gpui::component::tooltip::Tooltip::new(hint).build(w, cx))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.choose_choppin_preset(preset);
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    )
            }))
    }

    pub(super) fn coopiano_panel(
        &self,
        cx: &mut Context<Self>,
        press: NotePress,
    ) -> impl IntoElement + use<> {
        let mut face = self.ds.clone();
        face.apply_theme(ThemePreset::Sevenpitch);
        let ds = &face;
        let model = &self.instrument;
        let mut piano_keys = face.clone();
        piano_keys.panel_dark = ds.text;
        piano_keys.text = ds.panel;
        let keyboard = midi_keyboard(model.layout(), &piano_keys, &|note| model.held(note), press);
        let status = model.resource_status();
        let ink = if model.loading() {
            ds.warning
        } else if status == "Ready" {
            ds.success
        } else {
            ds.muted
        };
        let title = div()
            .flex()
            .items_center()
            .gap(px(11.))
            .child(
                gpui::svg()
                    .data(include_bytes!("../../../assets/icons/coopiano.svg"))
                    .size(px(48.))
                    .text_color(rgb(ds.orange)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .text_size(px(10.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(ds.accent))
                            .child("SEVENPITCH"),
                    )
                    .child(
                        div()
                            .text_size(px(25.))
                            .font_weight(FontWeight::BOLD)
                            .line_height(px(29.))
                            .child(model.descriptor().name),
                    )
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(rgb(ds.muted))
                            .id("coopiano-credits")
                            .tooltip(|w, cx| {
                                gpui::component::tooltip::Tooltip::new(include_str!(
                                    "../../../vendor/coopiano/LICENSE"
                                ))
                                .build(w, cx)
                            })
                            .child("Coopiano engine by Peter Cooper"),
                    ),
            );
        let voices = div()
            .flex()
            .flex_col()
            .gap(px(7.))
            .child(div().text_color(rgb(ds.muted)).child("Character"))
            .child(
                div().flex().gap(px(4.)).children(
                    [
                        ("Intimate", 4200., 15.),
                        ("Natural", 12000., 40.),
                        ("Concert", 8800., 76.),
                    ]
                    .into_iter()
                    .enumerate()
                    .map(|(i, (name, cutoff, room))| {
                        let filtered = i != 1;
                        let active = model.param(ReverbSend) == room
                            && (model.param(FilterEnabled) > 0.5) == filtered
                            && (!filtered
                                || (model.param(Cutoff) == cutoff
                                    && model.param(FilterMode) == 0.
                                    && model.param(Resonance) == 0.7));
                        choice_button(ds, name, active, ds.accent)
                            .when(active, |b| {
                                b.bg(rgb(ds.text))
                                    .text_color(rgb(ds.panel))
                                    .hover(|s| s.bg(rgb(0x34342f)))
                            })
                            .id(("coopiano-character", i))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, _, cx| {
                                    this.set_piano_param(FilterMode, 0.);
                                    this.set_piano_param(Resonance, 0.7);
                                    this.set_piano_param(Cutoff, cutoff);
                                    this.set_piano_param(
                                        FilterEnabled,
                                        if filtered { 1. } else { 0. },
                                    );
                                    this.set_piano_param(ReverbSend, room);
                                    this.refresh_project_dirty();
                                    this.status_message =
                                        format!("{} · {name}", this.instrument.descriptor().name);
                                    cx.stop_propagation();
                                    cx.notify();
                                }),
                            )
                    }),
                ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .text_color(rgb(ink))
                    .child(led_dot(ink, 6., false))
                    .child(status.to_owned()),
            );
        let knobs = div().flex().flex_wrap().items_center().children(
            [
                BendRange,
                Expression,
                ReverbSend,
                Pan,
                MasterVolume,
                Sustain,
            ]
            .into_iter()
            .map(|id| self.piano_knob(ds, id, cx))
            .collect::<Vec<_>>(),
        );
        let controls = div()
            .flex()
            .items_center()
            .flex_wrap()
            .gap(px(5.))
            .child(self.render_midi_button(cx))
            .child(self.render_midi_learn_button(cx))
            .child(self.render_record_button(cx))
            .child(self.render_capture_button(cx))
            .child(self.render_window_button(cx));
        div()
            .id("coopiano-panel")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .bg(rgb(ds.bg))
            .text_color(rgb(ds.text))
            .text_size(px(11.))
            .child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .justify_between()
                    .flex_wrap()
                    .gap(px(14.))
                    .px(px(18.))
                    .py(px(11.))
                    .bg(rgb(ds.panel))
                    .border_b_1()
                    .border_color(rgb(ds.border))
                    .child(title)
                    .child(voices)
                    .child(self.mic_pad(ds, cx))
                    .child(knobs),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_between()
                    .flex_wrap()
                    .gap(px(5.))
                    .px(px(14.))
                    .py(px(5.))
                    .child(controls)
                    .child(self.choppin_presets(ds, cx)),
            )
            .child(
                div()
                    .flex()
                    // Preserve the detached keyboard and give the docked
                    // keyboard priority over the scenery up to its usual cap.
                    .flex_basis(px(if self.instrument_detached() {
                        89.
                    } else {
                        248.
                    }))
                    .min_h(px(89.))
                    .px(px(14.))
                    .pb(px(6.))
                    .child(self.piano_wheels(ds, cx))
                    .child(keyboard),
            )
            .child(
                div().relative().flex_1().min_h_0().overflow_hidden().child(
                    gpui::img(BAY.clone())
                        .absolute()
                        .inset_0()
                        .size_full()
                        .object_fit(gpui::ObjectFit::Cover),
                ),
            )
    }
}
