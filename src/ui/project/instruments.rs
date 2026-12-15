//! Resolve legacy instrument identities before applying project or history presets.
use super::Snapshot;
use elevate::project::ProjectVstInstrument;
use std::path::PathBuf;
pub(in crate::ui) type PreparedVst = (
    elevate::musical::model::InstrumentId,
    crate::audio::piano::PreparedPiano,
    String,
    PathBuf,
    Option<String>,
);

impl Snapshot {
    pub fn prepare_vsts(
        &self,
        config: &crate::audio::device::AudioConfig,
    ) -> Result<Vec<PreparedVst>, String> {
        prepare_instruments(&self.vsts, config)
    }

    /// Prepares VST3 instruments in tolerant mode (for P2P): loads those present on
    /// this machine and preserves missing ones in `missing` so they are not lost from the project.
    pub fn prepare_vsts_tolerant(
        &self,
        previous: &[ProjectVstInstrument],
        config: &crate::audio::device::AudioConfig,
    ) -> (Vec<PreparedVst>, Vec<ProjectVstInstrument>, Vec<String>) {
        if self.vsts.is_empty() {
            return (Vec::new(), Vec::new(), Vec::new());
        }
        let mut catalog = None;
        let mut ready = Vec::new();
        let mut missing = Vec::new();
        let mut warnings = Vec::new();
        for state in &self.vsts {
            if previous.contains(state) {
                continue;
            }
            match prepare_instrument(state, config, &mut catalog) {
                Ok(prepared) => ready.push(prepared),
                Err(e) => {
                    warnings.push(format!("VST3 instrument {} bypassed ({e})", state.name));
                    missing.push(state.clone());
                }
            }
        }
        (ready, missing, warnings)
    }
}

pub(in crate::ui) fn prepare_instruments(
    states: &[ProjectVstInstrument],
    config: &crate::audio::device::AudioConfig,
) -> Result<Vec<PreparedVst>, String> {
    let mut catalog = None;
    states
        .iter()
        .map(|state| prepare_instrument(state, config, &mut catalog))
        .collect()
}

use elevate::catalog::plugins::InstalledInstrument;

fn resolve_instrument<'a>(
    state: &ProjectVstInstrument,
    candidates: &'a [InstalledInstrument],
    local: bool,
) -> Result<&'a InstalledInstrument, String> {
    let single = local && candidates.iter().filter(|c| c.instrument).count() == 1;
    let mut matches = candidates.iter().filter(|p| {
        p.instrument
            && if state.class_id.is_empty() {
                p.name == state.name || single
            } else {
                p.class_id.eq_ignore_ascii_case(&state.class_id)
            }
    });
    let found = matches
        .clone()
        .min_by_key(|p| p.bridged)
        .ok_or_else(|| format!("Cannot locate VST3 instrument {}", state.name))?;
    if found.class_id.is_empty()
        || matches.any(|p| !p.class_id.eq_ignore_ascii_case(&found.class_id))
    {
        return Err(format!(
            "Ambiguous VST3 instrument {}. Cannot safely restore the preset.",
            state.name
        ));
    }
    Ok(found)
}

fn prepare_instrument(
    state: &ProjectVstInstrument,
    config: &crate::audio::device::AudioConfig,
    catalog: &mut Option<Vec<InstalledInstrument>>,
) -> Result<PreparedVst, String> {
    use crate::audio::vst3::scan;
    let mut bundle = PathBuf::from(&state.bundle);
    let mut class = state.class_id.clone();
    if !bundle.exists() {
        let found = resolve_instrument(state, catalog.get_or_insert_with(scan::discover), false)?;
        bundle = found.bundle.clone();
        class = found.class_id.clone();
    } else if class.is_empty() {
        class = resolve_instrument(state, &scan::probe_bundle(&bundle)?, true)?
            .class_id
            .clone();
    }
    let (prepared, name) = crate::audio::piano::PreparedPiano::load_vst_preset(
        bundle.clone(),
        class.clone(),
        state.preset.clone(),
        config,
    )?;
    Ok((state.id, prepared, name, bundle, Some(class)))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn legacy_preset_requires_an_unambiguous_class() {
        let state = ProjectVstInstrument {
            id: elevate::musical::model::InstrumentId::fresh(),
            name: "Keys".into(),
            class_id: String::new(),
            bundle: "Keys.vst3".into(),
            preset: elevate::musical::fx::VstPreset::new(vec![1]).unwrap(),
        };
        let candidate = |name: &str, id: &str| InstalledInstrument {
            name: name.into(),
            bundle: state.bundle.clone().into(),
            class_id: id.into(),
            instrument: true,
            bridged: false,
        };
        let mut classes = vec![candidate("Organ", "A"), candidate("Keys", "B")];
        assert_eq!(
            resolve_instrument(&state, &classes, true).unwrap().class_id,
            "B"
        );
        classes.push(candidate("Keys", "C"));
        assert!(resolve_instrument(&state, &classes, true).is_err());
        assert!(resolve_instrument(&state, &classes[..1], false).is_err());
    }
}
