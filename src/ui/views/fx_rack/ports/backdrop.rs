use super::*;
use crate::ui::fx::backdrop::Surface;
use gpui::{Image, ImageFormat, ObjectFit, img};
use std::sync::{Arc, LazyLock};

static WOOD: LazyLock<Arc<Image>> = LazyLock::new(|| {
    Arc::new(Image::from_bytes(
        ImageFormat::Jpeg,
        include_bytes!("../../../../../assets/textures/walnut.jpg").to_vec(),
    ))
});
static STAMP: LazyLock<Arc<Image>> = LazyLock::new(|| {
    Arc::new(Image::from_bytes(
        ImageFormat::Png,
        include_bytes!("../../../../../assets/textures/sevenpitch-rd.png").to_vec(),
    ))
});

impl DawApp {
    pub(in crate::ui) fn backdrop_tools(&self, cx: &Context<Self>) -> Div {
        let b = &self.fx.backdrop;
        let ds = &self.ds;
        let mut tools = div().flex().items_center().gap(px(3.));
        for (key, active) in [
            ("ports.wood", b.surface == Surface::Wood),
            ("ports.background", matches!(b.surface, Surface::Photo(_))),
            ("ports.plain", b.surface == Surface::Plain),
            ("ports.opacity", false),
        ] {
            if key == "ports.opacity" && b.surface == Surface::Plain {
                continue;
            }
            let label = if key == "ports.opacity" {
                format!("{}%", b.opacity)
            } else {
                self.tr(key).to_owned()
            };
            tools = tools.child(
                choice_button(ds, label, active, ds.accent)
                    .id(key)
                    .h(px(22.))
                    .px(px(6.))
                    .tooltip(move |w, cx| {
                        Tooltip::new(crate::ui::i18n::tr(crate::ui::i18n::active_language(), key))
                            .build(w, cx)
                    })
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.change_backdrop(key, cx);
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            );
        }
        tools
    }
    pub(in crate::ui) fn rack_backdrop(&self, viewport: Div) -> Div {
        let b = &self.fx.backdrop;
        let mut layer = div()
            .relative()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .overflow_hidden()
            .bg(rgb(self.ds.bg));
        let opacity = f32::from(b.opacity) / 100.;
        let photo = match &b.surface {
            Surface::Wood => Some(img(WOOD.clone())),
            Surface::Photo(_) => b.image.clone().map(img),
            Surface::Plain => None,
        };
        if let Some(pic) = photo {
            layer = layer.child(
                pic.absolute()
                    .inset_0()
                    .size_full()
                    .object_fit(ObjectFit::Cover)
                    .opacity(opacity),
            );
        }
        if b.surface == Surface::Wood {
            layer = layer.child(
                img(STAMP.clone())
                    .absolute()
                    .bottom(px(16.))
                    .right(px(20.))
                    .w(px(110.))
                    .h(px(37.))
                    .object_fit(ObjectFit::Contain)
                    .opacity(opacity),
            );
        }
        layer.child(viewport)
    }
}
