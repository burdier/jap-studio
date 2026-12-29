use components::button::pill_button;
use gpui::{
    App, AppContext, Bounds, Render, Window, WindowBounds, WindowOptions, application, size,
};
impl DawApp {
    fn factory(&mut self, i: usize) {
        self.state.set(0, i as f64 / (PRESETS.len() - 1) as f64);
        self.receive();
        self.clear_edits();
        self.synth.params.preset_name = PRESETS[i].into();
        self.status_message = String::new();
    }
    fn index(&self) -> usize {
        (self.state.get(0) * (PRESETS.len() - 1) as f64).round() as usize
    }
    fn frame(&mut self, cx: &mut Context<Self>) {
        let old = self.state;
        let bounds = self.peer.update(&mut self.state);
        if let Some(bounds) = bounds {
            self.embed.update(bounds)
        }
        if self.state != old {
            if old.get(0) != self.state.get(0) {
                self.clear_edits();
                self.synth.params.preset_name = PRESETS[self.index()].into();
            }
            self.receive();
            cx.notify()
        }
    }
}
impl Render for DawApp {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ds = &self.ds;
        let page = self.synth_ui.lab_tab;
        let buttons = [
            (LabTab::Panel, "Panel"),
            (LabTab::Circuit, "Circuit"),
            (LabTab::Cables, "Cables"),
            (LabTab::Matrix, "Matrix"),
            (LabTab::Lfo, "LFO"),
            (LabTab::Variation, "Variation"),
            (LabTab::Fx, "FX"),
            (LabTab::Bank, "Bank"),
        ];
        let content = match page {
            LabTab::Panel => div()
                .flex()
                .flex_col()
                .gap(px(12.))
                .child(self.render_lab440(cx))
                .child(self.render_lab_fx(cx))
                .into_any_element(),
            LabTab::Circuit => self.render_lab440_circuit(cx).into_any_element(),
            LabTab::Cables => self.render_lab440_cables(cx).into_any_element(),
            LabTab::Matrix => self.render_lab_matrix(cx).into_any_element(),
            LabTab::Lfo => self.render_lab_lfo(cx).into_any_element(),
            LabTab::Variation => self.render_lab_variation(cx).into_any_element(),
            LabTab::Bank => self.render_lab_bank(cx).into_any_element(),
            LabTab::Fx => self.render_lab_fx(cx).into_any_element(),
        };
        let arrow = |label: &'static str, step: isize| {
            pill_button(ds, label, false, ds.cyan).on_mouse_down(
                MouseButton::Left,
                cx.listener(move |s, _, _, cx| {
                    if s.step_lab_bank(step) {
                        cx.notify();
                        return;
                    }
                    let next = (s.index() as isize + step).rem_euclid(PRESETS.len() as isize);
                    s.factory(next as usize);
                    cx.notify()
                }),
            )
        };
        div().size_full().flex().flex_col().font_family("Inter").text_size(px(12.)).bg(rgb(ds.bg)).text_color(rgb(ds.text))
        .on_mouse_move(cx.listener(|s,e:&MouseMoveEvent,_,cx|{
            if let Some(d)=s.synth_ui.knob_drag{
                if !e.dragging(){s.synth_ui.knob_drag=None;return}
                let delta=components::knob::drag_delta(f32::from(d.origin_y-e.position.y),e.modifiers.shift);
                s.set_synth_voice_param(d.param_id,(d.start_val+delta).clamp(d.min,d.max));cx.notify()
            }
        })).on_mouse_up(MouseButton::Left,cx.listener(|s,_,_,cx|{if s.synth_ui.knob_drag.take().is_some(){cx.notify()}}))
        .child(div().id("toolbar").overflow_x_scroll().w_full().flex_shrink_0().child(div().flex().min_w(px(950.)).items_center().gap(px(6.)).p(px(12.)).bg(rgb(ds.panel))
            .child(div().text_color(rgb(ds.cyan)).child("LAB 440"))
            .child(arrow("◀",-1))
            .child(div().w(px(196.)).truncate().child(self.synth.params.preset_name.clone()))
            .child(arrow("▶",1))
            .children(buttons.map(|(target,label)|pill_button(ds,label,target==page,ds.cyan).on_mouse_down(MouseButton::Left,cx.listener(move|s,_,w,cx|{s.lab_bank_tab(target,None,w,cx);cx.notify()}))))
            .child(pill_button(ds,if self.synth_ui.lab_preview.character_bypassed(){"Restore"}else{"Bypass character"},false,ds.orange)
                .on_mouse_down(MouseButton::Left,cx.listener(|s,_,_,cx|{s.compare_lab_character();cx.notify()})))))
        .child(div().id("page").w_full().flex_1().min_h_0().when(page!=LabTab::Bank,|d|d.overflow_scroll()).when(page==LabTab::Bank,|d|d.flex().flex_col().overflow_hidden()).child(content))
        .child(div().p(px(10.)).text_color(rgb(ds.muted)).child(if self.status_message.is_empty(){"Drag a dial · Shift for fine control · Double-click to reset · Open Cables to patch".to_owned()}else{self.status_message.clone()}))
    }
}
pub fn run() {
    let Some(parent) = std::env::args()
        .nth(1)
        .and_then(|v| v.parse::<u64>().ok())
        .filter(|p| *p > 0)
    else {
        return;
    };
    let Ok(peer) = (unsafe { Peer::from_parent() }) else {
        return;
    };
    application()
        .with_assets(gpui::assets::Assets)
        .run(move |cx: &mut App| {
            gpui::init(cx);
            let _ = cx.text_system().add_fonts(vec![std::borrow::Cow::Borrowed(
                include_bytes!("../../../assets/fonts/Inter.ttf").as_slice(),
            )]);
            let title = format!("Lab440-{}", std::process::id());
            let opts = WindowOptions {
                show: false,
                focus: false,
                titlebar: None,
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                    None,
                    size(px(1100.), px(600.)),
                    cx,
                ))),
                ..Default::default()
            };
            let view = gpui::open_window(opts, cx, move |w, cx| {
                w.set_window_title(&title);
                let Some(embed) = crate::embed::Embed::attach(parent, &title) else {
                    eprintln!("Lab 440: X11 editor unavailable");
                    std::process::exit(1)
                };
                cx.new(move |cx| {
                    let params = SynthParams {
                        engine: SynthEngineKind::Lab440,
                        ..Default::default()
                    };
                    let mut app = DawApp {
                        ds: Default::default(),
                        synth_ui: Default::default(),
                        synth: Patch { params },
                        status_message: String::new(),
                        peer,
                        state: State::default(),
                        wood: true,
                        embed,
                    };
                    app.factory(app.index());
                    app.frame(cx);
                    cx.spawn(async move |this, cx| {
                        loop {
                            cx.background_executor()
                                .timer(std::time::Duration::from_millis(16))
                                .await;
                            if this.update(cx, |s, cx| s.frame(cx)).is_err() {
                                break;
                            }
                        }
                    })
                    .detach();
                    app
                })
            });
            if let Err(e) = view {
                eprintln!("Lab 440: {e}");
                cx.quit()
            }
        })
}
