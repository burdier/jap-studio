//! Editable timing and mix state, separated by field so independent changes merge cleanly.
use super::{ProjectDoc, order_id, read_bool, read_i64, read_string};
use crate::devices::utility_slot::UtilityState;
use crate::musical::{
    fx::FxId,
    midi_map::{MidiAction, MidiBindTarget, MidiBinding, MidiSource},
    model::InstrumentId,
    time::{Meter, Tempo},
    track::{TrackId, TrackMix},
    track_automation::{ArrangementAutomation, AutomationLane, AutomationParam, AutomationPoint},
};

const DEFAULT_LEVEL: i32 = 75;
const DEFAULT_PAN: i32 = 50;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ArrangementNavigation {
    pub markers: std::collections::BTreeMap<i64, String>,
    pub loop_region: Option<(i64, i64)>,
}

impl ProjectDoc {
    pub fn arrangement_navigation(&self) -> Result<ArrangementNavigation, String> {
        use loro::{LoroValue, ValueOrContainer::Value};
        let map = self.doc.get_map("arrangement_markers");
        let mut markers = std::collections::BTreeMap::new();
        for key in map.keys() {
            let tick = key.parse::<i64>().map_err(|_| "Invalid marker position")?;
            let label = read_string(&map, &key)?;
            if tick < 0 || label.trim().is_empty() {
                return Err("Invalid marker".into());
            }
            markers.insert(tick, label);
        }
        let loop_region = match self.doc.get_map("project").get("loop_region") {
            None => None,
            Some(Value(LoroValue::List(ticks))) => match ticks.as_slice() {
                [LoroValue::I64(start), LoroValue::I64(end)] if *start >= 0 && start < end => {
                    Some((*start, *end))
                }
                _ => return Err("Invalid loop region".into()),
            },
            _ => return Err("Invalid loop region".into()),
        };
        Ok(ArrangementNavigation {
            markers,
            loop_region,
        })
    }

    pub fn set_arrangement_navigation(
        &self,
        navigation: &ArrangementNavigation,
    ) -> Result<(), String> {
        use loro::LoroValue;
        if navigation
            .markers
            .iter()
            .any(|(tick, label)| *tick < 0 || label.trim().is_empty())
            || navigation
                .loop_region
                .is_some_and(|(start, end)| start < 0 || start >= end)
        {
            return Err("Invalid marker or loop region".into());
        }
        let previous = self.arrangement_navigation()?;
        let map = self.doc.get_map("arrangement_markers");
        for tick in previous
            .markers
            .keys()
            .filter(|tick| !navigation.markers.contains_key(tick))
        {
            map.delete(&tick.to_string()).map_err(|e| e.to_string())?;
        }
        for (tick, label) in &navigation.markers {
            if previous.markers.get(tick) != Some(label) {
                map.insert(&tick.to_string(), label.as_str())
                    .map_err(|e| e.to_string())?;
            }
        }
        if navigation.loop_region != previous.loop_region {
            let meta = self.doc.get_map("project");
            match navigation.loop_region {
                Some((start, end)) => meta.insert(
                    "loop_region",
                    LoroValue::List(vec![LoroValue::I64(start), LoroValue::I64(end)].into()),
                ),
                None => meta.delete("loop_region"),
            }
            .map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    pub fn set_timing(&self, tempo: Tempo, meter: Meter) -> Result<(), String> {
        self.set_tempo(tempo)?;
        self.set_meter(meter)
    }

    pub fn set_tempo(&self, tempo: Tempo) -> Result<(), String> {
        let micro_bpm = (tempo.bpm() * 1_000_000.0).round() as i64;
        self.doc
            .get_map("project")
            .insert("tempo_micro_bpm", micro_bpm)
            .map_err(|error| error.to_string())?;
        Ok(())
    }

    pub fn set_meter(&self, meter: Meter) -> Result<(), String> {
        self.doc
            .get_map("project")
            .insert("meter", meter.label())
            .map_err(|error| error.to_string())?;
        Ok(())
    }

    pub fn timing(&self) -> Result<(Tempo, Meter), String> {
        let meta = self.doc.get_map("project");
        let tempo = if meta.get("tempo_micro_bpm").is_some() {
            let bpm = read_i64(&meta, "tempo_micro_bpm")? as f64 / 1_000_000.0;
            Tempo::new(bpm).map_err(|error| error.to_string())?
        } else {
            Tempo::default()
        };
        let meter = if meta.get("meter").is_some() {
            let label = read_string(&meta, "meter")?;
            let (numerator, denominator) = label
                .split_once('/')
                .ok_or("Invalid session time signature")?;
            let numerator = numerator
                .parse::<u8>()
                .map_err(|_| "Invalid time signature numerator")?;
            let denominator = denominator
                .parse::<u8>()
                .map_err(|_| "Invalid time signature denominator")?;
            Meter::new(numerator, denominator).map_err(|error| error.to_string())?
        } else {
            Meter::default()
        };
        Ok((tempo, meter))
    }

    pub fn set_track_mix(&self, id: TrackId, mix: TrackMix) -> Result<(), String> {
        if !(0..=100).contains(&mix.level) || !(0..=100).contains(&mix.pan) {
            return Err("Level or pan out of range".into());
        }
        self.require_track(id)?;
        self.set_track_level(id, mix.level)?;
        self.set_track_pan(id, mix.pan)
    }

    pub fn set_track_level(&self, id: TrackId, level: i32) -> Result<(), String> {
        if !(0..=100).contains(&level) {
            return Err("Track level out of range".into());
        }
        self.require_track(id)?;
        self.doc
            .get_map(format!("track:{}", id.0))
            .insert("level", i64::from(level))
            .map_err(|error| error.to_string())?;
        Ok(())
    }

    pub fn set_track_pan(&self, id: TrackId, pan: i32) -> Result<(), String> {
        if !(0..=100).contains(&pan) {
            return Err("Track pan out of range".into());
        }
        self.require_track(id)?;
        self.doc
            .get_map(format!("track:{}", id.0))
            .insert("pan", i64::from(pan))
            .map_err(|error| error.to_string())?;
        Ok(())
    }

    pub fn track_mix(&self, id: TrackId) -> Result<TrackMix, String> {
        self.require_track(id)?;
        let map = self.doc.get_map(format!("track:{}", id.0));
        let level = if map.get("level").is_some() {
            i32::try_from(read_i64(&map, "level")?).map_err(|_| "Track level out of range")?
        } else {
            DEFAULT_LEVEL
        };
        let pan = if map.get("pan").is_some() {
            i32::try_from(read_i64(&map, "pan")?).map_err(|_| "Track pan out of range")?
        } else {
            DEFAULT_PAN
        };
        if !(0..=100).contains(&level) || !(0..=100).contains(&pan) {
            return Err("Level or pan out of range".into());
        }
        Ok(TrackMix { level, pan })
    }

    pub fn set_master_utility(&self, state: UtilityState) -> Result<(), String> {
        if !state.gain.is_finite() || !(0.0..=2.0).contains(&state.gain) {
            return Err("Utility gain out of range".into());
        }
        let map = self.doc.get_map("master_utility");
        map.insert("inserted", state.inserted)
            .map_err(|e| e.to_string())?;
        map.insert("bypassed", state.bypassed)
            .map_err(|e| e.to_string())?;
        map.insert("gain", f64::from(state.gain))
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn master_utility(&self) -> Result<UtilityState, String> {
        let map = self.doc.get_map("master_utility");
        if map.get("inserted").is_none() {
            return Ok(UtilityState::default());
        }
        let inserted = read_bool(&map, "inserted")?;
        let bypassed = read_bool(&map, "bypassed")?;
        let gain = match map.get("gain") {
            Some(loro::ValueOrContainer::Value(loro::LoroValue::Double(v))) => v as f32,
            _ => return Err("Invalid Utility gain".into()),
        };
        if !gain.is_finite() || !(0.0..=2.0).contains(&gain) {
            return Err("Utility gain out of range".into());
        }
        Ok(UtilityState {
            inserted,
            bypassed,
            gain,
        })
    }

    pub fn set_master_chain(&self, chain: &crate::musical::fx::FxChain) -> Result<(), String> {
        super::fx::write_chain(&self.doc, crate::musical::track::MASTER_TRACK_ID, chain)
    }

    pub fn master_chain(&self) -> Result<crate::musical::fx::FxChain, String> {
        super::fx::read_chain(&self.doc, crate::musical::track::MASTER_TRACK_ID)
    }

    pub fn track_automation(&self) -> Result<ArrangementAutomation, String> {
        use loro::{LoroValue, ValueOrContainer::Value};
        let map = self.doc.get_map("track_automation");
        let curves_map = self.doc.get_map("track_automation_curves");
        let mut automation = ArrangementAutomation::default();
        for key in map.keys() {
            let Some((raw_id, suffix)) = key.split_once(':') else {
                continue;
            };
            let Ok(id) = raw_id.parse::<u32>() else {
                continue;
            };
            let Some(param) = AutomationParam::from_suffix(suffix) else {
                continue;
            };
            let Some(Value(LoroValue::List(values))) = map.get(&key) else {
                return Err("Invalid automation curve".into());
            };
            if values.len() % 2 != 0 {
                return Err("Incomplete automation points".into());
            }
            let curves_opt = match curves_map.get(&key) {
                Some(Value(LoroValue::List(list))) if list.len() == values.len() / 2 => Some(list),
                _ => None,
            };
            let mut points = Vec::with_capacity(values.len() / 2);
            for (idx, pair) in values.chunks_exact(2).enumerate() {
                let (LoroValue::Double(beat), LoroValue::Double(val)) = (&pair[0], &pair[1]) else {
                    return Err("Invalid automation value".into());
                };
                let curve = curves_opt
                    .as_ref()
                    .and_then(|list| list.get(idx))
                    .and_then(|v| match v {
                        LoroValue::Double(c) => Some(*c as f32),
                        _ => None,
                    })
                    .unwrap_or(0.0);
                points.push(AutomationPoint::with_curve(*beat, *val as f32, curve));
            }
            let lane = AutomationLane::restore(points)?;
            if !lane.is_empty() {
                *automation
                    .tracks
                    .entry(TrackId(id))
                    .or_default()
                    .lane_mut(param) = lane;
            }
        }
        Ok(automation)
    }

    pub fn set_track_automation(&self, automation: &ArrangementAutomation) -> Result<(), String> {
        use loro::LoroValue;
        let map = self.doc.get_map("track_automation");
        let curves_map = self.doc.get_map("track_automation_curves");
        let mut desired: std::collections::BTreeMap<String, Vec<LoroValue>> =
            std::collections::BTreeMap::new();
        let mut desired_curves: std::collections::BTreeMap<String, Vec<LoroValue>> =
            std::collections::BTreeMap::new();
        for (&track_id, track_auto) in &automation.tracks {
            track_auto.for_each_non_empty(|param, lane| {
                let key = format!("{}:{}", track_id.0, param.key_suffix());
                let mut flat = Vec::with_capacity(lane.len() * 2);
                let mut has_curve = false;
                for point in lane.points() {
                    flat.push(LoroValue::Double(point.beat));
                    flat.push(LoroValue::Double(f64::from(point.value)));
                    if point.curve.abs() > 1e-4 {
                        has_curve = true;
                    }
                }
                if has_curve {
                    let curves = lane
                        .points()
                        .iter()
                        .map(|p| LoroValue::Double(f64::from(p.curve)))
                        .collect();
                    desired_curves.insert(key.clone(), curves);
                }
                desired.insert(key, flat);
            });
        }
        let existing_keys: Vec<String> = map.keys().map(|k| k.to_string()).collect();
        for key in existing_keys {
            if !desired.contains_key(&key) {
                map.delete(&key).map_err(|e| e.to_string())?;
            }
        }
        let existing_curve_keys: Vec<String> = curves_map.keys().map(|k| k.to_string()).collect();
        for key in existing_curve_keys {
            if !desired_curves.contains_key(&key) {
                curves_map.delete(&key).map_err(|e| e.to_string())?;
            }
        }
        let previous = self.track_automation().unwrap_or_default();
        for (key, flat) in desired {
            let changed = match key.split_once(':') {
                Some((id_str, suf)) => {
                    match (id_str.parse::<u32>(), AutomationParam::from_suffix(suf)) {
                        (Ok(id), Some(param)) => {
                            let prev = previous.lane(TrackId(id), param);
                            let curr = automation.lane(TrackId(id), param);
                            prev != curr
                        }
                        _ => true,
                    }
                }
                None => true,
            };
            if changed {
                map.insert(&key, LoroValue::List(flat.into()))
                    .map_err(|e| e.to_string())?;
                if let Some(curves) = desired_curves.get(&key) {
                    curves_map
                        .insert(&key, LoroValue::List(curves.clone().into()))
                        .map_err(|e| e.to_string())?;
                }
            }
        }
        Ok(())
    }

    pub fn modulation(&self) -> Result<crate::musical::modulation::ModulationMatrix, String> {
        use crate::musical::{
            env_follower::{EnvFollowerSpec, EnvInputSource},
            modulation::{
                LfoDivision, LfoPolarity, LfoRate, LfoShape, LfoSpec, ModRoute, ModSourceId,
                ModulationMatrix,
            },
        };
        use loro::{LoroValue, ValueOrContainer::Value};

        let mut matrix = ModulationMatrix::default();
        let lfo_map = self.doc.get_map("modulation_lfos");
        let mut lfo_keys: Vec<String> = lfo_map.keys().map(|k| k.to_string()).collect();
        lfo_keys.sort();
        for key in lfo_keys {
            let Some(Value(LoroValue::List(items))) = lfo_map.get(&key) else {
                continue;
            };
            if items.len() < 8 {
                continue;
            }
            let (
                LoroValue::I64(raw_id),
                LoroValue::String(name),
                LoroValue::String(shape_key),
                LoroValue::String(rate_kind),
                LoroValue::Double(rate_hz),
                LoroValue::String(rate_div),
                LoroValue::Double(phase),
                LoroValue::String(pol_key),
            ) = (
                &items[0], &items[1], &items[2], &items[3], &items[4], &items[5], &items[6],
                &items[7],
            )
            else {
                continue;
            };
            let enabled = match items.get(8) {
                Some(LoroValue::Bool(b)) => *b,
                _ => true,
            };
            let Ok(id) = u32::try_from(*raw_id) else {
                continue;
            };
            let shape = LfoShape::parse(shape_key.as_str()).unwrap_or_default();
            let rate = if rate_kind.as_str() == "hz" {
                LfoRate::hz(*rate_hz as f32)
            } else {
                LfoRate::Sync(LfoDivision::parse(rate_div.as_str()).unwrap_or_default())
            };
            let polarity = LfoPolarity::parse(pol_key.as_str()).unwrap_or_default();
            matrix.lfos.push(LfoSpec {
                id: ModSourceId(id),
                name: name.to_string(),
                shape,
                rate,
                phase: (*phase as f32).rem_euclid(1.0),
                polarity,
                enabled,
            });
        }

        let env_map = self.doc.get_map("modulation_env_followers");
        let mut env_keys: Vec<String> = env_map.keys().map(|k| k.to_string()).collect();
        env_keys.sort();
        for key in env_keys {
            let Some(Value(LoroValue::List(items))) = env_map.get(&key) else {
                continue;
            };
            if items.len() < 9 {
                continue;
            }
            let (
                LoroValue::I64(raw_id),
                LoroValue::String(name),
                LoroValue::I64(raw_owner),
                LoroValue::String(input_key),
                LoroValue::Double(gain),
                LoroValue::Double(rise_ms),
                LoroValue::Double(fall_ms),
                LoroValue::String(pol_key),
                LoroValue::Bool(enabled),
            ) = (
                &items[0], &items[1], &items[2], &items[3], &items[4], &items[5], &items[6],
                &items[7], &items[8],
            )
            else {
                continue;
            };
            let (Ok(id), Ok(owner)) = (u32::try_from(*raw_id), u32::try_from(*raw_owner)) else {
                continue;
            };
            matrix.env_followers.push(EnvFollowerSpec {
                id: ModSourceId(id),
                name: name.to_string(),
                owner: TrackId(owner),
                input: EnvInputSource::parse(input_key.as_str()),
                gain: (*gain as f32).clamp(EnvFollowerSpec::MIN_GAIN, EnvFollowerSpec::MAX_GAIN),
                rise_ms: (*rise_ms as f32)
                    .clamp(EnvFollowerSpec::MIN_RISE_MS, EnvFollowerSpec::MAX_RISE_MS),
                fall_ms: (*fall_ms as f32)
                    .clamp(EnvFollowerSpec::MIN_FALL_MS, EnvFollowerSpec::MAX_FALL_MS),
                polarity: LfoPolarity::parse(pol_key.as_str()).unwrap_or(LfoPolarity::Unipolar),
                enabled: *enabled,
            });
        }

        let route_map = self.doc.get_map("modulation_routes");
        let mut route_keys: Vec<String> = route_map.keys().map(|k| k.to_string()).collect();
        route_keys.sort();
        for key in route_keys {
            let Some(Value(LoroValue::List(items))) = route_map.get(&key) else {
                continue;
            };
            if items.len() < 6 {
                continue;
            }
            let (
                LoroValue::I64(raw_id),
                LoroValue::I64(raw_source),
                LoroValue::I64(raw_track),
                LoroValue::String(param_suffix),
                LoroValue::Double(depth),
                LoroValue::Bool(enabled),
            ) = (
                &items[0], &items[1], &items[2], &items[3], &items[4], &items[5],
            )
            else {
                continue;
            };
            let (Ok(id), Ok(source), Ok(track), Some(param)) = (
                u32::try_from(*raw_id),
                u32::try_from(*raw_source),
                u32::try_from(*raw_track),
                AutomationParam::from_suffix(param_suffix.as_str()),
            ) else {
                continue;
            };
            matrix.routes.push(ModRoute {
                id,
                source: ModSourceId(source),
                track: TrackId(track),
                param,
                depth: (*depth as f32).clamp(-1.0, 1.0),
                enabled: *enabled,
            });
        }
        Ok(matrix)
    }

    pub fn set_modulation(
        &self,
        matrix: &crate::musical::modulation::ModulationMatrix,
    ) -> Result<(), String> {
        use crate::musical::modulation::LfoRate;
        use loro::LoroValue;

        let lfo_map = self.doc.get_map("modulation_lfos");
        let existing_lfos: Vec<String> = lfo_map.keys().map(|k| k.to_string()).collect();
        let mut desired_lfos = std::collections::BTreeSet::new();
        for lfo in &matrix.lfos {
            let key = format!("lfo:{:04}", lfo.id.0);
            desired_lfos.insert(key.clone());
            let (rate_kind, rate_hz, rate_div) = match lfo.rate {
                LfoRate::Hz(hz) => ("hz", f64::from(hz), ""),
                LfoRate::Sync(div) => ("sync", 0.0, div.key()),
            };
            let entry = vec![
                LoroValue::I64(i64::from(lfo.id.0)),
                LoroValue::String(lfo.name.clone().into()),
                LoroValue::String(lfo.shape.key().into()),
                LoroValue::String(rate_kind.into()),
                LoroValue::Double(rate_hz),
                LoroValue::String(rate_div.into()),
                LoroValue::Double(f64::from(lfo.phase)),
                LoroValue::String(lfo.polarity.key().into()),
                LoroValue::Bool(lfo.enabled),
            ];
            lfo_map
                .insert(&key, LoroValue::List(entry.into()))
                .map_err(|e| e.to_string())?;
        }
        for key in existing_lfos {
            if !desired_lfos.contains(&key) {
                lfo_map.delete(&key).map_err(|e| e.to_string())?;
            }
        }

        let env_map = self.doc.get_map("modulation_env_followers");
        let existing_envs: Vec<String> = env_map.keys().map(|k| k.to_string()).collect();
        let mut desired_envs = std::collections::BTreeSet::new();
        for env in &matrix.env_followers {
            let key = format!("env:{:04}", env.id.0);
            desired_envs.insert(key.clone());
            let entry = vec![
                LoroValue::I64(i64::from(env.id.0)),
                LoroValue::String(env.name.clone().into()),
                LoroValue::I64(i64::from(env.owner.0)),
                LoroValue::String(env.input.key().into()),
                LoroValue::Double(f64::from(env.gain)),
                LoroValue::Double(f64::from(env.rise_ms)),
                LoroValue::Double(f64::from(env.fall_ms)),
                LoroValue::String(env.polarity.key().into()),
                LoroValue::Bool(env.enabled),
            ];
            env_map
                .insert(&key, LoroValue::List(entry.into()))
                .map_err(|e| e.to_string())?;
        }
        for key in existing_envs {
            if !desired_envs.contains(&key) {
                env_map.delete(&key).map_err(|e| e.to_string())?;
            }
        }

        let route_map = self.doc.get_map("modulation_routes");
        let existing_routes: Vec<String> = route_map.keys().map(|k| k.to_string()).collect();
        let mut desired_routes = std::collections::BTreeSet::new();
        for route in &matrix.routes {
            let key = format!("route:{:04}", route.id);
            desired_routes.insert(key.clone());
            let entry = vec![
                LoroValue::I64(i64::from(route.id)),
                LoroValue::I64(i64::from(route.source.0)),
                LoroValue::I64(i64::from(route.track.0)),
                LoroValue::String(route.param.key_suffix().into()),
                LoroValue::Double(f64::from(route.depth)),
                LoroValue::Bool(route.enabled),
            ];
            route_map
                .insert(&key, LoroValue::List(entry.into()))
                .map_err(|e| e.to_string())?;
        }
        for key in existing_routes {
            if !desired_routes.contains(&key) {
                route_map.delete(&key).map_err(|e| e.to_string())?;
            }
        }
        Ok(())
    }

    pub fn midi_bindings(&self) -> Result<Option<Vec<MidiBinding>>, String> {
        use loro::{LoroValue, ValueOrContainer::Value};
        let meta = self.doc.get_map("project");
        if meta.get("midi_bindings_saved").is_none() {
            return Ok(None);
        }
        let map = self.doc.get_map("midi_bindings");
        let mut keys: Vec<String> = map.keys().map(|k| k.to_string()).collect();
        keys.sort();
        let mut bindings = Vec::with_capacity(keys.len());
        for key in keys {
            let Some(target) = decode_midi_target(&key) else {
                continue;
            };
            let Some(Value(LoroValue::List(values))) = map.get(&key) else {
                return Err("Invalid MIDI Learn binding".into());
            };
            let [
                LoroValue::String(kind),
                LoroValue::I64(num),
                LoroValue::Double(min),
                LoroValue::Double(max),
            ] = values.as_slice()
            else {
                return Err("Invalid MIDI Learn binding format".into());
            };
            let num = u8::try_from(*num).map_err(|_| "MIDI number out of range")?;
            let source = match kind.as_str() {
                "cc" => MidiSource::Cc(num),
                "note" => MidiSource::Note(num),
                _ => return Err("Unknown MIDI Learn source".into()),
            };
            bindings.push(MidiBinding {
                source,
                target,
                min: (*min as f32).clamp(0.0, 1.0),
                max: (*max as f32).clamp(0.0, 1.0),
            });
        }
        Ok(Some(bindings))
    }

    pub fn set_midi_bindings(&self, bindings: &[MidiBinding]) -> Result<(), String> {
        use loro::LoroValue;
        self.doc
            .get_map("project")
            .insert("midi_bindings_saved", true)
            .map_err(|e| e.to_string())?;
        let map = self.doc.get_map("midi_bindings");
        let mut desired: std::collections::BTreeMap<String, Vec<LoroValue>> =
            std::collections::BTreeMap::new();
        for binding in bindings {
            let key = encode_midi_target(binding.target);
            let (kind, num) = match binding.source {
                MidiSource::Cc(cc) => ("cc", i64::from(cc)),
                MidiSource::Note(note) => ("note", i64::from(note)),
            };
            desired.insert(
                key,
                vec![
                    LoroValue::String(kind.into()),
                    LoroValue::I64(num),
                    LoroValue::Double(f64::from(binding.min.clamp(0.0, 1.0))),
                    LoroValue::Double(f64::from(binding.max.clamp(0.0, 1.0))),
                ],
            );
        }
        let existing_keys: Vec<String> = map.keys().map(|k| k.to_string()).collect();
        for key in existing_keys {
            if !desired.contains_key(&key) {
                map.delete(&key).map_err(|e| e.to_string())?;
            }
        }
        for (key, payload) in desired {
            map.insert(&key, LoroValue::List(payload.into()))
                .map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    fn require_track(&self, id: TrackId) -> Result<(), String> {
        let order = self.doc.get_movable_list("track_order");
        if (0..order.len()).any(|index| order_id(&order, index) == Some(id)) {
            Ok(())
        } else {
            Err("Track does not exist in document".into())
        }
    }
}

fn encode_midi_target(target: MidiBindTarget) -> String {
    match target {
        MidiBindTarget::TrackVolume(id) => format!("track_vol:{}", id.0),
        MidiBindTarget::TrackPan(id) => format!("track_pan:{}", id.0),
        MidiBindTarget::TrackSend { track, target } => {
            format!("track_send:{}:{}", track.0, target.0)
        }
        MidiBindTarget::MasterGain => "master_gain".into(),
        MidiBindTarget::InstrumentParam(idx) => format!("inst_param:{idx}"),
        MidiBindTarget::FxParam { track, fx, param } => {
            format!("fx_param:{}:{}:{param}", track.0, fx.0)
        }
        MidiBindTarget::VstInstrumentParam { instrument, param } => {
            format!("vst_param:{}:{param}", instrument.0)
        }
        MidiBindTarget::Action(action) => format!(
            "action:{}",
            match action {
                MidiAction::PlayToggle => "play_toggle",
                MidiAction::Stop => "stop",
                MidiAction::RecordToggle => "record_toggle",
                MidiAction::CaptureMidi => "capture_midi",
                MidiAction::NextBank => "next_bank",
                MidiAction::PrevBank => "prev_bank",
                MidiAction::NextPreset => "next_preset",
                MidiAction::PrevPreset => "prev_preset",
            }
        ),
    }
}

fn decode_midi_target(key: &str) -> Option<MidiBindTarget> {
    if key == "master_gain" {
        return Some(MidiBindTarget::MasterGain);
    }
    let parts: Vec<&str> = key.split(':').collect();
    match parts.as_slice() {
        ["track_vol", id] => Some(MidiBindTarget::TrackVolume(TrackId(id.parse().ok()?))),
        ["track_pan", id] => Some(MidiBindTarget::TrackPan(TrackId(id.parse().ok()?))),
        ["track_send", track, target] => Some(MidiBindTarget::TrackSend {
            track: TrackId(track.parse().ok()?),
            target: TrackId(target.parse().ok()?),
        }),
        ["inst_param", idx] => Some(MidiBindTarget::InstrumentParam(idx.parse().ok()?)),
        ["fx_param", track, fx, param] => Some(MidiBindTarget::FxParam {
            track: TrackId(track.parse().ok()?),
            fx: FxId(fx.parse().ok()?),
            param: param.parse().ok()?,
        }),
        ["vst_param", inst, param] => Some(MidiBindTarget::VstInstrumentParam {
            instrument: InstrumentId(inst.parse().ok()?),
            param: param.parse().ok()?,
        }),
        ["action", name] => Some(MidiBindTarget::Action(match *name {
            "play_toggle" => MidiAction::PlayToggle,
            "stop" => MidiAction::Stop,
            "record_toggle" => MidiAction::RecordToggle,
            "capture_midi" => MidiAction::CaptureMidi,
            "next_bank" => MidiAction::NextBank,
            "prev_bank" => MidiAction::PrevBank,
            "next_preset" => MidiAction::NextPreset,
            "prev_preset" => MidiAction::PrevPreset,
            _ => return None,
        })),
        _ => None,
    }
}
