//! Jap adds its curated JSON bank to the shared synthesizer model.
pub use lab440_engine::devices::synth::*;

pub fn vital_factory_presets() -> Vec<(&'static str, &'static str, SynthParams)> {
    let bank = lab440_engine::devices::synth::vital_factory_presets();
    #[cfg(feature = "ui")]
    let bank = {
        let mut bank = bank;
        bank.extend(curated_json_presets().iter().cloned());
        bank
    };
    bank
}

#[cfg(feature = "ui")]
fn curated_json_presets() -> &'static [(&'static str, &'static str, SynthParams)] {
    use std::sync::OnceLock;
    static BANK: OnceLock<Vec<(&'static str, &'static str, SynthParams)>> = OnceLock::new();
    BANK.get_or_init(parse_curated_json_bank)
}

#[cfg(feature = "ui")]
fn parse_curated_json_bank() -> Vec<(&'static str, &'static str, SynthParams)> {
    let raw = include_str!("../../assets/presets/synth/vitalis_presets.json");
    let Ok(items) = serde_json::from_str::<Vec<serde_json::Value>>(raw) else {
        return Vec::new();
    };
    items.iter().filter_map(parse_curated_json_entry).collect()
}

#[cfg(feature = "ui")]
fn parse_curated_json_entry(
    v: &serde_json::Value,
) -> Option<(&'static str, &'static str, SynthParams)> {
    let name_raw = v.get("name")?.as_str()?;
    let name: &'static str = Box::leak(name_raw.to_owned().into_boxed_str());
    let category = match v.get("category").and_then(|c| c.as_str()).unwrap_or("") {
        "Vital Pad" => "Vital Pad",
        "Vital Bass" => "Vital Bass",
        "Vital Lead" => "Vital Lead",
        "Vital Pluck" => "Vital Pluck",
        "Vital Bell" => "Vital Bell",
        "Vital Brass" => "Vital Brass",
        "Vital Keys" => "Vital Keys",
        "Vital Vocal" => "Vital Vocal",
        "Vital FX" => "Vital FX",
        _ => "Vital Texture",
    };
    let room = match v.get("room").and_then(|r| r.as_str()).unwrap_or("Hall") {
        "Close" => RoomKind::Close,
        "Wood" => RoomKind::Wood,
        "Open" => RoomKind::Open,
        _ => RoomKind::Hall,
    };
    let mode = match v.get("mode").and_then(|m| m.as_str()).unwrap_or("Hold") {
        "Hit" => EnvelopeMode::Hit,
        "Swell" => EnvelopeMode::Swell,
        _ => EnvelopeMode::Hold,
    };
    let gf = |k: &str, d: f32| {
        v.get(k)
            .and_then(|x| x.as_f64())
            .map(|x| x as f32)
            .unwrap_or(d)
    };
    let mut p = SynthParams {
        engine: SynthEngineKind::Wavetable,
        room,
        distance: gf("distance", 0.30),
        shape: gf("shape", 0.48),
        tone: gf("tone", 0.52),
        body: gf("body", 0.70),
        motion: gf("motion", 0.25),
        mode,
        time: gf("time", 0.48),
        touch: gf("touch", 0.75),
        glide: gf("glide", 0.0),
        gain: gf("gain", 0.74),
        preset_name: name.into(),
        custom_wt_a: None,
        lab: crate::devices::lab440::LabPatch::default().normalized(),
        custom_wt_b: None,
        voice: VoiceParams::default(),
    };
    if let Some(vo) = v.get("voice").and_then(|x| x.as_object()) {
        for (k, val) in vo {
            let pid = match k.as_str() {
                "osc_a_table" => Some((param::OSC_A_TABLE, parse_wt_kind(val) as u8 as f32)),
                "osc_a_level" => val.as_f64().map(|x| (param::OSC_A_LEVEL, x as f32)),
                "osc_a_unison" => val.as_f64().map(|x| (param::OSC_A_UNISON, x as f32)),
                "osc_a_detune" => val.as_f64().map(|x| (param::OSC_A_DETUNE, x as f32)),
                "osc_a_spread" => val.as_f64().map(|x| (param::OSC_A_SPREAD, x as f32)),
                "osc_a_warp_mode" => {
                    Some((param::OSC_A_WARP_MODE, parse_warp_kind(val) as u8 as f32))
                }
                "osc_a_warp" => val.as_f64().map(|x| (param::OSC_A_WARP, x as f32)),
                "osc_a_semi" => val.as_f64().map(|x| (param::OSC_A_SEMI, x as f32)),
                "osc_b_table" => Some((param::OSC_B_TABLE, parse_wt_kind(val) as u8 as f32)),
                "osc_b_level" => val.as_f64().map(|x| (param::OSC_B_LEVEL, x as f32)),
                "osc_b_pos" => val.as_f64().map(|x| (param::OSC_B_POS, x as f32)),
                "osc_b_semi" => val.as_f64().map(|x| (param::OSC_B_SEMI, x as f32)),
                "osc_b_fine" => val.as_f64().map(|x| (param::OSC_B_FINE, x as f32)),
                "osc_b_unison" => val.as_f64().map(|x| (param::OSC_B_UNISON, x as f32)),
                "osc_b_detune" => val.as_f64().map(|x| (param::OSC_B_DETUNE, x as f32)),
                "sub_level" => val.as_f64().map(|x| (param::SUB_LEVEL, x as f32)),
                "sub_octave" => val.as_f64().map(|x| (param::SUB_OCTAVE, x as f32)),
                "noise_level" => val.as_f64().map(|x| (param::NOISE_LEVEL, x as f32)),
                "noise_color" => val.as_f64().map(|x| (param::NOISE_COLOR, x as f32)),
                "filter_kind" => Some((param::FILTER_KIND, parse_filter_kind(val) as u8 as f32)),
                "filter_res" => val.as_f64().map(|x| (param::FILTER_RES, x as f32)),
                "filter_drive" => val.as_f64().map(|x| (param::FILTER_DRIVE, x as f32)),
                "filter_keytrack" => val.as_f64().map(|x| (param::FILTER_KEYTRACK, x as f32)),
                "env1_attack" => {
                    p.voice.env1_override = true;
                    val.as_f64().map(|x| (param::ENV1_ATTACK, x as f32))
                }
                "env1_decay" => {
                    p.voice.env1_override = true;
                    val.as_f64().map(|x| (param::ENV1_DECAY, x as f32))
                }
                "env1_sustain" => {
                    p.voice.env1_override = true;
                    val.as_f64().map(|x| (param::ENV1_SUSTAIN, x as f32))
                }
                "env1_release" => {
                    p.voice.env1_override = true;
                    val.as_f64().map(|x| (param::ENV1_RELEASE, x as f32))
                }
                "env2_attack" => val.as_f64().map(|x| (param::ENV2_ATTACK, x as f32)),
                "env2_decay" => val.as_f64().map(|x| (param::ENV2_DECAY, x as f32)),
                "env2_sustain" => val.as_f64().map(|x| (param::ENV2_SUSTAIN, x as f32)),
                "env2_release" => val.as_f64().map(|x| (param::ENV2_RELEASE, x as f32)),
                "env3_decay" => val.as_f64().map(|x| (param::ENV3_DECAY, x as f32)),
                "lfo1_shape" => Some((param::LFO1_SHAPE, parse_lfo_kind(val) as u8 as f32)),
                "lfo1_rate" => val.as_f64().map(|x| (param::LFO1_RATE, x as f32)),
                "lfo1_sync" => val
                    .as_bool()
                    .map(|b| (param::LFO1_SYNC, if b { 1.0 } else { 0.0 })),
                "lfo1_retrigger" => val
                    .as_bool()
                    .map(|b| (param::LFO1_RETRIGGER, if b { 1.0 } else { 0.0 })),
                "lfo2_shape" => Some((param::LFO2_SHAPE, parse_lfo_kind(val) as u8 as f32)),
                "lfo2_rate" => val.as_f64().map(|x| (param::LFO2_RATE, x as f32)),
                "lfo2_sync" => val
                    .as_bool()
                    .map(|b| (param::LFO2_SYNC, if b { 1.0 } else { 0.0 })),
                "lfo2_retrigger" => val
                    .as_bool()
                    .map(|b| (param::LFO2_RETRIGGER, if b { 1.0 } else { 0.0 })),
                "chorus_mix" => val.as_f64().map(|x| (param::CHORUS_MIX, x as f32)),
                "chorus_rate" => val.as_f64().map(|x| (param::CHORUS_RATE, x as f32)),
                "dist_mode" => Some((param::DIST_MODE, parse_dist_kind(val) as u8 as f32)),
                "dist_drive" => val.as_f64().map(|x| (param::DIST_DRIVE, x as f32)),
                "dist_mix" => val.as_f64().map(|x| (param::DIST_MIX, x as f32)),
                _ => None,
            };
            if let Some((id, num)) = pid {
                p.set_param(id, num);
            }
        }
    }
    if let Some(arr) = v.get("matrix").and_then(|x| x.as_array()) {
        for (i, entry) in arr.iter().take(MATRIX_SLOTS).enumerate() {
            let Some(row) = entry.as_array() else {
                continue;
            };
            let src = row.first().and_then(|x| x.as_str()).unwrap_or("");
            let tgt = row.get(1).and_then(|x| x.as_str()).unwrap_or("");
            let amt = row.get(2).and_then(|x| x.as_f64()).unwrap_or(0.0) as f32;
            p.voice.matrix[i] = ModSlot {
                source: parse_mod_src(src),
                target: parse_mod_tgt(tgt),
                amount: amt.clamp(-1.0, 1.0),
            };
        }
    }
    p.clamp_all();
    Some((name, category, p))
}

#[cfg(feature = "ui")]
fn parse_wt_kind(v: &serde_json::Value) -> WavetableKind {
    match v.as_str().unwrap_or("") {
        "AnalogWarm" => WavetableKind::AnalogWarm,
        "DigitalGlass" => WavetableKind::DigitalGlass,
        "VocalFormant" => WavetableKind::VocalFormant,
        "GrowlBass" => WavetableKind::GrowlBass,
        "OrganBell" => WavetableKind::OrganBell,
        "PluckString" => WavetableKind::PluckString,
        "HarshFold" => WavetableKind::HarshFold,
        _ => WavetableKind::BasicShapes,
    }
}

#[cfg(feature = "ui")]
fn parse_warp_kind(v: &serde_json::Value) -> WarpMode {
    match v.as_str().unwrap_or("") {
        "Sync" => WarpMode::Sync,
        "Bend" => WarpMode::Bend,
        "Fold" => WarpMode::Fold,
        "FmFromB" => WarpMode::FmFromB,
        "RingMod" => WarpMode::RingMod,
        _ => WarpMode::Off,
    }
}

#[cfg(feature = "ui")]
fn parse_filter_kind(v: &serde_json::Value) -> FilterKind {
    match v.as_str().unwrap_or("") {
        "Lp24" => FilterKind::Lp24,
        "Bp12" => FilterKind::Bp12,
        "Hp12" => FilterKind::Hp12,
        "Notch" => FilterKind::Notch,
        _ => FilterKind::Lp12,
    }
}

#[cfg(feature = "ui")]
fn parse_lfo_kind(v: &serde_json::Value) -> LfoShape {
    match v.as_str().unwrap_or("") {
        "Tri" => LfoShape::Tri,
        "SawUp" => LfoShape::SawUp,
        "SawDown" => LfoShape::SawDown,
        "Square" => LfoShape::Square,
        "Random" => LfoShape::Random,
        _ => LfoShape::Sine,
    }
}

#[cfg(feature = "ui")]
fn parse_dist_kind(v: &serde_json::Value) -> DistMode {
    match v.as_str().unwrap_or("") {
        "Hard" => DistMode::Hard,
        "Fold" => DistMode::Fold,
        "Bitcrush" => DistMode::Bitcrush,
        _ => DistMode::Soft,
    }
}

#[cfg(feature = "ui")]
fn parse_mod_src(s: &str) -> ModSource {
    match s {
        "Env1" => ModSource::Env1,
        "Env2" => ModSource::Env2,
        "Env3" => ModSource::Env3,
        "Lfo1" => ModSource::Lfo1,
        "Lfo2" => ModSource::Lfo2,
        "Velocity" => ModSource::Velocity,
        "Keytrack" => ModSource::Keytrack,
        "ModWheel" => ModSource::ModWheel,
        "Random" => ModSource::Random,
        "Distance" => ModSource::Distance,
        "Tone" => ModSource::Tone,
        "Shape" => ModSource::Shape,
        "Body" => ModSource::Body,
        "Motion" => ModSource::Motion,
        _ => ModSource::None,
    }
}

#[cfg(feature = "ui")]
fn parse_mod_tgt(s: &str) -> ModTarget {
    match s {
        "OscAPos" => ModTarget::OscAPos,
        "OscAWarp" => ModTarget::OscAWarp,
        "OscAPitch" => ModTarget::OscAPitch,
        "OscADetune" => ModTarget::OscADetune,
        "OscALevel" => ModTarget::OscALevel,
        "OscBPos" => ModTarget::OscBPos,
        "OscBPitch" => ModTarget::OscBPitch,
        "OscBLevel" => ModTarget::OscBLevel,
        "SubLevel" => ModTarget::SubLevel,
        "NoiseLevel" => ModTarget::NoiseLevel,
        "FilterCutoff" => ModTarget::FilterCutoff,
        "FilterRes" => ModTarget::FilterRes,
        "FilterDrive" => ModTarget::FilterDrive,
        "ChorusMix" => ModTarget::ChorusMix,
        "DistDrive" => ModTarget::DistDrive,
        "Distance" => ModTarget::Distance,
        "Lfo1Rate" => ModTarget::Lfo1Rate,
        "Lfo2Rate" => ModTarget::Lfo2Rate,
        "Pan" => ModTarget::Pan,
        "OutGain" => ModTarget::OutGain,
        _ => ModTarget::None,
    }
}

#[cfg(all(test, feature = "ui"))]
mod vital_json_tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn curated_json_bank_loads_all_70_unique_presets_across_categories() {
        let bank = curated_json_presets();
        assert_eq!(bank.len(), 70);
        let mut names = HashSet::new();
        let mut cats = HashSet::new();
        for (name, cat, p) in bank {
            assert!(names.insert(*name), "duplicate name {name}");
            cats.insert(*cat);
            assert_eq!(p.preset_name, *name);
        }
        for req in [
            "Vital Bell",
            "Vital Brass",
            "Vital Bass",
            "Vital Lead",
            "Vital Pluck",
            "Vital Pad",
            "Vital Keys",
            "Vital Vocal",
            "Vital FX",
        ] {
            assert!(cats.contains(req), "missing {req}");
        }
    }
}
