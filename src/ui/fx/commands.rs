//! Menus, shortcuts, catalog, and commands all converge on the same operations.
use super::FxTarget;
use crate::ui::DawApp;
use elevate::{
    catalog,
    musical::fx::{FxEdit, FxKind, FxNode},
};
use gpui::{Context, Window};
impl DawApp {
    pub(in crate::ui) fn handle_fx_command(&mut self, command: &str) -> bool {
        if !command
            .split_whitespace()
            .next()
            .is_some_and(|c| c.starts_with("fx."))
        {
            return false;
        }
        if command == "fx.show" {
            self.show_fx();
            return true;
        }
        let result = self
            .selected_fx_target()
            .ok_or_else(|| "Select a track".to_string())
            .and_then(|target| self.execute_fx_at(target, command));
        if let Err(error) = result {
            self.status_message = error;
        }
        true
    }
    pub(in crate::ui) fn execute_fx_at(
        &mut self,
        target: FxTarget,
        command: &str,
    ) -> Result<(), String> {
        let parts = elevate::actions::tokenize(command)?;
        let Some(command) = parts.first().map(String::as_str) else {
            return Err("Empty FX action".into());
        };
        let selected = || {
            target
                .node
                .ok_or_else(|| "Select an effect or container".to_string())
        };
        let edit = match command {
            "fx.match" | "fx.match.reset" => {
                return self.match_fx_level(target.track, selected()?, command == "fx.match.reset");
            }
            "fx.dsp" => return self.edit_patch(target, &parts[1..]),
            "fx.panel" => {
                return self.edit_component_panel(
                    target,
                    parts.get(1).map_or("edit", String::as_str),
                    None,
                );
            }
            "fx.panel.label" => {
                return self.edit_component_panel(
                    target,
                    "label",
                    parts.get(1).map(String::as_str),
                );
            }
            "fx.convolver" => return self.insert_fx(target, elevate::musical::fx::cabinet::ID),
            "fx.spectrum" => {
                return self.insert_fx(target, elevate::devices::spectrum::ID);
            }
            "fx.spectrum.next" | "fx.spectrum.previous" | "fx.spectrum.reset" => {
                let id = selected()?;
                if !self
                    .fx_node(target)
                    .is_some_and(super::analyzers::is_analyzer)
                {
                    return Err("Select a Hay Spectrum node".into());
                }
                if command == "fx.spectrum.reset" {
                    self.fx.analyzers.reset(id);
                } else if let Some(view) = self
                    .fx
                    .analyzers
                    .views
                    .get_mut(&crate::audio::analyzer::tap::TapPoint::Output(id))
                {
                    view.mode = if command == "fx.spectrum.next" {
                        view.mode.next()
                    } else {
                        view.mode.previous()
                    };
                }
                return Ok(());
            }
            "fx.add" => {
                self.open_fx_palette(target);
                return Ok(());
            }
            "fx.parameter" => {
                if parts.len() != 3 {
                    return Err("Usage: fx.parameter <id> <value>".into());
                }
                let node = selected()?;
                if !self.lua_components.instances.contains_key(&node) {
                    return Err("Select a Lua audio component".into());
                }
                let parameter: u32 = parts[1].parse().map_err(|_| "Invalid control ID")?;
                let value: f32 = parts[2]
                    .replace(',', ".")
                    .parse()
                    .map_err(|_| "Invalid value")?;
                FxEdit::Parameter(node, parameter, value)
            }
            "fx.rename" | "fx.parameters" if parts.len() == 1 => {
                let command = if command == "fx.rename" {
                    "fx.rename"
                } else {
                    "fx.parameters"
                };
                self.request_fx_action(target, command);
                return Ok(());
            }
            "fx.container" | "fx.serial" | "fx.parallel" => {
                let chain = self
                    .fx_chain(target.track)
                    .ok_or("Track no longer exists")?;
                if target.node.is_some_and(|id| chain.find(id).is_none()) {
                    return Err("Destination no longer exists".into());
                }
                let parallel = command == "fx.parallel";
                let kind = if parallel {
                    FxKind::ParallelChain {
                        branches: Vec::new(),
                    }
                } else {
                    FxKind::SerialChain {
                        children: Vec::new(),
                    }
                };
                let name = match command {
                    "fx.parallel" => "Parallel",
                    "fx.serial" => "Serial",
                    _ => "Container",
                };
                FxEdit::Insert(FxNode::new(name, kind), chain.insertion_after(target.node))
            }
            "fx.mode.toggle" | "fx.mode.serial" | "fx.mode.parallel" => {
                let id = selected()?;
                let node = self.fx_node(target).ok_or("Container no longer exists")?;
                let next_parallel = match command {
                    "fx.mode.serial" => false,
                    "fx.mode.parallel" => true,
                    _ => !matches!(node.kind, FxKind::ParallelChain { .. }),
                };
                FxEdit::SetParallel(id, next_parallel)
            }
            "fx.rename" => FxEdit::Rename(selected()?, parts.get(1).ok_or("Missing name")?.clone()),
            "fx.parameters" => {
                let node = self.fx_node(target).ok_or("Effect no longer exists")?;
                if !matches!(&node.kind, FxKind::Effect { plugin_id: elevate::musical::track::TrackDevice::Hay { catalog_id }, .. } if catalog_id == "hay.utility")
                {
                    return Err("Gain is a Hay Utility parameter; open this effect's editor".into());
                }
                let value: f32 = parts
                    .get(1)
                    .ok_or("Missing gain")?
                    .replace(',', ".")
                    .parse()
                    .map_err(|_| "Invalid gain")?;
                if !value.is_finite() || !(0.0..=2.0).contains(&value) {
                    return Err("Gain must be between 0× and 2×".into());
                }
                FxEdit::Parameter(node.id, 0, value)
            }
            "fx.move.left" | "fx.move.right" => {
                let id = selected()?;
                let chain = self
                    .fx_chain(target.track)
                    .ok_or("Track no longer exists")?;
                let left = command == "fx.move.left";
                let target_id = sibling_neighbor(chain.nodes(), id, left).ok_or(if left {
                    "Already first in chain"
                } else {
                    "Already last in chain"
                })?;
                let place = if left {
                    elevate::musical::fx::FxPlacement::Before(target_id)
                } else {
                    elevate::musical::fx::FxPlacement::After(target_id)
                };
                FxEdit::Move(id, place)
            }
            "fx.duplicate" => FxEdit::Duplicate(selected()?),
            "fx.bypass" => FxEdit::Toggle(selected()?),
            "fx.remove" => FxEdit::Remove(selected()?),
            _ => return Err("Unknown FX action".into()),
        };
        self.edit_fx(target.track, edit)
    }
    pub(in crate::ui) fn open_fx_form(
        &mut self,
        target: FxTarget,
        command: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(node) = self.fx_node(target) else {
            self.status_message = "Select an effect or container".into();
            return;
        };
        if command == "fx.parameters" && node.children().is_some() {
            self.status_message = "Select an effect to edit parameters".into();
            return;
        }
        if command == "fx.parameters" {
            if self.lua_components.instances.contains_key(&node.id) {
                self.show_fx();
                self.status_message = "Component controls below Track FX".into();
                return;
            }
            if super::analyzers::is_analyzer(node) {
                self.show_fx();
                self.status_message = "Spectrum · switch view with < > · drag the node to change the analysis tap point".into();
                return;
            }
            if let Some(effect) = self.vst_effects.instances.get(&node.id) {
                effect.editor.open();
                return;
            }
            if matches!(
                node.kind,
                FxKind::Effect {
                    plugin_id: elevate::musical::track::TrackDevice::Vst3 { .. },
                    ..
                }
            ) {
                self.status_message = "VST3 has no instance: reload it from [+]".into();
                return;
            }
        }
        let id = if command == "fx.panel.label" {
            "action.fx.panel.label"
        } else if command == "fx.rename" {
            "action.fx.rename"
        } else {
            "action.fx.parameters"
        };
        if let Some(entry) = catalog::find(id) {
            if let Some(spec) = entry.action.parameters() {
                self.fx.form_target = Some(target);
                self.open_action_form(entry, spec, window, cx);
            }
        }
    }
}

fn sibling_neighbor(
    nodes: &[FxNode],
    id: elevate::musical::fx::FxId,
    left: bool,
) -> Option<elevate::musical::fx::FxId> {
    if let Some(pos) = nodes.iter().position(|n| n.id == id) {
        return if left {
            pos.checked_sub(1).and_then(|i| nodes.get(i)).map(|n| n.id)
        } else {
            nodes.get(pos + 1).map(|n| n.id)
        };
    }
    for node in nodes {
        if matches!(node.kind, FxKind::Crossover { .. }) {
            continue;
        }
        if let Some(children) = node.children()
            && let Some(found) = sibling_neighbor(children, id, left)
        {
            return Some(found);
        }
    }
    None
}
