//! Lua component registry and instances; the audio callback only sees prepared plans.
pub(super) mod panels;
pub(super) mod patch;
mod restore;
use super::{DawApp, fx::FxTarget};
use crate::audio::effects::ComponentEffect;
use elevate::{
    ProcessSpec,
    devices::audio_component::AudioComponentDevice,
    musical::{
        fx::{FxEdit, FxId, FxKind, FxNode},
        track::TrackDevice,
    },
    scripting::audio_components::{AudioComponent, parse},
};
use gpui::{AppContext, Context, Task};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::Arc,
};

pub(super) struct LuaComponents {
    pub panels: panels::Panels,
    pub patches: BTreeMap<FxId, patch::Editor>,
    pub registry: BTreeMap<String, Arc<AudioComponent>>,
    pub instances: BTreeMap<FxId, Arc<ComponentEffect>>,
    pub task: Option<Task<()>>,
}

impl LuaComponents {
    fn bundled() -> BTreeMap<String, Arc<AudioComponent>> {
        [
            include_str!("../../assets/scripts/components/audio/double_volume.lua"),
            include_str!("../../assets/scripts/components/audio/filter.lua"),
            include_str!("../../assets/scripts/components/audio/compressor.lua"),
            include_str!("../../assets/scripts/components/audio/limiter.lua"),
            include_str!("../../assets/scripts/components/audio/echo.lua"),
            include_str!("../../assets/scripts/components/audio/reverb.lua"),
            include_str!("../../assets/scripts/components/audio/transient_shaper.lua"),
            include_str!("../../assets/scripts/components/audio/saturator.lua"),
            include_str!("../../assets/scripts/components/audio/ott.lua"),
            include_str!("../../assets/scripts/components/audio/utility_pro.lua"),
            include_str!("../../assets/scripts/components/audio/shaper.lua"),
            include_str!("../../assets/scripts/components/audio/disperser.lua"),
            include_str!("../../assets/scripts/components/audio/modulation.lua"),
            include_str!("../../assets/scripts/components/audio/multiband_filter.lua"),
            include_str!("../../assets/scripts/components/audio/grain_cloud.lua"),
            include_str!("../../assets/scripts/components/audio/grain_harmony.lua"),
            include_str!("../../assets/scripts/components/audio/grain_reverse.lua"),
            include_str!("../../assets/scripts/components/audio/lab440_auto_filter.lua"),
            include_str!("../../assets/scripts/components/audio/lab440_bjt.lua"),
            include_str!("../../assets/scripts/components/audio/lab440_follower.lua"),
            include_str!("../../assets/scripts/components/audio/lab440_rc_env.lua"),
            include_str!("../../assets/scripts/components/audio/lab440_slew.lua"),
            include_str!("../../assets/scripts/components/audio/lab_drive.lua"),
            include_str!("../../assets/scripts/components/audio/lab440_drive.lua"),
            include_str!("../../assets/scripts/components/audio/lab440_ensemble.lua"),
            include_str!("../../assets/scripts/components/audio/lab440_cap_osc.lua"),
            include_str!("../../assets/scripts/components/audio/erosion.lua"),
        ]
        .into_iter()
        .map(|source| {
            let descriptor = parse(source).expect("Invalid bundled Lua component");
            (descriptor.id.clone(), Arc::new(descriptor))
        })
        .collect()
    }

    pub fn new() -> Self {
        Self::startup(user_directory())
    }

    // Populate the catalog before opening a project passed to the desktop launcher.
    // A broken user descriptor must not hide the other effects on a cold start.
    fn startup(user: Option<PathBuf>) -> Self {
        let mut registry = Self::bundled();
        if let Some(root) = user
            && let Err(error) = scan_into(vec![(root, false)], &mut registry, ScanMode::Startup)
        {
            eprintln!("Lua FX: {error}");
        }
        Self {
            patches: BTreeMap::new(),
            panels: panels::Panels::new(
                &registry[elevate::scripting::audio_components::panel::COMP],
            ),
            registry,
            instances: BTreeMap::new(),
            task: None,
        }
    }
}

fn user_directory() -> Option<PathBuf> {
    dirs::config_dir().map(|root| root.join("hay-daw/components/audio"))
}

fn scan() -> Result<BTreeMap<String, Arc<AudioComponent>>, String> {
    let mut roots = vec![(
        elevate::paths::bundled_asset_dir("assets/scripts/components/audio"),
        true,
    )];
    if let Some(root) = user_directory() {
        roots.push((root, false));
    }
    let mut registry = scan_roots(roots)?;
    // Portable builds and desktop launchers may use an older assets directory.
    // Prefer actual edited files, retaining embedded devices absent on disk.
    for (id, descriptor) in LuaComponents::bundled() {
        registry.entry(id).or_insert(descriptor);
    }
    Ok(registry)
}

enum ScanMode {
    Startup,
    Reload,
}

fn scan_roots(
    roots: Vec<(PathBuf, bool)>,
) -> Result<BTreeMap<String, Arc<AudioComponent>>, String> {
    let mut registry = BTreeMap::new();
    scan_into(roots, &mut registry, ScanMode::Reload)?;
    Ok(registry)
}

fn scan_into(
    roots: Vec<(PathBuf, bool)>,
    registry: &mut BTreeMap<String, Arc<AudioComponent>>,
    mode: ScanMode,
) -> Result<(), String> {
    let mut total = 0usize;
    for (root, bundled) in roots {
        if !root.exists() {
            continue;
        }
        if std::fs::symlink_metadata(&root)
            .map_err(|e| e.to_string())?
            .file_type()
            .is_symlink()
        {
            return Err(format!(
                "{}: symlinked directory not supported",
                root.display()
            ));
        }
        let mut paths = Vec::new();
        for item in std::fs::read_dir(&root)
            .map_err(|e| e.to_string())?
            .take(1025)
        {
            let item = item.map_err(|e| e.to_string())?;
            paths.push(item.path());
        }
        if paths.len() > 1024 {
            return Err(format!("{}: too many entries", root.display()));
        }
        paths.sort();
        for path in paths {
            if path.extension().is_none_or(|ext| ext != "lua") {
                continue;
            }
            if registry.len() >= 128 {
                return Err("Too many Lua components".into());
            }
            let result = load_component(&path, bundled, &mut total).and_then(|component| {
                if registry.contains_key(&component.id) {
                    return Err("duplicate ID".into());
                }
                registry.insert(component.id.clone(), component);
                Ok(())
            });
            if let Err(error) = result {
                let message = format!("{}: {error}", path.display());
                match mode {
                    ScanMode::Startup => eprintln!("Lua FX: {message}"),
                    ScanMode::Reload => return Err(message),
                }
            }
        }
    }
    Ok(())
}

fn load_component(
    path: &Path,
    bundled: bool,
    total: &mut usize,
) -> Result<Arc<AudioComponent>, String> {
    let metadata = std::fs::symlink_metadata(path).map_err(|e| e.to_string())?;
    if !metadata.file_type().is_file() {
        return Err("regular files only".into());
    }
    if metadata.len() > 256 * 1024 {
        return Err("exceeds 256 KiB".into());
    }
    if *total + metadata.len() as usize > 8 * 1024 * 1024 {
        return Err("Too many Lua components".into());
    }
    *total += metadata.len() as usize;
    let source = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let component = Arc::new(parse(&source)?);
    if !bundled && component.id.starts_with("hay.") {
        return Err("hay.* is reserved".into());
    }
    let spec = ProcessSpec::new(48_000.0).map_err(|e| e.to_string())?;
    AudioComponentDevice::new(component.clone(), spec).map_err(|e| format!("prepare: {e}"))?;
    Ok(component)
}

impl DawApp {
    pub(super) fn reload_lua_components(&mut self, cx: &mut Context<Self>) {
        if self.lua_components.task.is_some() {
            self.status_message = "Component reload already in progress".into();
            return;
        }
        self.status_message = "Reloading Lua components…".into();
        let work = cx.background_spawn(async { scan() });
        self.lua_components.task = Some(cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                this.lua_components.task = None;
                match result {
                    Ok(registry) => {
                        this.palette.replace_components(
                            registry
                                .values()
                                .map(|c| (c.id.clone(), c.name.clone(), c.description.clone()))
                                .collect(),
                        );
                        this.status_message =
                            format!("{} Lua components registered", registry.len());
                        this.lua_components.registry = registry;
                    }
                    Err(error) => this.status_message = format!("{error} · Previous registry kept"),
                }
                cx.notify();
            });
        }));
    }

    pub(super) fn insert_lua_component(
        &mut self,
        target: FxTarget,
        id: &str,
    ) -> Result<(), String> {
        let descriptor = self
            .lua_components
            .registry
            .get(id)
            .cloned()
            .ok_or("Lua component not registered")?;
        let chain = self.fx_chain(target.track).ok_or("Track does not exist")?;
        if target.node.is_some_and(|id| chain.find(id).is_none()) {
            return Err("FX target does not exist".into());
        }
        let placement = chain.insertion_after(target.node);
        let mut parameters: BTreeMap<u32, f32> = descriptor
            .controls
            .iter()
            .map(|c| (c.id, c.insert_value()))
            .collect();
        // A missing quality parameter in a V1 project means native rate.
        if descriptor.id == elevate::primitives::lab_drive::ID {
            parameters.insert(24, 1.);
            parameters.insert(29, 1.);
        }
        // Keep the serialized fallback for older sessions. Only fresh inserts
        // get the gentler low-end balance measured on the 808 bank.
        if descriptor.id == "hay.fx.ott"
            && parameters.get(&elevate::scripting::audio_components::SOUND) == Some(&2.)
        {
            parameters.insert(0, 25.);
            parameters.insert(8, 40.);
        }
        let rate = self.settings.audio.saved.sample_rate.unwrap_or(48_000);
        let effect = ComponentEffect::prepare(descriptor.clone(), rate)?;
        for (&control, &value) in &parameters {
            effect.set(control, value)?;
        }
        let node = FxNode::new(
            descriptor.name.clone(),
            FxKind::Effect {
                plugin_id: TrackDevice::Hay {
                    catalog_id: descriptor.id.clone(),
                },
                parameters,
            },
        );
        let fx_id = node.id;
        effect.set_bpm(self.timeline.tempo.bpm() as f32);
        self.lua_components.instances.insert(fx_id, effect);
        if let Err(error) = self.edit_fx(target.track, FxEdit::Insert(node, placement)) {
            self.lua_components.instances.remove(&fx_id);
            return Err(error);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn startup_keeps_user_fx_beside_bad_files_and_protects_factory_ids() {
        let root = std::env::temp_dir().join(format!(
            "jap-cold-fx-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&root).unwrap();
        let factory = include_str!("../../assets/scripts/components/audio/double_volume.lua");
        let custom = factory
            .replace("hay.fx.double_volume", "user.fx.echo_test")
            .replace("Hay Double Volume", "My Echo");
        for (name, source) in [
            ("a.lua", "return {}"),
            ("b.lua", custom.as_str()),
            ("c.lua", &custom.replace("My Echo", "Duplicate")),
            ("d.lua", &factory.replace("Hay Double Volume", "Override")),
        ] {
            std::fs::write(root.join(name), source).unwrap();
        }
        let bank = LuaComponents::startup(Some(root.clone()));
        std::fs::remove_dir_all(root).unwrap();
        assert_eq!(bank.registry["user.fx.echo_test"].name, "My Echo");
        assert_eq!(
            bank.registry["hay.fx.double_volume"].name,
            "Hay Double Volume"
        );
        assert_eq!(bank.registry.len(), LuaComponents::bundled().len() + 1);
    }

    #[test]
    fn bad_reload_keeps_the_previous_component_and_instance_descriptor() {
        let old = LuaComponents::startup(None);
        let descriptor = old.registry["hay.fx.double_volume"].clone();
        let effect = ComponentEffect::prepare(descriptor.clone(), 48_000).unwrap();
        let root = std::env::temp_dir().join(format!(
            "hay-lua-components-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&root).unwrap();
        let updated = include_str!("../../assets/scripts/components/audio/double_volume.lua")
            .replace("Hay Double Volume", "Hay Double Volume v2");
        std::fs::write(root.join("component.lua"), updated).unwrap();
        let candidate = scan_roots(vec![(root.clone(), true)]).unwrap();
        assert_eq!(
            candidate["hay.fx.double_volume"].name,
            "Hay Double Volume v2"
        );
        assert_eq!(effect.descriptor().name, "Hay Double Volume");
        std::fs::remove_file(root.join("component.lua")).unwrap();
        std::fs::write(root.join("bad.lua"), "return { api_version = 1 }").unwrap();
        let result = scan_roots(vec![(root.clone(), false)]);
        std::fs::remove_dir_all(root).unwrap();
        assert!(result.is_err());
        assert!(old.registry.contains_key("hay.fx.double_volume"));
        assert!(Arc::ptr_eq(effect.descriptor(), &descriptor));
    }
}
