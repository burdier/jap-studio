//! One audition path for the Lab tab, the preset selector and the plugin editor.
use super::{
    BANK,
    catalog::{self, CATALOG, Filter, Results},
};
use crate::ui::{DawApp, synth::LabTab};
use gpui::{
    AppContext, Context, Entity, FocusHandle, Focusable, KeyDownEvent, ScrollStrategy,
    Subscription, Task, UniformListScrollHandle, Window,
    component::input::{InputEvent, InputState},
};

#[derive(Default)]
pub(in crate::ui) struct Browser {
    pub(super) results: Results,
    pub(super) scroll: UniformListScrollHandle,
    pub(super) groups: gpui::ScrollHandle,
    pub(super) input: Option<Entity<InputState>>,
    pub(super) focus: Option<FocusHandle>,
    pub(super) compact: bool,
    previous: Option<FocusHandle>,
    sub: Option<Subscription>,
    save: Option<Task<()>>,
}
impl Browser {
    pub(in crate::ui) fn searching(&self, window: &Window, cx: &gpui::App) -> bool {
        self.input
            .as_ref()
            .is_some_and(|i| i.read(cx).focus_handle(cx).is_focused(window))
    }
    pub(in crate::ui) fn focused(&self, window: &Window) -> bool {
        self.focus.as_ref().is_some_and(|f| f.is_focused(window))
    }
    pub(super) fn focus_list(&self, window: &mut Window, cx: &mut Context<DawApp>) {
        if let Some(focus) = &self.focus {
            window.focus(focus, cx);
        }
    }
    fn rebuild(&mut self) {
        self.results.refresh(&CATALOG.items);
        self.scroll.scroll_to_item(0, ScrollStrategy::Top);
    }
    fn reveal(&self, id: usize) {
        if let Some(row) = self.results.position(Some(id)) {
            self.scroll.scroll_to_item(row, ScrollStrategy::Nearest);
        }
    }
    pub(in crate::ui) fn category(&self, name: &str) -> Option<&'static str> {
        self.active(name).map(|id| CATALOG.items[id].group)
    }
    pub(super) fn active(&self, name: &str) -> Option<usize> {
        self.results
            .last
            .filter(|&i| CATALOG.items[i].name == name)
            .or_else(|| CATALOG.names.get(name).copied())
    }
}

impl DawApp {
    pub(in crate::ui) fn lab_bank_tab(
        &mut self,
        target: LabTab,
        query: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let hint = self.lab_copy("lab_bank.search", "Search sounds or categories");
        let b = &mut self.synth_ui.lab_browser;
        let open = self.synth_ui.lab_tab == LabTab::Bank;
        self.synth_ui.lab_tab = target;
        if target != LabTab::Bank {
            if open && let Some(previous) = b.previous.take() {
                window.focus(&previous, cx);
            }
            b.input = None;
            b.sub = None;
            return;
        }
        if !open {
            b.previous = window.focused(cx);
        }
        if b.focus.is_none() {
            b.focus = Some(cx.focus_handle());
        }
        if b.save.as_ref().is_none_or(|t| t.is_ready()) {
            b.results.stars = catalog::favorites();
        }
        b.results
            .stars
            .retain(|key| CATALOG.keys.contains(key.as_str()));
        if let Some(text) = query {
            b.results.filter = Filter::All;
            b.results.query = text;
        }
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(hint)
                .default_value(b.results.query.clone())
        });
        b.sub = Some(cx.subscribe(&input, |s, input, e: &InputEvent, cx| {
            if matches!(e, InputEvent::Change) {
                let b = &mut s.synth_ui.lab_browser;
                let value = input.read(cx).value().to_string();
                if value != b.results.query {
                    b.results.query = value;
                    b.rebuild();
                    cx.notify();
                }
            }
        }));
        b.input = Some(input);
        b.results.refresh(&CATALOG.items);
        if let Some(id) = b.active(&self.synth.params.preset_name) {
            b.reveal(id);
        } else {
            b.scroll.scroll_to_item(0, ScrollStrategy::Top);
        }
        b.focus_list(window, cx);
    }

    pub(super) fn filter_bank(
        &mut self,
        filter: Filter,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let b = &mut self.synth_ui.lab_browser;
        b.results.filter = filter;
        b.rebuild();
        b.focus_list(window, cx);
        cx.notify();
    }
    pub(super) fn locate_lab_patch(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let b = &mut self.synth_ui.lab_browser;
        let active = b.active(&self.synth.params.preset_name);
        if b.results.position(active).is_none() {
            b.results.filter = Filter::All;
            b.results.query.clear();
            if let Some(input) = &b.input {
                input.update(cx, |s, cx| s.set_value("", window, cx));
            }
            b.rebuild();
        }
        if let Some(id) = active {
            b.reveal(id);
        }
        b.focus_list(window, cx);
        cx.notify();
    }

    pub(super) fn star_lab_patch(&mut self, id: usize, cx: &mut Context<Self>) {
        let b = &mut self.synth_ui.lab_browser;
        let key = CATALOG.items[id].key.clone();
        let on = !b.results.stars.remove(&key);
        if on {
            b.results.stars.insert(key.clone());
        }
        if b.results.filter == Filter::Stars {
            b.results.refresh(&CATALOG.items);
        }
        let previous = b.save.take();
        b.save = Some(cx.spawn(async move |this, cx| {
            if let Some(previous) = previous {
                previous.await;
            }
            let result = cx
                .background_executor()
                .spawn(async move { catalog::save_star(&key, on) })
                .await;
            if let Err(e) = result {
                let _ = this.update(cx, |s, cx| {
                    s.status_message = format!(
                        "Lab 440 · {} · {e}",
                        s.lab_copy("lab_bank.save_error", "Could not save favorites")
                    );
                    cx.notify();
                });
            }
        }));
        cx.notify();
    }

    pub(super) fn use_lab_patch(&mut self, id: usize) {
        let item = &CATALOG.items[id];
        if let Some(program) = item.factory {
            self.bank_factory(program);
        } else {
            self.install_synth_patch(BANK[id].params());
        }
        let b = &mut self.synth_ui.lab_browser;
        b.results.picked(id);
        b.reveal(id);
        self.status_message = format!("Lab 440 · {} · {}", item.group, item.title());
    }

    pub(in crate::ui) fn step_lab_bank(&mut self, delta: isize) -> bool {
        let b = &self.synth_ui.lab_browser;
        let name = &self.synth.params.preset_name;
        let open = self.synth_ui.lab_tab == LabTab::Bank;
        let active = b.active(name);
        if open
            || (active.is_some()
                && active == b.results.last
                && b.results.position(active).is_some())
        {
            if let Some(id) = b.results.step(active, delta) {
                self.use_lab_patch(id);
            }
            return true;
        }
        // A project can reopen on a local preset before the browser has been visited.
        if let Some(i) = active.filter(|&i| i < BANK.len()) {
            let id = (i as isize + delta).rem_euclid(BANK.len() as isize) as usize;
            self.use_lab_patch(id);
            return true;
        }
        false
    }

    pub(super) fn bank_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let b = &self.synth_ui.lab_browser;
        let key = event.keystroke.key.as_str();
        let m = event.keystroke.modifiers;
        let editing = b.searching(window, cx);
        if (m.control || m.platform) && key == "f" {
            if let Some(input) = &b.input {
                input.update(cx, |s, cx| s.focus(window, cx));
            }
        } else if m.control || m.platform || m.alt {
            return;
        } else {
            match key {
                "up" | "down" => {
                    self.step_lab_bank(if key == "up" { -1 } else { 1 });
                }
                "escape" if editing => b.focus_list(window, cx),
                "escape" => self.lab_bank_tab(LabTab::Panel, None, window, cx),
                "enter" => {
                    let current = b.active(&self.synth.params.preset_name);
                    let visible = b.results.position(current).is_some();
                    if !visible && let Some(&id) = b.results.hits.first() {
                        self.use_lab_patch(id);
                    }
                    if visible && !editing {
                        self.lab_bank_tab(LabTab::Panel, None, window, cx);
                    } else {
                        self.synth_ui.lab_browser.focus_list(window, cx);
                    }
                }
                _ => return,
            }
        }
        cx.stop_propagation();
        cx.notify();
    }
}
