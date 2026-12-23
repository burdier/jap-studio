//! Bundles are resolved in the local catalog. Loro only carries class and state.
use crate::audio::{
    device::AudioConfig,
    effects::{ComponentEffect, Effect},
    vst3::scan,
};
use elevate::{
    musical::{
        fx::{FxId, FxKind, FxNode},
        track::{Track, TrackDevice},
    },
    scripting::audio_components::AudioComponent,
};
use std::{
    collections::{BTreeMap, HashSet},
    sync::Arc,
};

pub(in crate::ui) type PreparedEffects = BTreeMap<FxId, Arc<Effect>>;

pub(super) fn unique_ids(nodes: &[FxNode], ids: &mut HashSet<FxId>) -> bool {
    nodes
        .iter()
        .all(|n| ids.insert(n.id) && n.children().is_none_or(|c| unique_ids(c, ids)))
}

pub(super) fn validate(nodes: &[FxNode]) -> Result<(), String> {
    for node in nodes {
        match &node.kind {
            FxKind::Effect {
                plugin_id: TrackDevice::Vst3 { class_id },
                ..
            } => {
                if class_id.len() != 32
                    || !class_id.bytes().all(|b| b.is_ascii_hexdigit())
                    || node.vst_preset.is_none()
                {
                    return Err(format!(
                        "{}: missing recoverable VST3 effect state",
                        node.name
                    ));
                }
            }
            FxKind::Effect {
                plugin_id: TrackDevice::Hay { catalog_id },
                parameters,
            } => {
                if catalog_id == "hay.utility" {
                    if parameters.get(&0).is_some_and(|v| !(0.0..=2.).contains(v)) {
                        return Err("Invalid Utility level".into());
                    }
                } else if catalog_id == elevate::musical::fx::cabinet::ID {
                    elevate::musical::fx::cabinet::mic_index(
                        parameters.get(&elevate::musical::fx::cabinet::MIC_PARAMETER),
                    )?;
                    if ![0., 1., 2., 3.].contains(parameters.get(&0).unwrap_or(&0.)) {
                        return Err("Invalid cabinet".into());
                    }
                } else if catalog_id != elevate::devices::spectrum::ID {
                    if catalog_id.is_empty() || parameters.values().any(|v| !v.is_finite()) {
                        return Err(format!("{}: invalid effect parameters", node.name));
                    }
                }
            }
            _ => {
                if let Some(children) = node.children() {
                    validate(children)?;
                }
            }
        }
    }
    Ok(())
}

pub(in crate::ui) fn prepare(
    tracks: &[Track],
    previous: &[Track],
    master_chain: &elevate::musical::fx::FxChain,
    previous_master: Option<&elevate::musical::fx::FxChain>,
    config: &AudioConfig,
) -> Result<PreparedEffects, String> {
    let (ready, _) = prepare_inner(
        tracks,
        previous,
        master_chain,
        previous_master,
        config,
        false,
    )?;
    Ok(ready)
}

/// Prepares VST3 effects in tolerant mode (for P2P): plugins missing on this
/// machine stay locally bypassed and return a warning without interrupting the session.
pub(super) fn prepare_tolerant(
    tracks: &[Track],
    previous: &[Track],
    master_chain: &elevate::musical::fx::FxChain,
    previous_master: Option<&elevate::musical::fx::FxChain>,
    config: &AudioConfig,
) -> Result<(PreparedEffects, Vec<String>), String> {
    prepare_inner(
        tracks,
        previous,
        master_chain,
        previous_master,
        config,
        true,
    )
}

fn prepare_inner(
    tracks: &[Track],
    previous: &[Track],
    master_chain: &elevate::musical::fx::FxChain,
    previous_master: Option<&elevate::musical::fx::FxChain>,
    config: &AudioConfig,
    tolerant: bool,
) -> Result<(PreparedEffects, Vec<String>), String> {
    fn visit<'a>(
        nodes: &'a [FxNode],
        old: Option<&elevate::musical::fx::FxChain>,
        changed: &mut Vec<(&'a FxNode, &'a str)>,
    ) {
        for node in nodes {
            if let FxKind::Effect {
                plugin_id: TrackDevice::Vst3 { class_id },
                ..
            } = &node.kind
            {
                let same = old.and_then(|c| c.find(node.id)).is_some_and(|prev| {
                    prev.kind == node.kind && prev.vst_preset == node.vst_preset
                });
                if !same {
                    changed.push((node, class_id));
                }
            }
            if let Some(children) = node.children() {
                visit(children, old, changed);
            }
        }
    }
    let mut changed = Vec::new();
    for t in tracks {
        visit(
            t.chain.nodes(),
            previous.iter().find(|old| old.id == t.id).map(|t| &t.chain),
            &mut changed,
        );
    }
    visit(master_chain.nodes(), previous_master, &mut changed);
    let mut ready = PreparedEffects::new();
    let mut warnings = Vec::new();
    if changed.is_empty() {
        return Ok((ready, warnings));
    }
    let plugins = scan::discover();
    for (node, class) in changed {
        let Some(plugin) = plugins
            .iter()
            .filter(|p| !p.instrument && p.class_id.eq_ignore_ascii_case(class))
            .min_by_key(|p| p.bridged)
        else {
            if tolerant {
                warnings.push(format!(
                    "Missing VST3 effect {} (locally bypassed)",
                    node.name
                ));
                continue;
            }
            return Err(format!(
                "Missing VST3 effect {} ({class}) on this machine",
                node.name
            ));
        };
        let Some(preset) = node.vst_preset.clone() else {
            if tolerant {
                warnings.push(format!(
                    "{} without VST3 preset (locally bypassed)",
                    node.name
                ));
                continue;
            }
            return Err("Missing VST3 state".into());
        };
        match Effect::restore_project(
            plugin.bundle.clone(),
            plugin.class_id.clone(),
            preset,
            config,
        ) {
            Ok(effect) => {
                ready.insert(node.id, effect);
            }
            Err(e) if tolerant => {
                warnings.push(format!("VST3 {} bypassed ({e})", node.name));
            }
            Err(e) => return Err(format!("{}: {e}", node.name)),
        }
    }
    Ok((ready, warnings))
}

pub(in crate::ui) fn prepare_components(
    tracks: &[Track],
    master_chain: &elevate::musical::fx::FxChain,
    registry: &BTreeMap<String, Arc<AudioComponent>>,
    rate: u32,
) -> Result<BTreeMap<FxId, Arc<ComponentEffect>>, String> {
    fn visit(
        nodes: &[FxNode],
        registry: &BTreeMap<String, Arc<AudioComponent>>,
        rate: u32,
        out: &mut BTreeMap<FxId, Arc<ComponentEffect>>,
    ) -> Result<(), String> {
        for node in nodes {
            if let FxKind::Effect {
                plugin_id: TrackDevice::Hay { catalog_id },
                parameters,
            } = &node.kind
                && let Some(descriptor) = registry.get(catalog_id)
            {
                let effect = ComponentEffect::prepare_patch(
                    descriptor.clone(),
                    rate,
                    node.dsp_patch.as_deref(),
                )?;
                for (&param_id, &value) in parameters {
                    let _ = effect.set(param_id, value);
                }
                out.insert(node.id, effect);
            }
            if let Some(children) = node.children() {
                visit(children, registry, rate, out)?;
            }
        }
        Ok(())
    }
    let mut ready = BTreeMap::new();
    for track in tracks {
        visit(track.chain.nodes(), registry, rate, &mut ready)?;
    }
    visit(master_chain.nodes(), registry, rate, &mut ready)?;
    Ok(ready)
}

#[cfg(feature = "p2p")]
pub(super) fn competing_presets(base: &[Track], local: &[Track], remote: &[Track]) -> bool {
    fn conflict(nodes: &[FxNode], local: &Track, remote: &Track) -> bool {
        nodes.iter().any(|n| {
            let a = local.chain.find(n.id).and_then(|p| p.vst_preset.as_ref());
            let b = remote.chain.find(n.id).and_then(|p| p.vst_preset.as_ref());
            (a != b && a != n.vst_preset.as_ref() && b != n.vst_preset.as_ref())
                || n.children().is_some_and(|c| conflict(c, local, remote))
        })
    }
    base.iter()
        .zip(local)
        .zip(remote)
        .any(|((b, l), r)| conflict(b.chain.nodes(), l, r))
}
