//! Per-user layout and one instance-scoped preview. No project or engine state.
use super::{DawApp, FxId, FxTarget};
use elevate::scripting::audio_components::{
    AudioComponent,
    panel::{Accent, COMP, FACTORY, LIMIT, Panel},
};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
};

pub(in crate::ui) struct Panels {
    saved: Panel,
    pub draft: Option<Draft>,
    pub warning: Option<String>,
}

#[derive(Clone)]
pub(in crate::ui) struct Draft {
    pub id: FxId,
    pub panel: Panel,
    pub index: usize,
}

fn path() -> Result<PathBuf, String> {
    dirs::config_dir()
        .map(|p| p.join("hay-daw/components/panels/hay.fx.compressor.json"))
        .ok_or_else(|| "Missing config directory".into())
}

fn read(path: &Path, desc: &AudioComponent) -> Result<Panel, String> {
    match fs::symlink_metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Panel::parse(FACTORY.as_bytes(), desc);
        }
        Ok(meta) if meta.is_file() && meta.len() <= LIMIT as u64 => (),
        _ => return Err("Expected a regular panel file under 16 KiB".into()),
    }
    let mut bytes = Vec::new();
    fs::File::open(path)
        .and_then(|file| file.take((LIMIT + 1) as u64).read_to_end(&mut bytes))
        .map_err(|e| e.to_string())?;
    Panel::parse(&bytes, desc)
}

fn write(path: &Path, panel: &Panel) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(panel).map_err(|e| e.to_string())?;
    let dir = path.parent().ok_or("Missing panel directory")?;
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    if bytes.len() > LIMIT || dir.is_symlink() || path.is_symlink() {
        return Err("Unsafe panel path or size".into());
    }
    let temp = dir.join(format!(".panel-{:016x}.tmp", fastrand::u64(..)));
    let mut file = fs::File::create_new(&temp).map_err(|e| e.to_string())?;
    let result = file.write_all(&bytes).and_then(|_| file.sync_all());
    drop(file);
    result.and_then(|_| fs::rename(&temp, path)).map_err(|e| {
        let _ = fs::remove_file(temp);
        e.to_string()
    })
}

impl Panels {
    pub fn new(desc: &AudioComponent) -> Self {
        let (saved, warning) = match path().and_then(|p| read(&p, desc)) {
            Ok(panel) => (panel, None),
            Err(e) => (
                Panel::parse(FACTORY.as_bytes(), desc).expect("Bundled Hay Comp panel"),
                Some(e),
            ),
        };
        Self {
            saved,
            warning,
            draft: None,
        }
    }

    pub fn editing(&self, id: FxId) -> Option<&Draft> {
        self.draft.as_ref().filter(|d| d.id == id)
    }

    pub fn for_fx(&self, id: FxId) -> &Panel {
        self.editing(id).map_or(&self.saved, |d| &d.panel)
    }

    fn apply(
        &mut self,
        id: FxId,
        desc: &AudioComponent,
        op: &str,
        label: Option<&str>,
    ) -> Result<(), String> {
        if op == "edit" {
            if self.draft.as_ref().is_some_and(|d| d.id != id) {
                return Err("Save or cancel the other Hay Comp layout first".into());
            }
            self.draft.get_or_insert_with(|| Draft {
                id,
                panel: self.saved.clone(),
                index: 0,
            });
            return Ok(());
        }
        let mut d = self
            .editing(id)
            .ok_or("Open the Hay Comp panel editor first")?
            .clone();
        let n = d.panel.knobs.len();
        match op {
            "cancel" => {
                self.draft = None;
                return Ok(());
            }
            "save" => {
                d.panel.validate(desc)?;
                write(&path()?, &d.panel)?;
                self.saved = d.panel;
                self.warning = None;
                self.draft = None;
                return Ok(());
            }
            "factory" => {
                d.panel = Panel::parse(FACTORY.as_bytes(), desc)?;
                d.index = 0;
            }
            "reload" => {
                d.panel = read(&path()?, desc)?;
                d.index = 0;
                self.warning = None;
            }
            "previous" => d.index = (d.index + n - 1) % n,
            "next" => d.index = (d.index + 1) % n,
            "left" | "right" => {
                let destination = if op == "left" {
                    d.index.saturating_sub(1)
                } else {
                    (d.index + 1).min(n - 1)
                };
                d.panel.knobs.swap(d.index, destination);
                d.index = destination;
            }
            "label" => {
                d.panel.knobs[d.index].label =
                    Some(label.ok_or("Missing label")?.trim().to_string())
            }
            "visible" => d.panel.knobs[d.index].hidden ^= true,
            "accent" => {
                let accent = &mut d.panel.knobs[d.index].accent;
                *accent = match accent {
                    Accent::Auto => Accent::Accent,
                    Accent::Accent => Accent::Cyan,
                    Accent::Cyan => Accent::Amber,
                    Accent::Amber => Accent::Auto,
                };
            }
            "meter" => d.panel.meter ^= true,
            "curve" => d.panel.curve ^= true,
            "pressure" => d.panel.pressure.enabled ^= true,
            _ => return Err("Unknown panel operation".into()),
        }
        d.panel.validate(desc)?;
        self.draft = Some(d);
        Ok(())
    }
}

impl DawApp {
    pub(in crate::ui) fn edit_component_panel(
        &mut self,
        target: FxTarget,
        op: &str,
        label: Option<&str>,
    ) -> Result<(), String> {
        let id = self.fx_node(target).ok_or("Select Hay Comp")?.id;
        let components = &mut self.lua_components;
        let desc = components
            .instances
            .get(&id)
            .map(|e| e.descriptor())
            .filter(|d| d.id == COMP)
            .ok_or("Select Hay Comp")?;
        if components
            .panels
            .draft
            .as_ref()
            .is_some_and(|d| !components.instances.contains_key(&d.id))
        {
            components.panels.draft = None;
        }
        components.panels.apply(id, desc, op, label)?;
        if op == "save" {
            self.status_message = self.tr("panel.saved").to_string();
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use elevate::scripting::audio_components::parse;

    #[test]
    fn layout_preview_is_local_and_cancel_restores_the_saved_panel() {
        let desc = parse(include_str!(
            "../../../assets/scripts/components/audio/compressor.lua"
        ))
        .unwrap();
        let factory = Panel::parse(FACTORY.as_bytes(), &desc).unwrap();
        let mut panels = Panels {
            saved: factory.clone(),
            draft: None,
            warning: None,
        };
        let a = FxId(11);
        let b = FxId(12);
        for op in ["edit", "right", "pressure", "visible"] {
            panels.apply(a, &desc, op, None).unwrap();
        }
        panels.apply(a, &desc, "label", Some("Umbral")).unwrap();
        assert_eq!(panels.for_fx(a).knobs[1].label.as_deref(), Some("Umbral"));
        assert!(panels.for_fx(a).pressure.enabled);
        assert_eq!(*panels.for_fx(b), factory);
        assert!(panels.apply(b, &desc, "edit", None).is_err());
        assert!(
            panels
                .apply(a, &desc, "label", Some("exceeds twelve characters"))
                .is_err()
        );
        assert_eq!(panels.for_fx(a).knobs[1].label.as_deref(), Some("Umbral"));
        panels.apply(a, &desc, "cancel", None).unwrap();
        assert_eq!(*panels.for_fx(a), factory);
    }

    #[test]
    fn profile_roundtrip_and_replacement() {
        let desc = parse(include_str!(
            "../../../assets/scripts/components/audio/compressor.lua"
        ))
        .unwrap();
        let dir = std::env::temp_dir().join(format!("jap-profile-{:016x}", fastrand::u64(..)));
        let path = dir.join("panel.json");
        let mut p = read(&path, &desc).unwrap();
        write(&path, &p).unwrap();
        p.pressure.enabled = true;
        p.knobs[1].hidden = true;
        write(&path, &p).unwrap();
        assert_eq!(read(&path, &desc).unwrap(), p);
        fs::write(&path, b"{}").unwrap();
        assert!(read(&path, &desc).is_err());
        fs::remove_file(&path).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}
