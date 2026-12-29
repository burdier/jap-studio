//! State capture and restoration without opening an audio device.
use super::*;
use elevate::project::ProjectPiano;
use piano_params::BASE_PARAMS;

// The two extra pedals follow the microphone coordinates on disk. Never
// interpret a legacy mic position as pedal pressure or change SoundFont files.
fn parameters(
    state: &ProjectPiano,
) -> impl Iterator<Item = (&'static piano_params::ParamSpec, f32)> + '_ {
    let pedals = state.parameters.get(BASE_PARAMS + 2..).unwrap_or_default();
    piano_params::specs(state.source == crate::audio::piano::COOPIANO)
        .iter()
        .zip(
            state
                .parameters
                .iter()
                .take(BASE_PARAMS)
                .copied()
                .chain((0..2).map(|idx| pedals.get(idx).copied().unwrap_or(0.))),
        )
}

// Keep the original SoundFont layout. Legacy models open at factory position.
fn read_mics(state: &ProjectPiano) -> Result<[u8; 2], String> {
    match state.parameters.get(BASE_PARAMS..) {
        Some([]) => Ok([64; 2]),
        Some([x, y]) | Some([x, y, _, _])
            if state.source == crate::audio::piano::COOPIANO
                && [x, y]
                    .iter()
                    .all(|&&v| (0.0..=127.0).contains(&v) && v.fract() == 0.) =>
        {
            Ok([*x as u8, *y as u8])
        }
        _ => Err("Incompatible piano parameter version or microphone position".into()),
    }
}

impl Piano {
    pub fn project_state(&self) -> ProjectPiano {
        ProjectPiano {
            id: self.id,
            source: self
                .banks
                .get(self.bank_index)
                .map(|b| b.path.to_string_lossy().into_owned())
                .unwrap_or_default(),
            preset: if self.is_coopiano() {
                self.choppin as u32
            } else {
                self.preset_index as u32
            },
            parameters: piano_params::SPECS[..BASE_PARAMS]
                .iter()
                .map(|s| self.params.get(s.id))
                .chain(
                    self.is_coopiano()
                        .then_some(self.mics.map(f32::from))
                        .into_iter()
                        .flatten(),
                )
                .chain(
                    piano_params::SPECS[BASE_PARAMS..]
                        .iter()
                        .filter(|_| {
                            self.is_coopiano()
                                && (self.params.get(ParamId::Sostenuto) > 0.
                                    || self.params.get(ParamId::SoftPedal) > 0.)
                        })
                        .map(|s| self.params.get(s.id)),
                )
                .collect(),
        }
    }

    pub fn restore_project(state: &ProjectPiano) -> Result<Self, String> {
        let mics = read_mics(state)?;
        // Empty sources in older sessions select the default SoundFont.
        let mut piano = Self::with_banks(state.id, Vec::new());
        for (spec, value) in parameters(state) {
            if !value.is_finite() || value < spec.min || value > spec.max {
                return Err(format!("Invalid piano parameter: {}", spec.label));
            }
            piano.params.set(spec.id, value);
        }
        if state.source == crate::audio::piano::COOPIANO {
            piano.set_coopiano(true);
            piano.choppin = ChoppinPreset::from_project(state.preset)?;
            piano.set_virtual_mics(mics);
        } else if !state.source.is_empty() {
            let path = crate::audio::piano::resolve_soundfont_path(&state.source)
                .ok_or_else(|| format!("Missing SoundFont: {}", state.source))?;
            let canonical = std::fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
            let mut banks = discover_soundfonts();
            if let Some(idx) = banks.iter().position(|b| {
                std::fs::canonicalize(&b.path).unwrap_or_else(|_| b.path.clone()) == canonical
            }) {
                piano.banks = banks;
                piano.bank_index = idx;
            } else {
                banks.insert(
                    0,
                    SoundFontBank {
                        name: path
                            .file_stem()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .into_owned(),
                        path,
                        credits: String::new(),
                    },
                );
                piano.banks = banks;
                piano.bank_index = 0;
            }
        }
        if !piano.is_coopiano() {
            piano.preset_index = state.preset as usize;
        }
        InstrumentId::reserve_restored(state.id)?;
        Ok(piano)
    }

    /// Applies parameters and bank/preset onto a live instance for Undo/Redo without rebuilding it if the bank did not change.
    pub fn apply_project_state(&mut self, state: &ProjectPiano) {
        let model = state.source == crate::audio::piano::COOPIANO;
        if self.is_coopiano() != model {
            self.set_coopiano(model);
            if !model {
                self.banks = discover_soundfonts();
            }
        }
        if let Ok(mics) = read_mics(state) {
            if model {
                self.set_virtual_mics(mics);
            }
            for (spec, value) in parameters(state) {
                if value.is_finite() && value >= spec.min && value <= spec.max {
                    self.set_param(spec.id, value);
                }
            }
        }
        if model {
            if let Ok(preset) = ChoppinPreset::from_project(state.preset)
                && self.set_choppin_preset(preset)
            {
                self.request_resources();
            }
            return;
        }
        if !state.source.is_empty() {
            let current = self
                .banks
                .get(self.bank_index)
                .map(|b| b.path.to_string_lossy().into_owned())
                .unwrap_or_default();
            if current != state.source
                && let Some(idx) = self
                    .banks
                    .iter()
                    .position(|b| b.path.to_string_lossy() == state.source)
            {
                let _ = self.select_bank(idx);
            }
        }
        let target_preset = state.preset as usize;
        if target_preset < self.presets.len() {
            if self.preset_index != target_preset {
                self.select_preset(target_preset);
            }
        } else {
            self.preset_index = target_preset;
        }
    }
}
