//! Los menús, atajos, catálogo y comandos convergen en las mismas operaciones.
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
            .ok_or_else(|| "Selecciona una pista".to_string())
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
            return Err("Acción FX vacía".into());
        };
        let selected = || {
            target
                .node
                .ok_or_else(|| "Selecciona un efecto o contenedor".to_string())
        };
        let edit = match command {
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
                    return Err("Selecciona un nodo Hay Spectrum".into());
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
                    return Err("Uso: fx.parameter <id> <valor>".into());
                }
                let node = selected()?;
                if !self.lua_components.instances.contains_key(&node) {
                    return Err("Selecciona un componente de audio Lua".into());
                }
                let parameter: u32 = parts[1].parse().map_err(|_| "ID de control inválido")?;
                let value: f32 = parts[2]
                    .replace(',', ".")
                    .parse()
                    .map_err(|_| "Valor inválido")?;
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
                let chain = self.fx_chain(target.track).ok_or("La pista ya no existe")?;
                if target.node.is_some_and(|id| chain.find(id).is_none()) {
                    return Err("El destino ya no existe".into());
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
                    "fx.parallel" => "Paralelo",
                    "fx.serial" => "Serie",
                    _ => "Contenedor",
                };
                FxEdit::Insert(FxNode::new(name, kind), chain.insertion_after(target.node))
            }
            "fx.mode.toggle" | "fx.mode.serial" | "fx.mode.parallel" => {
                let id = selected()?;
                let node = self.fx_node(target).ok_or("El contenedor ya no existe")?;
                let next_parallel = match command {
                    "fx.mode.serial" => false,
                    "fx.mode.parallel" => true,
                    _ => !matches!(node.kind, FxKind::ParallelChain { .. }),
                };
                FxEdit::SetParallel(id, next_parallel)
            }
            "fx.rename" => {
                FxEdit::Rename(selected()?, parts.get(1).ok_or("Falta el nombre")?.clone())
            }
            "fx.parameters" => {
                let node = self.fx_node(target).ok_or("El efecto ya no existe")?;
                if !matches!(&node.kind, FxKind::Effect { plugin_id: elevate::musical::track::TrackDevice::Hay { catalog_id }, .. } if catalog_id == "hay.utility")
                {
                    return Err(
                        "La ganancia es un parámetro de Hay Utility; abre el editor de este efecto"
                            .into(),
                    );
                }
                let value: f32 = parts
                    .get(1)
                    .ok_or("Falta la ganancia")?
                    .replace(',', ".")
                    .parse()
                    .map_err(|_| "Ganancia inválida")?;
                if !value.is_finite() || !(0.0..=2.0).contains(&value) {
                    return Err("Ganancia entre 0× y 2×".into());
                }
                FxEdit::Parameter(node.id, 0, value)
            }
            "fx.duplicate" => FxEdit::Duplicate(selected()?),
            "fx.bypass" => FxEdit::Toggle(selected()?),
            "fx.remove" => FxEdit::Remove(selected()?),
            _ => return Err("Acción FX desconocida".into()),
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
            self.status_message = "Selecciona un efecto o contenedor".into();
            return;
        };
        if command == "fx.parameters" && node.children().is_some() {
            self.status_message = "Selecciona un efecto para editar parámetros".into();
            return;
        }
        if command == "fx.parameters" {
            if self.lua_components.instances.contains_key(&node.id) {
                self.show_fx();
                self.status_message = "Controles del componente debajo de Track FX".into();
                return;
            }
            if super::analyzers::is_analyzer(node) {
                self.show_fx();
                self.status_message = "Spectrum · cambia vista con < > · arrastra el nodo para cambiar el punto de análisis".into();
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
                self.status_message = "VST3 sin instancia: vuelve a cargarlo desde [+]".into();
                return;
            }
        }
        let id = if command == "fx.rename" {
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
