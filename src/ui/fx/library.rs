//! Rack presets can be loaded onto a track or paired with a new MIDI synth.
mod creative;

use super::{
    device_presets::{FxDevicePreset, presets_for_device},
    presets::fx_presets_dir,
};
use crate::audio::effects::ComponentEffect;
use crate::ui::{DawApp, lua_components::LuaComponents};
use elevate::musical::fx::FxId;
use elevate::musical::{
    fx::{
        FxChain, FxEdit, FxKind, FxNode,
        wiring::{Cable, INPUT, OUTPUT, Pin, Wiring},
    },
    track::{TrackDevice, TrackId},
};
use gpui::{Context, Window};
use std::{collections::BTreeMap, path::PathBuf, sync::Arc};

#[derive(Clone)]
pub(in crate::ui) struct Preset {
    pub name: String,
    pub category: String,
    source: Source,
}
#[derive(Clone)]
enum Source {
    Saved(PathBuf),
    Creative(&'static creative::Rack),
    Rack(Recipe),
    Device(String, FxDevicePreset),
}

impl Preset {
    pub(in crate::ui) fn aliases(&self) -> &[&'static str] {
        match &self.source {
            Source::Creative(rack) => &rack.titles,
            _ => &[],
        }
    }

    pub(in crate::ui) fn collection(&self) -> &'static str {
        match &self.source {
            Source::Saved(_) => "saved",
            Source::Creative(_) => "creative",
            Source::Rack(_) => "racks",
            Source::Device(..) => "devices",
        }
    }
}

#[derive(Clone, Copy)]
enum Recipe {
    AutoFilter,
    DynamicDrive,
    Salsa,
    Nebula,
    Aurora,
    Pulse,
}

pub(in crate::ui) fn starters() -> impl Iterator<Item = Preset> {
    let language = crate::ui::i18n::active_language();
    [0, 9, 3, 6]
        .into_iter()
        .filter_map(move |index| creative::entries(language).nth(index))
}
pub(in crate::ui) fn scan() -> Vec<Preset> {
    let mut all = vec![];
    if let Ok(entries) = std::fs::read_dir(fx_presets_dir()) {
        for file in entries.flatten() {
            let path = file.path();
            if path
                .extension()
                .is_some_and(|x| x.eq_ignore_ascii_case("haychain"))
                && file.file_type().is_ok_and(|t| t.is_file())
            {
                all.push(Preset {
                    name: path
                        .file_stem()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned(),
                    category: ".haychain".into(),
                    source: Source::Saved(path),
                });
            }
        }
    }
    all.sort_by_key(|p| p.name.to_lowercase());
    all.extend(creative::entries(crate::ui::i18n::active_language()));
    for (name, category, recipe) in [
        (
            "Lab 440 Auto Filter",
            "Follower → BJT Ladder",
            Recipe::AutoFilter,
        ),
        (
            "Lab Drive · Dynamic",
            "Follower → Drive CV",
            Recipe::DynamicDrive,
        ),
        ("Salsa", "Filter + Comp", Recipe::Salsa),
        ("Nebula", "Grain Cloud + Harmony", Recipe::Nebula),
        ("Aurora", "Grain Reverse + Cloud", Recipe::Aurora),
        ("Pulse", "Grain Harmony + Reverse", Recipe::Pulse),
    ] {
        if !all.iter().any(|p| p.name.eq_ignore_ascii_case(name)) {
            all.push(Preset {
                name: name.into(),
                category: category.into(),
                source: Source::Rack(recipe),
            });
        }
    }
    for (id, label, _) in crate::ui::palette::catalog_defaults::default_components() {
        for &preset in presets_for_device(&id) {
            all.push(Preset {
                name: preset.name.into(),
                category: label.trim_start_matches("Hay ").into(),
                source: Source::Device(id.clone(), preset),
            });
        }
    }
    all
}
fn device(bank: &LuaComponents, id: &str, values: &[(u32, f32)]) -> Result<FxNode, String> {
    let desc = bank
        .registry
        .get(id)
        .ok_or_else(|| format!("Missing component {id}"))?;
    let mut parameters = std::collections::BTreeMap::new();
    for c in &desc.controls {
        parameters.insert(c.id, c.insert_value());
    }
    for &(key, v) in values {
        if !desc.controls.iter().any(|c| c.id == key && c.accepts(v)) {
            return Err(format!("Invalid {id} preset parameter {key} = {v}"));
        }
        parameters.insert(key, v);
    }
    Ok(FxNode::new(
        desc.name.clone(),
        FxKind::Effect {
            plugin_id: TrackDevice::Hay {
                catalog_id: id.into(),
            },
            parameters,
        },
    ))
}
fn factory(bank: &LuaComponents, source: &Source) -> Result<FxChain, String> {
    let grain = |id: &str, i: usize| {
        device(
            bank,
            id,
            presets_for_device(id)
                .get(i)
                .ok_or("Missing grain preset")?
                .params,
        )
    };
    let cloud = "hay.fx.grain_cloud";
    let harmony = "hay.fx.grain_harmony";
    let reverse = "hay.fx.grain_reverse";
    let (nodes, routes): (_, &[(u8, u8, u8)]) = match source {
        Source::Saved(_) => return Err("Expected factory preset".into()),
        Source::Creative(rack) => return rack.build(bank),
        Source::Device(id, p) => return FxChain::restore(vec![device(bank, id, p.params)?]),
        Source::Rack(Recipe::AutoFilter | Recipe::DynamicDrive) => (
            vec![
                device(bank, "hay.fx.lab440_follower", &[])?,
                if matches!(source, Source::Rack(Recipe::DynamicDrive)) {
                    device(
                        bank,
                        "hay.fx.lab_drive",
                        &[
                            (17, 55.),
                            (22, 25.),
                            (24, 1.),
                            (28, 35.),
                            (29, 1.),
                            (30, 50.),
                        ],
                    )?
                } else {
                    device(bank, "hay.fx.lab440_bjt", &[])?
                },
            ],
            &[(INPUT, 1, 0), (1, 2, 0), (2, OUTPUT, 0)],
        ),
        Source::Rack(Recipe::Salsa) => (
            vec![
                device(bank, "hay.fx.filter", &[(0, 120.), (2, 1.)])?,
                device(
                    bank,
                    "hay.fx.compressor",
                    &[
                        (0, -26.),
                        (1, 4.),
                        (2, 12.),
                        (3, 115.),
                        (4, 8.),
                        (5, 2.),
                        (6, 100.),
                        (7, 1.),
                    ],
                )?,
            ],
            &[
                (INPUT, 1, 0),
                (1, 2, 1),
                (INPUT, 2, 0),
                (2, OUTPUT, 0),
                (INPUT, OUTPUT, 0),
            ],
        ),
        Source::Rack(Recipe::Nebula) => (
            vec![grain(cloud, 0)?, grain(harmony, 0)?],
            &[(INPUT, 1, 0), (INPUT, 2, 0), (1, OUTPUT, 0), (2, OUTPUT, 0)],
        ),
        Source::Rack(Recipe::Aurora) => (
            vec![grain(reverse, 1)?, grain(cloud, 2)?],
            &[(INPUT, 1, 0), (1, 2, 0), (2, OUTPUT, 0)],
        ),
        Source::Rack(Recipe::Pulse) => (
            vec![grain(harmony, 1)?, grain(reverse, 0)?],
            &[(INPUT, 1, 0), (1, 2, 0), (1, OUTPUT, 0), (2, OUTPUT, 0)],
        ),
    };
    let mut chain = FxChain::restore(nodes)?;
    let mut w = Wiring::default();
    for ch in 0..2 {
        for &(a, b, bus) in routes {
            w.0.push(Cable(Pin(a, 0, ch), Pin(b, bus, ch)));
        }
    }
    if matches!(
        source,
        Source::Rack(Recipe::AutoFilter | Recipe::DynamicDrive)
    ) {
        w.0.push(Cable(Pin(1, 1, 0), Pin(2, 1, 0)));
    }
    chain.apply(FxEdit::Wiring(Some(w)))?;
    Ok(chain)
}
// Track creation synchronizes the live racks and retires unowned processors.
// Keep new instances private until their chain has a destination.
struct PreparedPreset {
    chain: FxChain,
    instances: BTreeMap<FxId, Arc<ComponentEffect>>,
}

impl PreparedPreset {
    fn new(bank: &LuaComponents, source: &Source, rate: u32) -> Result<Self, String> {
        let chain = factory(bank, source)?;
        let instances =
            crate::ui::project::effects::prepare_components(&[], &chain, &bank.registry, rate)?;
        Ok(Self { chain, instances })
    }

    fn attach(self, bank: &mut LuaComponents) -> FxChain {
        bank.instances.extend(self.instances);
        self.chain
    }
}

impl DawApp {
    pub(in crate::ui) fn start_with_preset(
        &mut self,
        p: Preset,
        piano: bool,
        cx: &mut Context<Self>,
    ) {
        if !self.tracks.is_empty() || self.import_task.is_some() {
            return;
        }
        let rate = self.settings.audio.saved.sample_rate.unwrap_or(48_000);
        let prepared = match PreparedPreset::new(&self.lua_components, &p.source, rate) {
            Ok(c) => c,
            Err(e) => {
                self.status_message = e;
                cx.notify();
                return;
            }
        };
        self.commit_history_now("");
        self.insert_audio_track_at_end();
        if self.tracks.len() != 1 {
            return;
        }
        self.tracks[0].name = p.name.clone().into();
        if piano {
            self.add_coopiano(0);
        }
        let id = self.tracks[0].id;
        self.show_track_fx_for(id);
        self.fx.rack_tree_mode = false;
        let chain = prepared.attach(&mut self.lua_components);
        self.install_loaded_fx_chain(id, chain, &p.name);
        self.commit_history_now(format!("FX · {}", p.name));
        cx.notify();
    }
    pub(in crate::ui) fn open_library_preset(
        &mut self,
        p: Preset,
        new_synth: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if new_synth || self.tracks.is_empty() {
            let count = self.tracks.len();
            self.insert_audio_track_at_end();
            if self.tracks.len() <= count || !self.track_accepts_clips(self.cursor_row) {
                return;
            }
            self.add_synth(self.cursor_row);
            self.tracks[self.cursor_row].name = p.name.clone().into();
        }
        let Some(track) = self.tracks.get(self.cursor_row) else {
            return;
        };
        self.drop_library_preset(track.id, p, window, cx);
    }
    pub(in crate::ui) fn drop_library_preset(
        &mut self,
        id: TrackId,
        p: Preset,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(track) = self.tracks.iter().find(|t| t.id == id) else {
            return;
        };
        if self.is_track_frozen(id) {
            self.status_message = self.tr("start.frozen").into();
            return;
        }
        if !track.chain.nodes().is_empty() {
            self.confirm_rack_replacement(id, p, window, cx);
        } else {
            self.activate_preset(id, p, cx);
        }
    }
    pub(in crate::ui) fn activate_preset(
        &mut self,
        id: TrackId,
        p: Preset,
        cx: &mut Context<Self>,
    ) {
        let Some(index) = self.tracks.iter().position(|t| t.id == id) else {
            return;
        };
        self.select_track(index, false, false);
        self.show_track_fx_for(id);
        if let Source::Saved(path) = &p.source {
            self.load_fx_chain_preset_from_path(id, path, cx);
            return;
        }
        let rate = self.settings.audio.saved.sample_rate.unwrap_or(48_000);
        match PreparedPreset::new(&self.lua_components, &p.source, rate) {
            Ok(prepared) => {
                let creative = matches!(&p.source, Source::Creative(_));
                if creative {
                    // Preserve pending knob edits as the state Undo returns to.
                    self.commit_history_now("");
                    self.fx.rack_tree_mode = false;
                }
                let chain = prepared.attach(&mut self.lua_components);
                if let Source::Device(_, preset) = p.source {
                    self.fx
                        .active_device_preset
                        .insert(chain.nodes()[0].id, preset.name);
                    self.fx.rack_tree_mode = false;
                }
                self.install_loaded_fx_chain(id, chain, &p.name);
                if creative {
                    self.commit_history_now(format!("FX · {}", p.name));
                }
            }
            Err(e) => self.status_message = e,
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn starters_survive_empty_track_sync_and_pass_audio_on_first_install() {
        use crate::audio::effects::compile_live;
        let mut bank = LuaComponents::new();
        let presets: Vec<_> = starters().collect();
        assert_eq!(presets.len(), 4);
        for preset in presets {
            let staged = PreparedPreset::new(&bank, &preset.source, 48_000).unwrap();
            // Inserting into an empty arrangement retires every unowned instance.
            bank.instances.clear();
            let mut chain = FxChain::default();
            chain.replace_with(staged.attach(&mut bank));
            let (plan, _) = compile_live(
                &chain,
                &BTreeMap::new(),
                &bank.instances,
                &BTreeMap::new(),
                0,
            )
            .unwrap_or_else(|e| panic!("{}: {e}", preset.name));
            let mut frames = [[0_f32; 2]; 4096];
            frames[0] = [0.15, -0.09];
            for block in frames.chunks_mut(256) {
                plan.process(block, 48_000);
            }
            assert!(frames.iter().flatten().all(|x| x.is_finite()));
            for channel in 0..2 {
                assert!(
                    frames.iter().any(|v| v[channel].abs() > 1e-5),
                    "{}",
                    preset.name
                );
            }
        }
    }

    #[test]
    fn factory_presets_validate_and_keep_their_connections() {
        let bank = LuaComponents::new();
        let mut count = 0;
        for preset in scan() {
            if matches!(preset.source, Source::Saved(_)) {
                continue;
            }
            let chain =
                factory(&bank, &preset.source).unwrap_or_else(|e| panic!("{}: {e}", preset.name));
            let bytes = elevate::project::encode_chain_preset(&chain).unwrap();
            let copy = elevate::project::decode_chain_preset(&bytes).unwrap();
            assert_eq!(chain.wiring(), copy.wiring());
            if let Some(w) = copy.wiring() {
                w.order(copy.nodes().len(), true).unwrap();
            }
            if preset.category.starts_with("Grain") {
                count += 1;
            }
        }
        assert!(count >= 9);
    }
}

#[cfg(test)]
mod lab_tests;

// Insert after the existing output mix. Rebase custom audio routes before
// adding the mono connection, keeping all existing plugin instances alive.
impl DawApp {
    pub(in crate::ui) fn append_lab_pair(
        &mut self,
        track: TrackId,
        drive: bool,
    ) -> Result<(), String> {
        use crate::audio::effects::ports::Layout;
        use elevate::musical::fx::FxPlacement;
        let mut chain = self.fx_chain(track).ok_or("Missing rack")?.clone();
        let (recipe, name) = if drive {
            (Recipe::DynamicDrive, "Lab Drive · Dynamic")
        } else {
            (Recipe::AutoFilter, "Lab 440 Auto Filter")
        };
        let pair = factory(&self.lua_components, &Source::Rack(recipe))?;
        for node in pair.nodes() {
            chain.apply(FxEdit::Insert(node.clone(), FxPlacement::Inside(None)))?;
        }
        let layout = Layout::new(&chain, &self.vst_effects.instances);
        let mut wires = chain.wiring().cloned().unwrap_or_else(|| layout.serial());
        let last = chain.nodes().len() as u8;
        wires.0.push(Cable(Pin(last - 1, 1, 0), Pin(last, 1, 0)));
        layout.check(&wires)?;
        chain.apply(FxEdit::Wiring(Some(wires)))?;
        self.prepare_chain_components_sync(&pair)?;
        self.install_loaded_fx_chain(track, chain, name);
        self.commit_history_now(format!("Add {name}"));
        Ok(())
    }
}
