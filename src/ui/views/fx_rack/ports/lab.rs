//! Shortcuts into the same component registry used by the FX browser.
use super::*;
impl DawApp {
    pub(super) fn lab_modules(&self, track: TrackId, cx: &mut Context<Self>) -> Div {
        let ds = &self.ds;
        let mut row = div().w_full().flex().items_center().flex_wrap().gap(px(6.));
        for (label, drive) in [
            ("+ Follower → BJT", false),
            ("+ Follower → Lab Drive", true),
        ] {
            row = row.child(
                choice_button(ds, label, false, ds.orange)
                    .id(label)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            if let Err(err) = this.append_lab_pair(track, drive) {
                                this.status_message = err;
                            }
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            );
        }
        for key in [
            "auto_filter",
            "follower",
            "bjt",
            "rc_env",
            "slew",
            "cap_osc",
            "lab_drive",
            "drive",
            "ensemble",
        ] {
            let id = if key == "lab_drive" {
                "hay.fx.lab_drive".to_owned()
            } else {
                format!("hay.fx.lab440_{key}")
            };
            let Some(d) = self.lua_components.registry.get(&id) else {
                continue;
            };
            let desc = d.description.clone();
            let label = d.name.trim_start_matches("Lab 440 ").to_owned();
            row = row.child(
                choice_button(ds, format!("+ {label}"), false, ds.cyan)
                    .id(gpui::SharedString::from(id.clone()))
                    .tooltip(move |w, c| Tooltip::new(desc.clone()).build(w, c))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            match this.insert_lua_component(FxTarget { track, node: None }, &id) {
                                Ok(()) => {
                                    this.port_action(track, Action::Open);
                                    this.refresh_project_dirty();
                                    this.commit_history_now("Add Lab 440 module");
                                    if let Some(editor) = &mut this.fx.ports {
                                        editor.lab_menu = true;
                                    }
                                }
                                Err(msg) => this.status_message = msg,
                            }
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            );
        }
        row
    }
}
