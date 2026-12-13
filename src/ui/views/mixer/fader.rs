//! Vertical channel strip fader. Rendering and picking share the rail geometry.
use crate::ui::{
    DawApp,
    components::{
        fader::{Rail, Scale},
        tree::TreeStyle,
    },
    mixer::{MixParam, MixerTarget},
};
use gpui::{
    Bounds, Context, CursorStyle, Div, MouseButton, MouseDownEvent, Pixels, ScrollEvent, Stateful,
    canvas, component::tooltip::Tooltip, div, prelude::*, px,
};
use std::{cell::Cell, rc::Rc};

impl DawApp {
    pub(super) fn render_mixer_fader(
        &self,
        target: MixerTarget,
        level: f32,
        unity: f32,
        color: u32,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let style = TreeStyle::from(&self.ds);
        let geometry = Rc::new(Cell::new(Bounds::<Pixels>::default()));
        let painted = geometry.clone();
        div()
            .id("channel-fader")
            .flex_1()
            .min_w_0()
            .h_full()
            .cursor(CursorStyle::ResizeUpDown)
            .tooltip(|window, cx| Tooltip::new("Fader · double-click for 0 dB").build(window, cx))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    if this.lfo_map_armed()
                        && let MixerTarget::Track(track_id) = target
                    {
                        this.complete_lfo_map(
                            track_id,
                            elevate::musical::track_automation::AutomationParam::Volume,
                        );
                        cx.stop_propagation();
                        cx.notify();
                        return;
                    }
                    let bounds = geometry.get();
                    if event.click_count == 2 {
                        this.reset_mixer_fraction(target, MixParam::Level, unity);
                    } else {
                        if !event.modifiers.shift {
                            let fraction = Rail::Vertical.pick(bounds, event.position);
                            this.set_mixer_fraction(target, MixParam::Level, fraction);
                        }
                        this.begin_mixer_drag(
                            target,
                            MixParam::Level,
                            event.position.y,
                            Rail::Vertical.travel(bounds),
                        );
                    }
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .on_scroll(cx.listener(move |this, event: &ScrollEvent, _, cx| {
                let scroll = event.delta.pixel_delta(px(24.0));
                let delta = f32::from(scroll.y);
                if scroll.x.abs() > scroll.y.abs() {
                    return;
                }
                if delta != 0.0 {
                    let step = if event.modifiers.shift { 0.01 } else { 0.04 };
                    this.step_mixer_control(target, MixParam::Level, step * delta.signum());
                }
                cx.stop_propagation();
                cx.notify();
            }))
            .child(
                canvas(
                    move |bounds, _, _| painted.set(bounds),
                    move |bounds, (), window, _| {
                        Rail::Vertical.paint(
                            bounds,
                            style,
                            Scale::Level(unity),
                            level,
                            color,
                            window,
                        )
                    },
                )
                .size_full(),
            )
    }
}
