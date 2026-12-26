//! Explicit list of primitives allowed in descriptors; does not load plugins.
use super::*;
use crate::primitives::lab440::Module;
use crate::{
    PrimitiveInfo,
    primitives::{
        amplitude::Volume, compressor::Compressor, disperser::Disperser, echo::Echo,
        erosion::Erosion, filter::Filter, granular::Granular, limiter::Limiter,
        modulation::ModulationFx, multiband_filter::MultibandFilter, ott::Ott, reverb::Reverb,
        saturator::Saturator, shaper::Shaper, transient_shaper::TransientShaper,
        utility_pro::UtilityPro,
    },
};
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NativeKind {
    Lab440(Module),
    LabDrive,
    Volume,
    Filter,
    Compressor,
    Limiter,
    Echo,
    Reverb,
    TransientShaper,
    Saturator,
    Shaper,
    Disperser,
    Modulation,
    MultibandFilter,
    Erosion,
    Granular,
    Ott,
    UtilityPro,
}
#[derive(Debug, Clone)]
pub struct AudioNode {
    pub id: String,
    pub kind: NativeKind,
    pub values: Vec<f32>,
}
impl AudioNode {
    pub fn info(&self) -> &'static PrimitiveInfo {
        match self.kind {
            NativeKind::Lab440(m) => m.info(),
            NativeKind::LabDrive => crate::primitives::lab_drive::LabDrive::INFO,
            NativeKind::Volume => Volume::INFO,
            NativeKind::Filter => Filter::INFO,
            NativeKind::Compressor => Compressor::INFO,
            NativeKind::Limiter => Limiter::INFO,
            NativeKind::Echo => Echo::INFO,
            NativeKind::Reverb => Reverb::INFO,
            NativeKind::TransientShaper => TransientShaper::INFO,
            NativeKind::Saturator => Saturator::INFO,
            NativeKind::Shaper => Shaper::INFO,
            NativeKind::Disperser => Disperser::INFO,
            NativeKind::Modulation => ModulationFx::INFO,
            NativeKind::MultibandFilter => MultibandFilter::INFO,
            NativeKind::Granular => Granular::INFO,
            NativeKind::Erosion => Erosion::INFO,
            NativeKind::Ott => Ott::INFO,
            NativeKind::UtilityPro => UtilityPro::INFO,
        }
    }
}
pub(super) fn parse_node(
    row: &Table,
    id: String,
    version: i64,
    path: &str,
) -> Result<AudioNode, String> {
    let kind = match string(row, "primitive")?.as_str() {
        "elevate.lab440.auto_filter" if version == 2 => NativeKind::Lab440(Module::Auto),
        "elevate.lab440.bjt" if version == 2 => NativeKind::Lab440(Module::Ladder),
        "elevate.lab440.follower" if version == 2 => NativeKind::Lab440(Module::Follower),
        "elevate.lab440.rc_env" if version == 2 => NativeKind::Lab440(Module::Envelope),
        "elevate.lab440.slew" if version == 2 => NativeKind::Lab440(Module::Slew),
        "elevate.lab440.multidrive" if version == 2 => NativeKind::LabDrive,
        "elevate.lab440.drive" if version == 2 => NativeKind::Lab440(Module::Drive),
        "elevate.lab440.ensemble" if version == 2 => NativeKind::Lab440(Module::Ensemble),
        "elevate.lab440.cap_osc" if version == 2 => NativeKind::Lab440(Module::Osc),
        "elevate.amplitude.volume" => NativeKind::Volume,
        "elevate.filter.svf" if version == 2 => NativeKind::Filter,
        "elevate.dynamics.compressor" if version == 2 => NativeKind::Compressor,
        "elevate.dynamics.limiter" if version == 2 => NativeKind::Limiter,
        "elevate.time.echo" if version == 2 => NativeKind::Echo,
        "elevate.space.reverb" if version == 2 => NativeKind::Reverb,
        "elevate.dynamics.transient_shaper" if version == 2 => NativeKind::TransientShaper,
        "elevate.saturation.saturator" if version == 2 => NativeKind::Saturator,
        "elevate.dynamics.shaper" if version == 2 => NativeKind::Shaper,
        "elevate.phase.disperser" if version == 2 => NativeKind::Disperser,
        "elevate.modulation.chorus" if version == 2 => NativeKind::Modulation,
        "elevate.filter.multiband" if version == 2 => NativeKind::MultibandFilter,
        "elevate.time.granular" if version == 2 => NativeKind::Granular,
        "elevate.texture.erosion" if version == 2 => NativeKind::Erosion,
        "elevate.dynamics.ott" if version == 2 => NativeKind::Ott,
        "elevate.spatial.utility_pro" if version == 2 => NativeKind::UtilityPro,
        _ => {
            return Err(format!(
                "{path}.primitive: unknown primitive or incompatible version"
            ));
        }
    };
    let mut node = AudioNode {
        id,
        kind,
        values: Vec::new(),
    };
    let params = table(row, "parameters")?;
    fields(
        &params,
        &node
            .info()
            .parameters
            .iter()
            .map(|p| p.key)
            .collect::<Vec<_>>(),
        path,
    )?;
    for spec in node.info().parameters {
        // Parameters introduced after the original descriptor schema.
        let optional = matches!(
            (kind, spec.key),
            (NativeKind::Filter, "gain")
                | (NativeKind::Reverb, "early")
                | (NativeKind::Limiter, "true_peak")
                | (NativeKind::Ott, "output")
        );
        let raw = if optional && matches!(params.raw_get::<Value>(spec.key), Ok(Value::Nil)) {
            f64::from(spec.default)
        } else {
            number(&params, spec.key)?
        };
        let value = raw as f32;
        if value < spec.min || value > spec.max {
            return Err(format!("{path}.{}: out of range", spec.key));
        }
        spec.validate(value).map_err(|e| format!("{path}: {e}"))?;
        if kind == NativeKind::Filter {
            Filter::validate(spec.id, value).map_err(|e| format!("{path}: {e}"))?;
        }
        if kind == NativeKind::MultibandFilter {
            MultibandFilter::validate(spec.id, value).map_err(|e| format!("{path}: {e}"))?;
        }
        node.values.push(value);
    }
    Ok(node)
}
pub(super) fn choices(row: &Table, kind: &str, version: i64) -> Result<Vec<String>, String> {
    if kind == "number" && matches!(row.raw_get::<Value>("choices"), Ok(Value::Nil)) {
        return Ok(Vec::new());
    }
    if kind != "choice" || version != 2 {
        return Err("kind requires number or choice (v2)".into());
    }
    let t = table(row, "choices")?;
    let n = t.raw_len();
    if !(2..=16).contains(&n) {
        return Err("choices requires 2..16 labels".into());
    }
    let mut result = Vec::new();
    let mut count = 0;
    for pair in t.clone().pairs::<Value, Value>() {
        let (key, _) = pair.map_err(|e| e.to_string())?;
        if !matches!(key, Value::Integer(i) if i >= 1 && i as usize <= n) {
            return Err("sparse choices".into());
        }
        count += 1;
    }
    if count != n {
        return Err("sparse choices".into());
    }
    for i in 1..=n {
        let value = match t.raw_get::<Value>(i).map_err(|e| e.to_string())? {
            Value::String(s) => s.to_str().map_err(|e| e.to_string())?.to_string(),
            _ => return Err("choices requires string labels".into()),
        };
        if value.trim().is_empty() || value.len() > 64 || value.contains(['\0', '\r', '\n']) {
            return Err("Invalid choice label".into());
        }
        result.push(value);
    }
    Ok(result)
}
