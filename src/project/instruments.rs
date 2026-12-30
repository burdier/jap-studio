//! Editable piano state. Engines and buffers never enter the document.
use super::{ProjectDoc, read_i64, read_string};
use crate::musical::model::InstrumentId;

#[derive(Clone, Debug, PartialEq)]
pub struct ProjectPiano {
    pub id: InstrumentId,
    pub source: String,
    pub preset: u32,
    pub parameters: Vec<f32>,
}

impl ProjectDoc {
    pub fn set_pianos(&self, pianos: &[ProjectPiano]) -> Result<(), String> {
        let mut ids = std::collections::HashSet::new();
        for piano in pianos {
            if !ids.insert(piano.id) || piano.id.0 == u32::MAX {
                return Err("Duplicate or exhausted piano ID".into());
            }
            if piano.parameters.is_empty()
                || piano.parameters.len() > 256
                || piano.parameters.iter().any(|v| !v.is_finite())
            {
                return Err("Invalid piano parameters".into());
            }
        }
        let order = self.doc.get_list("piano_ids");
        // Replacing identical IDs on two branches creates duplicate insertions when merged.
        let same_order = order.len() == pianos.len()
            && pianos.iter().enumerate().all(|(i, piano)| {
                matches!(order.get(i), Some(loro::ValueOrContainer::Value(loro::LoroValue::I64(id)))
                if id == i64::from(piano.id.0))
            });
        if !same_order {
            order.delete(0, order.len()).map_err(|e| e.to_string())?;
            for piano in pianos {
                order
                    .push(i64::from(piano.id.0))
                    .map_err(|e| e.to_string())?;
            }
        }
        for piano in pianos {
            let map = self.doc.get_map(format!("piano:{}", piano.id.0));
            map.insert("source", piano.source.clone())
                .map_err(|e| e.to_string())?;
            map.insert("preset", i64::from(piano.preset))
                .map_err(|e| e.to_string())?;
            map.insert("version", 1_i64).map_err(|e| e.to_string())?;
            map.insert("parameter_count", piano.parameters.len() as i64)
                .map_err(|e| e.to_string())?;
            for (index, value) in piano.parameters.iter().enumerate() {
                map.insert(&format!("parameter:{index}"), f64::from(*value))
                    .map_err(|e| e.to_string())?;
            }
        }
        Ok(())
    }

    pub fn pianos(&self) -> Result<Vec<ProjectPiano>, String> {
        let order = self.doc.get_list("piano_ids");
        let mut result = Vec::new();
        for index in 0..order.len() {
            let Some(loro::ValueOrContainer::Value(loro::LoroValue::I64(id))) = order.get(index)
            else {
                return Err("Invalid piano ID".into());
            };
            let id = InstrumentId(u32::try_from(id).map_err(|_| "Invalid piano ID")?);
            if result.iter().any(|p: &ProjectPiano| p.id == id) {
                return Err("Duplicate piano".into());
            }
            let map = self.doc.get_map(format!("piano:{}", id.0));
            if read_i64(&map, "version")? != 1 {
                return Err("Unsupported piano version".into());
            }
            let count = read_i64(&map, "parameter_count")?;
            if !(1..=256).contains(&count) {
                return Err("Invalid parameter count".into());
            }
            let mut parameters = Vec::new();
            for index in 0..count {
                let Some(loro::ValueOrContainer::Value(loro::LoroValue::Double(value))) =
                    map.get(&format!("parameter:{index}"))
                else {
                    return Err("Invalid piano parameter".into());
                };
                let value = value as f32;
                if !value.is_finite() {
                    return Err("Non-finite piano parameter".into());
                }
                parameters.push(value);
            }
            result.push(ProjectPiano {
                id,
                source: read_string(&map, "source")?,
                preset: u32::try_from(read_i64(&map, "preset")?).map_err(|_| "Invalid preset")?,
                parameters,
            });
        }
        Ok(result)
    }
}

use crate::devices::{
    filter::FilterMode,
    sampler::{PARAMS, PlayMode, SamplerParams},
};

#[derive(Clone, Debug, PartialEq)]
pub struct ProjectSampler {
    pub id: InstrumentId,
    pub source: String,
    pub params: SamplerParams,
}

impl ProjectDoc {
    pub fn set_samplers(&self, samplers: &[ProjectSampler]) -> Result<(), String> {
        let mut ids = std::collections::HashSet::new();
        for sampler in samplers {
            if !ids.insert(sampler.id) || sampler.source.is_empty() {
                return Err("Invalid Hay Sampler state".into());
            }
            let map = self.doc.get_map(format!("sampler:{}", sampler.id.0));
            map.insert("source", sampler.source.as_str())
                .map_err(|e| e.to_string())?;
            let params = &sampler.params;
            map.insert(
                "hay_chop",
                params.chop.map(|c| c.encode()).unwrap_or_default().as_str(),
            )
            .map_err(|e| e.to_string())?;
            for (key, value) in [
                ("one_shot", params.mode == PlayMode::OneShot),
                ("loop", params.looped),
                ("ping_pong", params.ping_pong),
                ("filter", params.filter),
                ("keytrack", params.keytrack),
                ("reverse", params.reverse),
                ("choke", params.choke),
            ] {
                map.insert(key, value).map_err(|e| e.to_string())?;
            }
            let filter = match params.filter_mode {
                FilterMode::LowPass => 0_i64,
                FilterMode::HighPass => 1,
                FilterMode::BandPass => 2,
            };
            map.insert("filter_mode", filter)
                .map_err(|e| e.to_string())?;
            for (i, spec) in PARAMS.iter().enumerate() {
                map.insert(spec.key, f64::from(params.get(i)))
                    .map_err(|e| e.to_string())?;
            }
        }
        Ok(())
    }

    pub fn samplers(&self) -> Result<Vec<ProjectSampler>, String> {
        let mut samplers = Vec::new();
        for id in self
            .tracks()?
            .into_iter()
            .filter_map(|track| track.instrument)
            .map(InstrumentId)
        {
            let map = self.doc.get_map(format!("sampler:{}", id.0));
            if map.get("source").is_none() || samplers.iter().any(|s: &ProjectSampler| s.id == id) {
                continue;
            }
            use super::read_bool;
            let mut params = SamplerParams::default();
            params.mode = if read_bool(&map, "one_shot")? {
                PlayMode::OneShot
            } else {
                PlayMode::Classic
            };
            params.looped = read_bool(&map, "loop")?;
            params.ping_pong = if map.get("ping_pong").is_some() {
                read_bool(&map, "ping_pong")?
            } else {
                false
            };
            params.filter = read_bool(&map, "filter")?;
            params.keytrack = read_bool(&map, "keytrack")?;
            params.reverse = read_bool(&map, "reverse")?;
            params.choke = read_bool(&map, "choke")?;
            params.filter_mode = match read_i64(&map, "filter_mode")? {
                0 => FilterMode::LowPass,
                1 => FilterMode::HighPass,
                2 => FilterMode::BandPass,
                _ => return Err("Invalid Hay Sampler filter mode".into()),
            };
            for (i, spec) in PARAMS.iter().enumerate() {
                let value = match map.get(spec.key) {
                    Some(loro::ValueOrContainer::Value(loro::LoroValue::Double(value))) => {
                        value as f32
                    }
                    None if i >= crate::devices::sampler::FIRST_OPTIONAL_PARAM => spec.default,
                    _ => {
                        return Err(format!("Missing {} in Hay Sampler state", spec.key));
                    }
                };
                if !(spec.min..=spec.max).contains(&value) {
                    return Err(format!("Hay Sampler parameter out of range: {}", spec.key));
                }
                params.set(i, value);
            }
            if map.get("hay_chop").is_some() {
                let value = read_string(&map, "hay_chop")?;
                if !value.is_empty() {
                    let chop = crate::devices::sampler::chop::Chop::decode(&value)
                        .ok_or("Invalid Hay Chop markers")?;
                    // Old maps shared the Classic attack/release knobs with
                    // the shot fades and overwrote the voice count in Mono.
                    if value.split('|').count() == 4 {
                        use crate::devices::sampler::{
                            ATTACK, FADE_IN, FADE_OUT, RELEASE, VOICES, chop::Page,
                        };
                        params.set(FADE_IN, params.get(ATTACK));
                        params.set(FADE_OUT, params.get(RELEASE));
                        if chop.page != Page::Classic && params.get(VOICES) == 2. {
                            params.set(VOICES, PARAMS[VOICES].default);
                        }
                    }
                    params.chop = Some(chop);
                    params.sync_chop();
                }
            }
            samplers.push(ProjectSampler {
                id,
                source: read_string(&map, "source")?,
                params,
            });
        }
        samplers.sort_by_key(|s| s.id.0);
        Ok(samplers)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectVstInstrument {
    pub id: InstrumentId,
    pub name: String,
    pub class_id: String,
    pub bundle: String,
    pub preset: crate::musical::fx::VstPreset,
}

impl ProjectDoc {
    pub fn set_vst_instruments(&self, vsts: &[ProjectVstInstrument]) -> Result<(), String> {
        let mut ids = std::collections::HashSet::new();
        for vst in vsts {
            if !ids.insert(vst.id) || vst.id.0 == u32::MAX {
                return Err("Duplicate or exhausted VST3 instrument ID".into());
            }
            if vst.bundle.is_empty() && vst.class_id.is_empty() {
                return Err("VST3 instrument missing path and class".into());
            }
        }
        let order = self.doc.get_list("vst_ids");
        let same_order = order.len() == vsts.len()
            && vsts.iter().enumerate().all(|(i, vst)| {
                matches!(
                    order.get(i),
                    Some(loro::ValueOrContainer::Value(loro::LoroValue::I64(id)))
                    if id == i64::from(vst.id.0)
                )
            });
        if !same_order {
            order.delete(0, order.len()).map_err(|e| e.to_string())?;
            for vst in vsts {
                order.push(i64::from(vst.id.0)).map_err(|e| e.to_string())?;
            }
        }
        for vst in vsts {
            let map = self.doc.get_map(format!("vst_inst:{}", vst.id.0));
            map.insert("name", vst.name.as_str())
                .map_err(|e| e.to_string())?;
            map.insert("class_id", vst.class_id.as_str())
                .map_err(|e| e.to_string())?;
            map.insert("bundle", vst.bundle.as_str())
                .map_err(|e| e.to_string())?;
            let stored = map.get("preset").map(|v| v.get_deep_value());
            if stored
                .as_ref()
                .and_then(|v| v.as_binary())
                .is_none_or(|b| b.as_slice() != vst.preset.bytes())
            {
                map.insert("preset", vst.preset.bytes().to_vec())
                    .map_err(|e| e.to_string())?;
            }
        }
        Ok(())
    }

    pub fn vst_instruments(&self) -> Result<Vec<ProjectVstInstrument>, String> {
        let order = self.doc.get_list("vst_ids");
        let mut result = Vec::new();
        for index in 0..order.len() {
            let Some(loro::ValueOrContainer::Value(loro::LoroValue::I64(id))) = order.get(index)
            else {
                return Err("Invalid VST3 instrument ID".into());
            };
            let id = InstrumentId(u32::try_from(id).map_err(|_| "Invalid VST3 instrument ID")?);
            if result.iter().any(|v: &ProjectVstInstrument| v.id == id) {
                return Err("Duplicate VST3 instrument".into());
            }
            let map = self.doc.get_map(format!("vst_inst:{}", id.0));
            let preset_bytes = map
                .get("preset")
                .map(|v| v.get_deep_value())
                .and_then(|v| v.as_binary().map(|b| b.to_vec()))
                .ok_or("Missing VST3 instrument state")?;
            let preset = crate::musical::fx::VstPreset::new(preset_bytes)?;
            result.push(ProjectVstInstrument {
                id,
                name: read_string(&map, "name")?,
                class_id: read_string(&map, "class_id")?,
                bundle: read_string(&map, "bundle")?,
                preset,
            });
        }
        result.sort_by_key(|v| v.id.0);
        Ok(result)
    }
}

use crate::devices::synth::{
    CustomWavetable, EnvelopeMode, RoomKind, SynthEngineKind, SynthParams, VoiceParams,
};

#[derive(Clone, Debug, PartialEq)]
pub struct ProjectSynth {
    pub id: InstrumentId,
    pub params: SynthParams,
}

impl ProjectDoc {
    pub fn set_synths(&self, synths: &[ProjectSynth]) -> Result<(), String> {
        let mut ids = std::collections::HashSet::new();
        for synth in synths {
            if !ids.insert(synth.id) || synth.id.0 == u32::MAX {
                return Err("Invalid Hay Synth state".into());
            }
            let p = &synth.params;
            for (_, v) in p.all_param_pairs() {
                if !v.is_finite() {
                    return Err("Non-finite Hay Synth parameter".into());
                }
            }
            let map = self.doc.get_map(format!("synth:{}", synth.id.0));
            map.insert("version", 2_i64).map_err(|e| e.to_string())?;
            map.insert("engine", i64::from(p.engine as u8))
                .map_err(|e| e.to_string())?;
            map.insert("room", i64::from(p.room as u8))
                .map_err(|e| e.to_string())?;
            map.insert("mode", i64::from(p.mode as u8))
                .map_err(|e| e.to_string())?;
            map.insert("preset_name", p.preset_name.as_str())
                .map_err(|e| e.to_string())?;
            for (key, value) in [
                ("distance", p.distance),
                ("shape", p.shape),
                ("tone", p.tone),
                ("body", p.body),
                ("motion", p.motion),
                ("time", p.time),
                ("touch", p.touch),
                ("glide", p.glide),
                ("gain", p.gain),
            ] {
                map.insert(key, f64::from(value))
                    .map_err(|e| e.to_string())?;
            }
            // Voice Lab + Mod Matrix layer: stable and compact `p:<id>` pairs.
            for (pid, val) in p.all_param_pairs() {
                if pid >= 20 {
                    map.insert(&format!("p:{pid}"), f64::from(val))
                        .map_err(|e| e.to_string())?;
                }
            }
            for (bin_key, name_key, wt) in [
                ("wt_a", "wt_a_name", &p.custom_wt_a),
                ("wt_b", "wt_b_name", &p.custom_wt_b),
            ] {
                if let Some(table) = wt {
                    map.insert(name_key, table.name.as_str())
                        .map_err(|e| e.to_string())?;
                    map.insert(bin_key, table.to_i16_bytes())
                        .map_err(|e| e.to_string())?;
                } else {
                    let _ = map.delete(bin_key);
                    let _ = map.delete(name_key);
                }
            }
        }
        Ok(())
    }

    pub fn synths(&self) -> Result<Vec<ProjectSynth>, String> {
        let mut synths = Vec::new();
        for id in self
            .tracks()?
            .into_iter()
            .filter_map(|track| track.instrument)
            .map(InstrumentId)
        {
            let map = self.doc.get_map(format!("synth:{}", id.0));
            if map.get("version").is_none() || synths.iter().any(|s: &ProjectSynth| s.id == id) {
                continue;
            }
            let ver = read_i64(&map, "version")?;
            if ver != 1 && ver != 2 {
                return Err("Unsupported Hay Synth version".into());
            }
            let read_f = |key: &str, default: f32| -> Result<f32, String> {
                match map.get(key) {
                    Some(loro::ValueOrContainer::Value(loro::LoroValue::Double(v))) => {
                        let v = v as f32;
                        if !v.is_finite() {
                            return Err(format!("Invalid Hay Synth parameter: {key}"));
                        }
                        Ok(v.clamp(0.0, 1.0))
                    }
                    None => Ok(default),
                    _ => Err(format!("Invalid Hay Synth parameter: {key}")),
                }
            };
            let engine =
                SynthEngineKind::from_u8(u8::try_from(read_i64(&map, "engine")?).unwrap_or(1));
            let room = RoomKind::from_u8(read_i64(&map, "room")?.clamp(0, 3) as u8);
            let mode = EnvelopeMode::from_u8(read_i64(&map, "mode")?.clamp(0, 2) as u8);
            let preset_name = match map.get("preset_name") {
                Some(loro::ValueOrContainer::Value(loro::LoroValue::String(s))) => s.to_string(),
                _ => String::new(),
            };
            let mut params = SynthParams {
                engine,
                room,
                distance: read_f("distance", 0.25)?,
                shape: read_f("shape", 0.45)?,
                tone: read_f("tone", 0.55)?,
                body: read_f("body", 0.55)?,
                motion: read_f("motion", 0.30)?,
                mode,
                time: read_f("time", 0.50)?,
                touch: read_f("touch", 0.55)?,
                glide: read_f("glide", 0.0)?,
                gain: read_f("gain", 0.80)?,
                preset_name,
                voice: VoiceParams::default(),
                custom_wt_a: None,
                lab: crate::devices::lab440::LabPatch::default().normalized(),
                custom_wt_b: None,
            };
            if ver >= 2 {
                let ids: Vec<u16> = params
                    .all_param_pairs()
                    .into_iter()
                    .filter(|(pid, _)| *pid >= 20)
                    .map(|(pid, _)| pid)
                    .collect();
                for pid in ids {
                    if let Some(loro::ValueOrContainer::Value(loro::LoroValue::Double(v))) =
                        map.get(&format!("p:{pid}"))
                    {
                        let v = v as f32;
                        if v.is_finite() {
                            params.set_param(pid, v);
                        }
                    }
                }
                let read_wt = |bin_key: &str, name_key: &str| {
                    let bytes = map
                        .get(bin_key)
                        .map(|v| v.get_deep_value())
                        .and_then(|v| v.as_binary().map(|b| b.to_vec()))?;
                    let name = match map.get(name_key) {
                        Some(loro::ValueOrContainer::Value(loro::LoroValue::String(s))) => {
                            s.to_string()
                        }
                        _ => "Vital WT".into(),
                    };
                    CustomWavetable::from_i16_bytes(name, &bytes).map(std::sync::Arc::new)
                };
                params.custom_wt_a = read_wt("wt_a", "wt_a_name");
                params.custom_wt_b = read_wt("wt_b", "wt_b_name");
            }
            params.clamp_all();
            synths.push(ProjectSynth { id, params });
        }
        synths.sort_by_key(|s| s.id.0);
        Ok(synths)
    }
}

#[cfg(test)]
#[test]
fn lab440_keeps_circuit_across_project_save() {
    use crate::devices::lab440;
    let doc = ProjectDoc::new("Circuit").unwrap();
    let mut params = lab440::preset(2);
    params.set_param(lab440::CAPACITANCE, 0.17);
    lab440::variation::stable_sub(&mut params.lab);
    params.set_param(lab440::variation::FILTER_DRIFT, 0.73);
    for id in lab440::lfo::R..=lab440::lfo::EDGE {
        params.set_param(id, (id - lab440::HQ) as f32 * 0.11);
    }
    params.set_param(lab440::OUTPUT_CONNECTED, 0.);
    params.lab = lab440::matrix::COLORS[0].apply(&params, 0.73).unwrap();
    params.set_param(lab440::UNISON, 1.);
    params.set_param(lab440::MPE, 1.);
    let mut graph = lab440::LabPatch::from_params(&params).graph;
    use lab440::graph::{Input, Node};
    graph.connect(Node::Slide, Input::Cutoff, -0.357).unwrap();
    params.set_param(lab440::B_FILTER_MODEL, 0.5);
    params.set_param(lab440::B_CUTOFF, 0.73);
    params.set_param(lab440::B_RESONANCE, 0.45);
    params.set_param(lab440::B_HQ, 0.);
    graph.connect(Node::Mix, Input::FilterB, 0.71).unwrap();
    graph.connect(Node::FilterB, Input::Vca, 0.4).unwrap();
    graph.connect(Node::Lfo, Input::CutoffB, -0.291).unwrap();
    graph.connect(Node::Wheel, Input::ResonanceB, 0.65).unwrap();
    lab440::matrix::store_graph(&mut params.lab, graph);
    let synth = ProjectSynth {
        id: InstrumentId(3),
        params,
    };
    use crate::musical::track::{Track, TrackKind};
    let mut track = Track::new("Circuit", TrackKind::Synth);
    track.instrument = Some(synth.id);
    doc.reconcile_tracks(&[track]).unwrap();
    doc.set_synths(std::slice::from_ref(&synth)).unwrap();
    let reopened = ProjectDoc::import(&doc.snapshot().unwrap()).unwrap();
    assert_eq!(reopened.synths().unwrap(), vec![synth]);
}

#[test]
#[cfg(test)]
fn chop_restores_markers_with_an_independent_sampler() {
    use crate::musical::track::{Track, TrackKind};
    let doc = ProjectDoc::new("Chop").unwrap();
    let mut tracks = [
        Track::new("Chop", TrackKind::Synth),
        Track::new("Sampler", TrackKind::Synth),
    ];
    let mut params = SamplerParams::new_chop();
    params.chop.as_mut().unwrap().replace([8.1, 33.25, 87.5]);
    params.chop.as_mut().unwrap().gate = true;
    params.sync_chop();
    let states = [
        ProjectSampler {
            id: InstrumentId(2),
            source: "loop.wav".into(),
            params,
        },
        ProjectSampler {
            id: InstrumentId(19),
            source: "pad.wav".into(),
            params: SamplerParams::default(),
        },
    ];
    for (track, state) in tracks.iter_mut().zip(&states) {
        track.instrument = Some(state.id);
    }
    doc.reconcile_tracks(&tracks).unwrap();
    doc.set_samplers(&states).unwrap();
    let restored = ProjectDoc::import(&doc.snapshot().unwrap()).unwrap();
    assert_eq!(restored.samplers().unwrap(), states);
}

#[cfg(test)]
mod chop_compatibility {
    use super::*;
    use crate::devices::sampler::{
        ATTACK, CLASSIC_LENGTH, CLASSIC_START, FADE_IN, FADE_OUT, RELEASE, VOICES,
        chop::{Page, Playback},
    };
    use crate::musical::track::{Track, TrackKind};

    fn saved(params: SamplerParams) -> ProjectDoc {
        let doc = ProjectDoc::new("Sample").unwrap();
        let mut track = Track::new("Test", TrackKind::Synth);
        let id = InstrumentId(2);
        track.instrument = Some(id);
        doc.reconcile_tracks(&[track]).unwrap();
        doc.set_samplers(&[ProjectSampler {
            id,
            source: "fixture.wav".into(),
            params,
        }])
        .unwrap();
        doc
    }

    fn reopen(doc: &ProjectDoc) -> SamplerParams {
        ProjectDoc::import(&doc.snapshot().unwrap())
            .unwrap()
            .samplers()
            .unwrap()
            .remove(0)
            .params
    }

    #[test]
    fn old_chop_maps_keep_their_pitch_trigger_and_fades_across_two_saves() {
        for (tag, page, gate) in [
            ("shot", Page::Shot, true),
            ("shot", Page::Shot, false),
            ("slice", Page::Slice, true),
            ("slice", Page::Slice, false),
            ("classic", Page::Classic, false),
        ] {
            let mut params = SamplerParams::new_chop();
            params.set(ATTACK, 7.5);
            params.set(RELEASE, 141.);
            params.set(VOICES, 2.);
            let doc = saved(params);
            let map = doc.doc.get_map("sampler:2");
            for spec in &PARAMS[FADE_IN..] {
                map.delete(spec.key).unwrap();
            }
            map.insert(
                "hay_chop",
                format!("{tag}|{gate}|true|125000,750000").as_str(),
            )
            .unwrap();
            let loaded = reopen(&doc);
            let c = loaded.chop.unwrap();
            assert_eq!(c.page, page);
            assert_eq!(c.gate, gate);
            assert!(c.snap && c.legacy_snap && !c.shot_keytrack);
            assert_eq!(c.legacy_envelope, page != Page::Classic);
            assert_eq!(c.first_key, 48);
            assert_eq!(c.positions().collect::<Vec<_>>(), vec![12.5, 75.]);
            assert_eq!(
                loaded.mode,
                if gate || page == Page::Classic {
                    PlayMode::Classic
                } else {
                    PlayMode::OneShot
                }
            );
            assert_eq!(loaded.keytrack, page == Page::Classic);
            assert_eq!(loaded.choke, page != Page::Classic);
            assert_eq!(
                loaded.get(VOICES),
                if page == Page::Classic { 2. } else { 32. }
            );
            assert_eq!((loaded.get(FADE_IN), loaded.get(FADE_OUT)), (7.5, 141.));
            assert_eq!(reopen(&saved(loaded.clone())), loaded);
            for id in [FADE_IN, FADE_OUT] {
                let mut edited = loaded.clone();
                edited.set(id, loaded.get(id));
                assert_eq!(edited.region_config(), loaded.region_config());
                edited.set(id, 12.);
                assert!(!edited.chop.unwrap().legacy_envelope);
                assert_eq!(reopen(&saved(edited.clone())), edited);
            }
        }
    }

    #[test]
    fn legacy_plain_sampler_keeps_its_voice_budget_and_envelope() {
        let mut params = SamplerParams::default();
        params.set(VOICES, 2.);
        params.set(ATTACK, 200.);
        let doc = saved(params.clone());
        let map = doc.doc.get_map("sampler:2");
        map.delete("hay_chop").unwrap();
        for spec in &PARAMS[FADE_IN..] {
            map.delete(spec.key).unwrap();
        }
        assert_eq!(reopen(&doc), params);
    }

    #[test]
    fn new_polyphony_and_fades_remain_independent_of_the_classic_envelope() {
        for playback in [Playback::Mono, Playback::Poly, Playback::Thru] {
            let mut params = SamplerParams::new_chop();
            let c = params.chop.as_mut().unwrap();
            c.playback = playback;
            c.first_key = 60;
            c.replace_regions(0., 100., 64);
            c.toggle_manual(62);
            params.set(VOICES, 2.);
            params.set(CLASSIC_START, 10.);
            params.set(CLASSIC_LENGTH, 62.);
            params.set(FADE_IN, 2.5);
            params.set(FADE_OUT, 500.);
            params.sync_chop();
            assert_eq!(reopen(&saved(params.clone())), params);
        }
    }
}

#[cfg(test)]
#[test]
fn choir_project_restores_vowel_ensemble_and_room() {
    use crate::{
        devices::synth::{choir, param},
        musical::track::{Track, TrackKind},
    };
    let doc = ProjectDoc::new("Choir").unwrap();
    let mut params = choir::preset(2);
    params.set_param(param::SHAPE, 0.13);
    params.set_param(param::TONE, 0.74);
    params.set_param(param::OSC_A_LEVEL, 1.);
    params.set_param(choir::PROPAGATION, 0.35);
    params.set_param(choir::NASAL, 0.27);
    params.set_param(choir::FIRST_VOICE, 3. / 13.);
    params.set_param(choir::CHARACTER, 0.92);
    params.set_param(choir::LINK, 0.61);
    let state = ProjectSynth {
        id: InstrumentId(4),
        params,
    };
    let mut track = Track::new("Hay Choir", TrackKind::Synth);
    track.instrument = Some(state.id);
    doc.reconcile_tracks(&[track]).unwrap();
    doc.set_synths(std::slice::from_ref(&state)).unwrap();
    let reopened = ProjectDoc::import(&doc.snapshot().unwrap()).unwrap();
    assert_eq!(reopened.synths().unwrap(), vec![state]);
}

#[test]
fn guitar_project_restores_model_capo_and_style() {
    use crate::{
        devices::synth::guitar,
        musical::track::{Track, TrackKind},
    };
    let doc = ProjectDoc::new("Guitar").unwrap();
    let mut params = guitar::preset();
    params.set_param(guitar::CAPO, 7. / 12.);
    params.set_param(guitar::NYLON, 1.);
    params.set_param(guitar::FUNK, 1.);
    let state = ProjectSynth {
        id: InstrumentId(4),
        params,
    };
    let mut track = Track::new("Hay Guitar", TrackKind::Synth);
    track.instrument = Some(state.id);
    doc.reconcile_tracks(&[track]).unwrap();
    doc.set_synths(std::slice::from_ref(&state)).unwrap();
    let reopened = ProjectDoc::import(&doc.snapshot().unwrap()).unwrap();
    assert_eq!(reopened.synths().unwrap(), vec![state]);
}
