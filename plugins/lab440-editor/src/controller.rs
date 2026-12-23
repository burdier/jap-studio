use elevate::{
    PARAMS, PRESETS, State,
    devices::synth::{SynthEngineKind, SynthParams},
    editor::Peer,
};
use gpui::{
    Context, Div, IntoElement, MouseButton, MouseMoveEvent, ScrollEvent, div, prelude::*, px, rgb,
};
use lab_controls::LabTab;
mod synth {
    pub(in crate::ui) use super::lab_controls::LabTab;
    #[derive(Clone, Copy)]
    pub struct SynthKnobDrag {
        pub param_id: u16,
        pub origin_y: gpui::Pixels,
        pub start_val: f32,
        pub min: f32,
        pub max: f32,
    }
}
#[derive(Default)]
struct Controls {
    lab_tab: LabTab,
    lab_page: usize,
    lab_board: usize,
    lab_group: usize,
    lab_color: Option<lab_controls::LabColor>,
    lfo_compare: Option<[f32; elevate::devices::lab440::lfo::LEN]>,
    lab_compare: Option<([f32; 7], f32)>,
    lab_patchbay: views::lab440_cables::Patchbay,
    knob_drag: Option<synth::SynthKnobDrag>,
}
struct VoiceControl {
    id: u16,
    label: &'static str,
    default: f32,
    color: u32,
    width: f32,
    diameter: f32,
}
impl VoiceControl {
    fn dial(id: u16, label: &'static str, default: f32, color: u32) -> Self {
        Self {
            id,
            label,
            default,
            color,
            width: 62.,
            diameter: 32.,
        }
    }
    fn macro_dial(id: u16, label: &'static str, default: f32, color: u32) -> Self {
        Self {
            width: 78.,
            diameter: 44.,
            ..Self::dial(id, label, default, color)
        }
    }
}
struct Patch {
    params: SynthParams,
}
impl Patch {
    fn active_note_count(&self) -> usize {
        0
    }
}
struct DawApp {
    ds: DesignSystem,
    synth_ui: Controls,
    synth: Patch,
    status_message: String,
    peer: Peer,
    state: State,
    wood: bool,
    embed: crate::embed::Embed,
}
impl DawApp {
    fn receive(&mut self) {
        let p = &mut self.synth.params;
        for param in PARAMS.iter().skip(1) {
            p.set_param(param.id as u16, self.state.get(param.id) as f32);
        }
    }
    fn install_synth_patch(&mut self, p: SynthParams) {
        for param in PARAMS.iter().skip(1) {
            self.state
                .set(param.id, p.get_param(param.id as u16) as f64)
        }
        self.synth.params = p;
        self.clear_edits();
    }
    fn clear_edits(&mut self) {
        self.synth_ui.lab_color = None;
        self.synth_ui.lfo_compare = None;
        self.synth_ui.lab_compare = None;
        self.synth_ui.lab_patchbay = Default::default();
    }
    fn set_synth_voice_param(&mut self, id: u16, value: f32) {
        self.synth.params.set_param(id, value);
        self.state
            .set(id.into(), self.synth.params.get_param(id) as f64);
        self.synth_ui.lab_color = None;
        if (313..=320).contains(&id) {
            self.synth_ui.lfo_compare = None;
        }
        if (306..=312).contains(&id) || (321..=328).contains(&id) {
            self.synth_ui.lab_compare = None;
        }
    }
    fn lab_trace(&self, _: f64) -> Option<(Vec<[f32; 2]>, f64)> {
        None
    }
    fn render_voice_control(
        &self,
        c: VoiceControl,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        use components::knob::{self, KnobSpec};
        let id = c.id;
        let v = self.synth.params.get_param(id);
        knob::labeled_knob(
            &self.ds,
            c.width,
            c.label,
            lab_controls::format_synth_param_value(id, v),
            KnobSpec {
                fraction: v,
                bipolar: false,
                color: c.color,
                diameter: c.diameter,
            },
            &[],
        )
        .cursor(gpui::CursorStyle::ResizeUpDown)
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, e: &gpui::MouseDownEvent, _, cx| {
                if e.click_count > 1 {
                    this.set_synth_voice_param(id, c.default)
                } else {
                    this.synth_ui.knob_drag = Some(synth::SynthKnobDrag {
                        param_id: id,
                        start_val: v,
                        origin_y: e.position.y,
                        min: 0.,
                        max: 1.,
                    })
                }
                cx.stop_propagation();
                cx.notify();
            }),
        )
        .on_scroll(cx.listener(move |this, e: &ScrollEvent, _, cx| {
            let dir = f32::from(e.delta.pixel_delta(px(16.)).y).signum();
            this.set_synth_voice_param(
                id,
                (v + dir * knob::wheel_step(e.modifiers.shift)).clamp(0., 1.),
            );
            cx.stop_propagation();
            cx.notify()
        }))
    }
    fn backdrop_tools(&self, cx: &Context<Self>) -> Div {
        div().child(
            components::button::pill_button(&self.ds, "Wood", self.wood, self.ds.cyan)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|s, _, _, cx| {
                        s.wood = !s.wood;
                        cx.notify()
                    }),
                ),
        )
    }
    fn rack_backdrop(&self, viewport: Div) -> Div {
        use gpui::{Image, ImageFormat, ObjectFit, img};
        use std::sync::{Arc, LazyLock};
        static WOOD: LazyLock<Arc<Image>> = LazyLock::new(|| {
            Arc::new(Image::from_bytes(
                ImageFormat::Jpeg,
                include_bytes!("../../../assets/textures/walnut.jpg").to_vec(),
            ))
        });
        static STAMP: LazyLock<Arc<Image>> = LazyLock::new(|| {
            Arc::new(Image::from_bytes(
                ImageFormat::Png,
                include_bytes!("../../../assets/textures/sevenpitch-rd.png").to_vec(),
            ))
        });
        div()
            .relative()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .overflow_hidden()
            .bg(rgb(self.ds.bg))
            .when(self.wood, |d| {
                d.child(
                    img(WOOD.clone())
                        .absolute()
                        .inset_0()
                        .size_full()
                        .object_fit(ObjectFit::Cover),
                )
                .child(
                    img(STAMP.clone())
                        .absolute()
                        .bottom(px(16.))
                        .right(px(20.))
                        .w(px(110.))
                        .h(px(37.))
                        .object_fit(ObjectFit::Contain),
                )
            })
            .child(viewport)
    }
}
