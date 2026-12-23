//! FX topology adapter; Loro preserves each node and its list of children by ID.
use crate::musical::{
    fx::{BranchMix, FxChain, FxId, FxKind, FxNode, SidechainSource},
    track::{TrackDevice, TrackId},
};
use loro::{LoroDoc, LoroMovableList, ToJson};
use std::collections::{BTreeMap, HashSet};

pub(super) fn write_chain(doc: &LoroDoc, track: TrackId, chain: &FxChain) -> Result<(), String> {
    let map = doc.get_map(format!("fx-pins:{}", track.0));
    if let Some(w) = chain.wiring() {
        let bytes = w.encode();
        if map.get("v1").is_none_or(|v| {
            v.get_deep_value()
                .as_binary()
                .is_none_or(|b| b.as_slice() != bytes)
        }) {
            map.insert("v1", bytes).map_err(|e| e.to_string())?;
        }
    } else if map.get("v1").is_some() {
        map.delete("v1").map_err(|e| e.to_string())?;
    }
    write_children(doc, track, None, chain.nodes())
}

fn write_children(
    doc: &LoroDoc,
    track: TrackId,
    parent: Option<FxId>,
    nodes: &[FxNode],
) -> Result<(), String> {
    let order = doc.get_movable_list(order_key(track, parent));
    let keep: HashSet<_> = nodes.iter().map(|node| node.id.0).collect();
    for index in (0..order.len()).rev() {
        if !order_id(&order, index).is_some_and(|id| keep.contains(&id)) {
            order.delete(index, 1).map_err(|error| error.to_string())?;
        }
    }
    for node in nodes {
        if !(0..order.len()).any(|index| order_id(&order, index) == Some(node.id.0)) {
            let id = i64::try_from(node.id.0).map_err(|_| "FX ID out of range")?;
            order
                .insert(order.len(), id)
                .map_err(|error| error.to_string())?;
        }
    }
    for (target, node) in nodes.iter().enumerate() {
        let source = (target..order.len())
            .find(|&index| order_id(&order, index) == Some(node.id.0))
            .ok_or("Incomplete FX order")?;
        if source != target {
            order
                .mov(source, target)
                .map_err(|error| error.to_string())?;
        }
        let map = doc.get_map(node_key(track, node.id));
        map.insert("name", node.name.as_str())
            .map_err(|error| error.to_string())?;
        map.insert("enabled", node.enabled)
            .map_err(|error| error.to_string())?;
        if let Some(ir) = &node.cabinet_ir {
            map.insert("ir_name", ir.name.as_str())
                .map_err(|e| e.to_string())?;
            map.insert("ir_rate", ir.rate as i64)
                .map_err(|e| e.to_string())?;
            if map.get("ir_pcm").is_none_or(|v| {
                v.get_deep_value()
                    .as_binary()
                    .is_none_or(|b| b.as_slice() != ir.pcm.as_ref())
            }) {
                map.insert("ir_pcm", ir.pcm.to_vec())
                    .map_err(|e| e.to_string())?;
            }
        } else if map.get("ir_pcm").is_some() {
            for key in ["ir_name", "ir_rate", "ir_pcm"] {
                map.delete(key).map_err(|e| e.to_string())?;
            }
        }
        let stored = map.get("vst_state").map(|v| v.get_deep_value());
        if let Some(preset) = &node.vst_preset {
            if stored
                .as_ref()
                .and_then(|v| v.as_binary())
                .is_none_or(|v| v.as_slice() != preset.bytes())
            {
                map.insert("vst_state", preset.bytes().to_vec())
                    .map_err(|e| e.to_string())?;
            }
        } else if stored.is_some() {
            map.delete("vst_state").map_err(|e| e.to_string())?;
        }
        for (key, value) in [
            ("output_db10", node.output_db10),
            ("branch_db10", node.branch_mix.db10),
        ] {
            let old = map
                .get(key)
                .and_then(|v| v.get_deep_value().to_json_value().as_i64());
            if old.unwrap_or(0) != i64::from(value) {
                map.insert(key, i64::from(value))
                    .map_err(|e| e.to_string())?;
            }
        }
        if map
            .get("branch_solo")
            .and_then(|v| v.get_deep_value().to_json_value().as_bool())
            .unwrap_or(false)
            != node.branch_mix.solo
        {
            map.insert("branch_solo", node.branch_mix.solo)
                .map_err(|e| e.to_string())?;
        }
        let stored_patch = map.get("dsp_patch").and_then(|v| {
            v.get_deep_value()
                .to_json_value()
                .as_str()
                .map(str::to_owned)
        });
        if stored_patch != node.dsp_patch {
            if let Some(data) = &node.dsp_patch {
                map.insert("dsp_patch", data.as_str())
                    .map_err(|e| e.to_string())?;
            } else {
                map.delete("dsp_patch").map_err(|e| e.to_string())?;
            }
        }
        let sc_encoded = node.sidechain.map(|sc| match sc {
            SidechainSource::Drums => "drums".to_owned(),
            SidechainSource::Track(tid) => format!("track:{}", tid.0),
        });
        let stored_sc = map.get("sidechain").and_then(|v| {
            v.get_deep_value()
                .to_json_value()
                .as_str()
                .map(str::to_owned)
        });
        if stored_sc != sc_encoded {
            if let Some(val) = sc_encoded {
                map.insert("sidechain", val.as_str())
                    .map_err(|e| e.to_string())?;
            } else {
                map.delete("sidechain").map_err(|e| e.to_string())?;
            }
        }
        let (kind, plugin_type, plugin_id) = match &node.kind {
            FxKind::Effect {
                plugin_id: TrackDevice::Hay { catalog_id },
                ..
            } => (0, 0, catalog_id.as_str()),
            FxKind::Effect {
                plugin_id: TrackDevice::Vst3 { class_id },
                ..
            } => (0, 1, class_id.as_str()),
            FxKind::Crossover { hz, .. } => {
                let stored = map
                    .get("hz")
                    .and_then(|v| v.get_deep_value().to_json_value().as_u64());
                if stored != Some(u64::from(*hz)) {
                    map.insert("hz", i64::from(*hz))
                        .map_err(|e| e.to_string())?;
                }
                (3, -1, "")
            }
            FxKind::SerialChain { .. } => (1, -1, ""),
            FxKind::ParallelChain { .. } => (2, -1, ""),
        };
        map.insert("kind", kind)
            .map_err(|error| error.to_string())?;
        map.insert("plugin_type", plugin_type)
            .map_err(|error| error.to_string())?;
        map.insert("plugin_id", plugin_id)
            .map_err(|error| error.to_string())?;
        match &node.kind {
            FxKind::Effect { parameters, .. } => {
                let params = doc.get_map(params_key(track, node.id));
                let mut stale = Vec::new();
                params.for_each(|key, _| {
                    if key
                        .parse::<u32>()
                        .ok()
                        .is_none_or(|id| !parameters.contains_key(&id))
                    {
                        stale.push(key.to_owned());
                    }
                });
                for key in stale {
                    params.delete(&key).map_err(|error| error.to_string())?;
                }
                for (&id, &value) in parameters {
                    if !value.is_finite() {
                        return Err("Non-finite FX parameter".into());
                    }
                    params
                        .insert(&id.to_string(), f64::from(value))
                        .map_err(|error| error.to_string())?;
                }
            }
            FxKind::SerialChain { children } => {
                write_children(doc, track, Some(node.id), children)?
            }
            FxKind::ParallelChain { branches } | FxKind::Crossover { branches, .. } => {
                write_children(doc, track, Some(node.id), branches)?
            }
        }
    }
    Ok(())
}

pub(super) fn read_chain(doc: &LoroDoc, track: TrackId) -> Result<FxChain, String> {
    let mut ids = HashSet::new();
    let mut chain = FxChain::restore(read_children(doc, track, None, 0, &mut ids)?)?;
    if let Some(v) = doc.get_map(format!("fx-pins:{}", track.0)).get("v1") {
        let v = v.get_deep_value();
        let w = crate::musical::fx::wiring::Wiring::decode(
            v.as_binary().ok_or("Invalid rack wiring")?.as_slice(),
            chain.nodes().len(),
        )?;
        chain.apply(crate::musical::fx::FxEdit::Wiring(Some(w)))?;
    }
    Ok(chain)
}

fn read_children(
    doc: &LoroDoc,
    track: TrackId,
    parent: Option<FxId>,
    depth: usize,
    ids: &mut HashSet<u64>,
) -> Result<Vec<FxNode>, String> {
    if depth > 32 {
        return Err("Maximum 32 levels of FX nesting".into());
    }
    let order = doc.get_movable_list(order_key(track, parent));
    let mut nodes = Vec::with_capacity(order.len());
    for index in 0..order.len() {
        let id = order_id(&order, index).ok_or("Invalid FX ID")?;
        if id == 0 || id > i64::MAX as u64 || !ids.insert(id) || ids.len() > 256 {
            return Err("Duplicate or excessive FX IDs".into());
        }
        let map = doc.get_map(node_key(track, FxId(id)));
        let read_int = |key| {
            map.get(key)
                .and_then(|value| value.get_deep_value().to_json_value().as_i64())
                .ok_or_else(|| format!("Missing {key} in FX"))
        };
        let read_text = |key| {
            map.get(key)
                .and_then(|value| {
                    value
                        .get_deep_value()
                        .to_json_value()
                        .as_str()
                        .map(str::to_owned)
                })
                .ok_or_else(|| format!("Missing {key} in FX"))
        };
        let kind = match read_int("kind")? {
            0 => {
                let plugin_id = match read_int("plugin_type")? {
                    0 => TrackDevice::Hay {
                        catalog_id: read_text("plugin_id")?,
                    },
                    1 => TrackDevice::Vst3 {
                        class_id: read_text("plugin_id")?,
                    },
                    _ => return Err("Invalid plugin type".into()),
                };
                let params = doc.get_map(params_key(track, FxId(id)));
                let mut parameters = BTreeMap::new();
                let mut error = None;
                params.for_each(|key, value| {
                    let entry = key
                        .parse::<u32>()
                        .ok()
                        .zip(value.get_deep_value().to_json_value().as_f64())
                        .filter(|(_, number)| {
                            number.is_finite()
                                && *number >= f32::MIN as f64
                                && *number <= f32::MAX as f64
                        });
                    if let Some((key, value)) = entry {
                        parameters.insert(key, value as f32);
                    } else {
                        error = Some("Invalid FX parameter".to_owned());
                    }
                });
                if let Some(error) = error {
                    return Err(error);
                }
                FxKind::Effect {
                    plugin_id,
                    parameters,
                }
            }
            1 => FxKind::SerialChain {
                children: read_children(doc, track, Some(FxId(id)), depth + 1, ids)?,
            },
            3 => FxKind::Crossover {
                hz: u16::try_from(read_int("hz")?)
                    .map_err(|_| "Crossover frequency out of range")?,
                branches: read_children(doc, track, Some(FxId(id)), depth + 1, ids)?,
            },
            2 => FxKind::ParallelChain {
                branches: read_children(doc, track, Some(FxId(id)), depth + 1, ids)?,
            },
            _ => return Err("Invalid FX node type".into()),
        };
        let enabled = map
            .get("enabled")
            .and_then(|value| value.get_deep_value().to_json_value().as_bool())
            .ok_or("Missing enabled in FX")?;
        let read_db10 = |key: &str| -> Result<i16, String> {
            let Some(value) = map.get(key) else {
                return Ok(0);
            };
            value
                .get_deep_value()
                .to_json_value()
                .as_i64()
                .and_then(|v| i16::try_from(v).ok())
                .ok_or_else(|| format!("Invalid FX level in {key}"))
        };
        nodes.push(FxNode {
            id: FxId(id),
            name: read_text("name")?,
            dsp_patch: map
                .get("dsp_patch")
                .map(|_| read_text("dsp_patch"))
                .transpose()?,
            enabled,
            cabinet_ir: map
                .get("ir_pcm")
                .map(|v| {
                    let value = v.get_deep_value();
                    let data = value.as_binary().ok_or("Invalid IR PCM")?;
                    if data.len() > 768000 {
                        return Err("IR too long".into());
                    }
                    crate::musical::fx::cabinet::CabinetImpulse::new(
                        read_text("ir_name")?,
                        u32::try_from(read_int("ir_rate")?)
                            .map_err(|_| "Invalid IR sample rate")?,
                        data.to_vec(),
                    )
                })
                .transpose()?,
            vst_preset: map
                .get("vst_state")
                .map(|v| {
                    let v = v.get_deep_value();
                    let bytes = v.as_binary().ok_or("Invalid VST3 state")?;
                    if bytes.len() > crate::musical::fx::VstPreset::LIMIT {
                        return Err("VST3 state too large".into());
                    }
                    crate::musical::fx::VstPreset::new(bytes.to_vec())
                })
                .transpose()?,
            output_db10: read_db10("output_db10")?,
            branch_mix: BranchMix {
                db10: read_db10("branch_db10")?,
                solo: map
                    .get("branch_solo")
                    .map(|v| {
                        v.get_deep_value()
                            .to_json_value()
                            .as_bool()
                            .ok_or("Invalid branch solo")
                    })
                    .transpose()?
                    .unwrap_or(false),
            },
            sidechain: map
                .get("sidechain")
                .and_then(|v| {
                    v.get_deep_value()
                        .to_json_value()
                        .as_str()
                        .map(str::to_owned)
                })
                .and_then(|raw| {
                    if raw == "drums" {
                        Some(SidechainSource::Drums)
                    } else {
                        raw.strip_prefix("track:")
                            .and_then(|n| n.parse::<u32>().ok())
                            .map(|id| SidechainSource::Track(TrackId(id)))
                    }
                }),
            kind,
        });
    }
    Ok(nodes)
}

fn order_key(track: TrackId, parent: Option<FxId>) -> String {
    format!("fx-order:{}:{}", track.0, parent.map_or(0, |id| id.0))
}
fn node_key(track: TrackId, id: FxId) -> String {
    format!("fx-node:{}:{}", track.0, id.0)
}
fn params_key(track: TrackId, id: FxId) -> String {
    format!("fx-params:{}:{}", track.0, id.0)
}
fn order_id(order: &LoroMovableList, index: usize) -> Option<u64> {
    order
        .get(index)
        .and_then(|value| value.get_deep_value().to_json_value().as_u64())
}

const CHAIN_PRESET_VERSION: i64 = 1;
const CHAIN_PRESET_TRACK: TrackId = TrackId(0);

/// Serializes an entire `FxChain` (effects, containers, Crossover splits, VST3 state, IRs, sends config).
pub fn encode_chain_preset(chain: &FxChain) -> Result<Vec<u8>, String> {
    let doc = LoroDoc::new();
    let meta = doc.get_map("haychain");
    meta.insert("preset_kind", "fx_chain")
        .map_err(|e| e.to_string())?;
    meta.insert("schema", CHAIN_PRESET_VERSION)
        .map_err(|e| e.to_string())?;
    write_chain(&doc, CHAIN_PRESET_TRACK, chain)?;
    doc.export(loro::ExportMode::Snapshot)
        .map_err(|e| e.to_string())
}

/// Restores a `.haychain` FX Chain preset with fresh unique node IDs.
pub fn decode_chain_preset(bytes: &[u8]) -> Result<FxChain, String> {
    let doc = LoroDoc::new();
    doc.import(bytes).map_err(|e| e.to_string())?;
    let meta = doc.get_map("haychain");
    let kind = meta.get("preset_kind").and_then(|v| {
        v.get_deep_value()
            .to_json_value()
            .as_str()
            .map(str::to_owned)
    });
    if kind.as_deref() != Some("fx_chain") {
        return Err("Not a valid .haychain FX preset".into());
    }
    let schema = meta
        .get("schema")
        .and_then(|v| v.get_deep_value().to_json_value().as_i64())
        .unwrap_or(0);
    if schema != CHAIN_PRESET_VERSION {
        return Err("Unsupported .haychain preset version".into());
    }
    let chain = read_chain(&doc, CHAIN_PRESET_TRACK)?;
    Ok(chain.duplicate())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::musical::fx::VstPreset;

    #[test]
    fn cables_follow_preset_ids_and_serial_reset() {
        use crate::musical::fx::{
            FxEdit,
            wiring::{Cable, OUTPUT, Pin, Wiring},
        };
        let n = FxNode::new("Module", FxKind::SerialChain { children: vec![] });
        let mut chain = FxChain::restore(vec![n]).unwrap();
        let mut w = Wiring::serial(&[(2, 2)]);
        w.toggle(Cable(Pin(1, 0, 0), Pin(OUTPUT, 0, 1)), false, 1)
            .unwrap();
        chain.apply(FxEdit::Wiring(Some(w.clone()))).unwrap();
        let copy = decode_chain_preset(&encode_chain_preset(&chain).unwrap()).unwrap();
        assert_ne!(copy.nodes()[0].id, chain.nodes()[0].id);
        assert_eq!(copy.wiring(), Some(&w));
        let doc = LoroDoc::new();
        write_chain(&doc, CHAIN_PRESET_TRACK, &chain).unwrap();
        chain.apply(FxEdit::Wiring(None)).unwrap();
        write_chain(&doc, CHAIN_PRESET_TRACK, &chain).unwrap();
        assert_eq!(read_chain(&doc, CHAIN_PRESET_TRACK).unwrap().wiring(), None);
    }
    #[test]
    fn output_trim_roundtrips_presets_and_resets_in_existing_projects() {
        use crate::musical::fx::FxEdit;
        let node = FxNode::new("Group", FxKind::SerialChain { children: vec![] });
        let id = node.id;
        let mut chain = FxChain::restore(vec![node]).unwrap();
        let doc = LoroDoc::new();
        for trim in [0, 37, -22, 0] {
            chain.apply(FxEdit::OutputTrim(id, trim)).unwrap();
            write_chain(&doc, CHAIN_PRESET_TRACK, &chain).unwrap();
            let read = read_chain(&doc, CHAIN_PRESET_TRACK).unwrap();
            assert_eq!(read.nodes()[0].output_db10, trim);
            let preset = decode_chain_preset(&encode_chain_preset(&read).unwrap()).unwrap();
            assert_eq!(preset.nodes()[0].output_db10, trim);
        }
        assert!(chain.apply(FxEdit::OutputTrim(id, 121)).is_err());
        assert_eq!(chain.nodes()[0].output_db10, 0);
    }

    #[test]
    fn unplugged_output_survives_saving_and_reopening() {
        use crate::musical::fx::{
            FxEdit,
            wiring::{OUTPUT, Wiring},
        };
        let n = FxNode::new("Container", FxKind::SerialChain { children: vec![] });
        let mut chain = FxChain::restore(vec![n]).unwrap();
        let mut w = Wiring::serial(&[(2, 2)]);
        w.0.retain(|c| c.1.0 != OUTPUT);
        let doc = LoroDoc::new();
        for wires in [w, Wiring::default()] {
            chain.apply(FxEdit::Wiring(Some(wires.clone()))).unwrap();
            write_chain(&doc, CHAIN_PRESET_TRACK, &chain).unwrap();
            let copy = read_chain(&doc, CHAIN_PRESET_TRACK).unwrap();
            assert_eq!(copy.wiring(), Some(&wires));
        }
    }
    #[test]
    fn dsp_layout_roundtrips_and_removes_stale_state() {
        let mut n = FxNode::new(
            "Comp",
            FxKind::Effect {
                plugin_id: TrackDevice::Hay {
                    catalog_id: "hay.fx.compressor".into(),
                },
                parameters: BTreeMap::from([(0, -21.)]),
            },
        );
        let id = n.id;
        n.dsp_patch = Some(r#"{"version":1,"blocks":[],"wires":[[0,1],[1,7]]}"#.into());
        let mut chain = FxChain::restore(vec![n]).unwrap();
        let doc = LoroDoc::new();
        write_chain(&doc, CHAIN_PRESET_TRACK, &chain).unwrap();
        let copy = decode_chain_preset(&encode_chain_preset(&chain).unwrap()).unwrap();
        assert_eq!(copy.nodes()[0].dsp_patch, chain.nodes()[0].dsp_patch);
        chain
            .apply(crate::musical::fx::FxEdit::Patch(id, None))
            .unwrap();
        write_chain(&doc, CHAIN_PRESET_TRACK, &chain).unwrap();
        assert_eq!(
            read_chain(&doc, CHAIN_PRESET_TRACK).unwrap().nodes()[0].dsp_patch,
            None
        );
    }

    #[test]
    fn haychain_preset_round_trips_nested_effects_with_fresh_ids() {
        let filter = FxNode::new(
            "Hay Filter",
            FxKind::Effect {
                plugin_id: TrackDevice::Hay {
                    catalog_id: "hay.fx.filter".into(),
                },
                parameters: BTreeMap::from([(0, 1400.0), (1, 0.8)]),
            },
        );
        let mut child = FxNode::new(
            "Comp",
            FxKind::Effect {
                plugin_id: TrackDevice::Vst3 {
                    class_id: "comp-1".into(),
                },
                parameters: BTreeMap::new(),
            },
        );
        child.vst_preset = Some(VstPreset::new(vec![1, 2, 3, 4]).unwrap());
        let parallel = FxNode::new(
            "Parallel",
            FxKind::ParallelChain {
                branches: vec![filter, child],
            },
        );
        let original = FxChain::restore(vec![parallel]).unwrap();
        let encoded = encode_chain_preset(&original).unwrap();
        let decoded = decode_chain_preset(&encoded).unwrap();
        assert_eq!(decoded.nodes().len(), 1);
        assert_ne!(decoded.nodes()[0].id, original.nodes()[0].id);
        let decoded_children = decoded.nodes()[0].children().unwrap();
        assert_eq!(decoded_children[0].name, "Hay Filter");
        assert_eq!(
            decoded_children[1].vst_preset.as_ref().unwrap().bytes(),
            &[1, 2, 3, 4]
        );
    }
}
