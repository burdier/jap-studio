//! Runtime state for Choppin and the SoundFont piano: banks, presets, voices, and mouse input.
//! Does not import GPUI. The view queries this object; audio lives in `audio/piano`.
mod loading;
mod persistence;
use super::piano_params::{self, Applies, Control, ParamId, PianoParams};
pub(crate) use crate::audio::piano::ChoppinPreset;
use crate::audio::piano::{
    PianoPlayer, PianoSettings, PresetEntry, SoundFontBank, discover_soundfonts,
    fluidsynth_available,
};
use elevate::devices::utility_slot::UtilitySlot;
use elevate::{
    catalog::{self, CatalogEntry},
    musical::{clip::MidiClip, keyboard::KeyboardLayout, model::InstrumentId},
};
use loading::{Loading, PendingPlayback};

const ENTRY_ID: &str = "instrument.piano";
/// Visible range: C3–B5. Computer keys play starting from C4 (or according to Z/X octave).
const FIRST_NOTE: u8 = 48;
const LAST_NOTE: u8 = 83;

/// Choppin physical model or a user-selected SoundFont bank.
pub(crate) struct Piano {
    id: InstrumentId,
    player: Option<PianoPlayer>,
    fx_rack: Option<std::sync::Arc<crate::audio::effects::Rack>>,
    held: super::HeldKeys,
    mouse: Option<u8>,
    layout: KeyboardLayout,
    params: PianoParams,
    // A player's foot belongs to this performance, never to the saved preset.
    live_pedals: [u8; 3],
    mics: [u8; 2],
    choppin: ChoppinPreset,
    banks: Vec<SoundFontBank>,
    bank_index: usize,
    presets: Vec<PresetEntry>,
    preset_index: usize,
    pan: f32,
    fx_gain: f32,
    loading: Loading,
    output_config: crate::audio::device::AudioConfig,
}

impl Piano {
    pub fn set_fx_rack(&mut self, rack: Option<std::sync::Arc<crate::audio::effects::Rack>>) {
        if let Some(player) = &self.player {
            player.set_fx_rack(rack.clone());
        }
        self.fx_rack = rack;
    }

    pub fn drain_spectrum(&self, analyzer: &mut crate::audio::analyzer::SpectrumAnalyzer) {
        if let Some(player) = &self.player {
            player.drain_spectrum(analyzer);
        }
    }

    pub fn set_spectrum_enabled(&self, enabled: bool) {
        if let Some(player) = &self.player {
            player.set_spectrum_enabled(enabled);
        }
    }

    pub fn new() -> Self {
        Self::new_with_id(InstrumentId(1))
    }

    pub fn new_with_id(id: InstrumentId) -> Self {
        Self::with_banks(id, vec![Self::choppin_bank()])
    }

    fn choppin_bank() -> SoundFontBank {
        SoundFontBank {
            name: catalog::CHOPPIN_NAME.into(),
            path: crate::audio::piano::COOPIANO.into(),
            credits: "Physical model by Peter Cooper · MIT".into(),
        }
    }

    fn with_banks(id: InstrumentId, banks: Vec<SoundFontBank>) -> Self {
        Self {
            id,
            player: None,
            fx_rack: None,
            held: Default::default(),
            mouse: None,
            layout: KeyboardLayout::new(FIRST_NOTE, LAST_NOTE),
            params: PianoParams::new(),
            live_pedals: [0; 3],
            mics: [64; 2],
            choppin: ChoppinPreset::default(),
            banks,
            bank_index: 0,
            presets: Vec::new(),
            preset_index: 0,
            pan: 0.0,
            fx_gain: 1.0,
            loading: Loading::default(),
            output_config: Default::default(),
        }
    }

    /// Stable identity of this instance.
    pub fn id(&self) -> InstrumentId {
        self.id
    }

    pub fn descriptor(&self) -> &'static CatalogEntry {
        catalog::find(if self.is_coopiano() {
            "instrument.coopiano"
        } else {
            ENTRY_ID
        })
        .expect("catalog must declare the selected piano")
    }

    pub fn is_coopiano(&self) -> bool {
        self.banks
            .get(self.bank_index)
            .is_some_and(|bank| bank.path == std::path::Path::new(crate::audio::piano::COOPIANO))
    }

    pub fn choppin_preset(&self) -> ChoppinPreset {
        self.choppin
    }

    pub fn set_choppin_preset(&mut self, preset: ChoppinPreset) -> bool {
        if !self.is_coopiano() || self.choppin == preset {
            return false;
        }
        self.stop();
        self.invalidate_resources();
        self.choppin = preset;
        true
    }

    fn settings(&self) -> PianoSettings {
        PianoSettings {
            maximum_polyphony: self.params.get(ParamId::Polyphony) as usize,
            reverb_and_chorus: self.params.get(ParamId::Effects) >= 0.5,
            choppin: self.choppin,
        }
    }

    pub fn virtual_mics(&self) -> [u8; 2] {
        self.mics
    }

    pub fn set_virtual_mics(&mut self, values: [u8; 2]) {
        if !self.is_coopiano() {
            return;
        }
        self.mics = values.map(|v| v.min(127));
        if let Some(player) = &self.player {
            self.send_mics(player);
        }
    }

    fn send_mics(&self, player: &PianoPlayer) {
        if self.is_coopiano() {
            player.midi(0xb0, 16, self.mics[0]);
            player.midi(0xb0, 17, self.mics[1]);
        }
    }

    pub fn set_coopiano(&mut self, enabled: bool) {
        if self.is_coopiano() == enabled {
            return;
        }
        self.stop();
        self.invalidate_resources();
        self.loading.rescan = false;
        self.mics = [64; 2];
        self.choppin = ChoppinPreset::default();
        self.banks.clear();
        self.bank_index = 0;
        self.presets.clear();
        self.preset_index = 0;
        if enabled {
            self.banks.push(Self::choppin_bank());
        }
    }

    pub fn active_name(&self) -> &str {
        self.banks
            .get(self.bank_index)
            .map(|bank| bank.name.as_str())
            .unwrap_or_else(|| self.descriptor().name)
    }

    pub fn active_credits(&self) -> &str {
        self.banks
            .get(self.bank_index)
            .map(|bank| bank.credits.as_str())
            .unwrap_or_else(|| self.descriptor().summary)
    }

    pub fn banks(&self) -> &[SoundFontBank] {
        &self.banks
    }

    pub fn bank_index(&self) -> usize {
        self.bank_index
    }

    pub fn presets(&self) -> &[PresetEntry] {
        &self.presets
    }

    pub fn preset_index(&self) -> usize {
        self.preset_index
    }

    pub fn select_bank(&mut self, index: usize) -> Result<(), String> {
        if index >= self.banks.len() {
            return Err("Bank out of range".into());
        }
        if self.bank_index != index {
            self.stop();
            self.invalidate_resources();
            self.bank_index = index;
            self.presets.clear();
            self.preset_index = 0;
        }
        self.request_resources();
        Ok(())
    }

    pub fn step_bank(&mut self, delta: isize) -> Result<(), String> {
        if self.banks.is_empty() {
            self.request_resources();
            return Err("Preparing the SoundFont bank list…".into());
        }
        let len = self.banks.len() as isize;
        let next = (self.bank_index as isize + delta).rem_euclid(len) as usize;
        self.select_bank(next)
    }

    pub fn select_preset(&mut self, index: usize) {
        if index >= self.presets.len() {
            return;
        }
        self.preset_index = index;
        self.all_notes_off();
        if let Some(player) = &self.player {
            send_preset(player, &self.presets[index]);
        }
    }

    pub fn step_preset(&mut self, delta: isize) {
        if self.presets.is_empty() {
            return;
        }
        let len = self.presets.len() as isize;
        let next = (self.preset_index as isize + delta).rem_euclid(len) as usize;
        self.select_preset(next);
    }

    pub fn layout(&self) -> &KeyboardLayout {
        &self.layout
    }

    pub fn held(&self, note: u8) -> bool {
        self.held.contains(&note)
    }

    /// Visual state of a note whose voice belongs to the shared transport.
    pub fn note_on_shared(&mut self, note: u8, velocity: u8) -> bool {
        note <= 127 && self.held.insert(note, velocity)
    }
    pub fn note_off_shared(&mut self, note: u8) -> bool {
        self.held.remove(&note)
    }

    /// Releases the standalone stream while keeping `held` so live notes can be handed off to Play without cutting them off.
    pub fn handoff_held_notes(&mut self) -> Vec<(u8, u8)> {
        if matches!(self.loading.pending, Some(PendingPlayback::Notes { .. })) {
            self.loading.pending = None;
        }
        if self.held.is_empty() {
            return Vec::new();
        }
        let notes = self.held.0.clone();
        self.player = None;
        notes
    }

    pub fn mouse_note(&self) -> Option<u8> {
        self.mouse
    }

    pub fn set_mouse_note(&mut self, note: Option<u8>) {
        self.mouse = note;
    }

    pub fn take_mouse_note(&mut self) -> Option<u8> {
        self.mouse.take()
    }

    pub fn param(&self, id: ParamId) -> f32 {
        self.params.get(id)
    }

    pub fn live_pedals(&self) -> [u8; 3] {
        self.live_pedals
    }

    pub fn playing_value(&self, id: ParamId) -> f32 {
        let stored = self.params.get(id);
        if let Some(index) = piano_params::PEDAL_IDS.iter().position(|&key| key == id) {
            return stored.max(f32::from(self.live_pedals[index]) / 127.);
        }
        stored
    }

    // Return the effective CC for the shared arrangement player as well.
    pub fn live_pedal(&mut self, cc: u8, value: u8) -> u8 {
        let Some(index) = elevate::musical::midi::PIANO_PEDALS
            .iter()
            .position(|&key| key == cc)
        else {
            return value;
        };
        self.live_pedals[index] = value.min(127);
        let depth = (127. * self.playing_value(piano_params::PEDAL_IDS[index])).round() as u8;
        if let Some(player) = &self.player {
            player.midi(0xb0, cc, depth);
        }
        depth
    }

    pub fn filter_settings(&self) -> elevate::devices::filter::FilterSettings {
        self.params.filter()
    }

    /// Applies a parameter. Returns `true` if the synthesizer must be reopened (happens on the
    /// next note-on and cuts off currently sounding notes).
    pub fn set_param(&mut self, id: ParamId, value: f32) -> bool {
        let changed = self.params.get(id) != value;
        let value = self.params.set(id, value);
        if changed && piano_params::spec_of(id).applies == Applies::Restart {
            self.invalidate_resources();
        }
        match piano_params::spec_of(id).applies {
            Applies::Live => {
                if let Some(player) = &self.player {
                    send(player, id, self.playing_value(id));
                    if matches!(
                        id,
                        ParamId::FilterEnabled
                            | ParamId::FilterMode
                            | ParamId::Cutoff
                            | ParamId::Resonance
                    ) {
                        player.set_filter(self.params.filter());
                    }
                }
                false
            }
            Applies::Restart if fluidsynth_available() => {
                if let Some(player) = &self.player {
                    match id {
                        ParamId::Polyphony => player.set_polyphony(value as usize),
                        ParamId::Effects => player.set_effects(value >= 0.5),
                        _ => {}
                    }
                }
                false
            }
            Applies::Restart if changed && self.player.is_some() => {
                self.stop();
                true
            }
            Applies::Restart => false,
        }
    }

    pub fn is_running(&self) -> bool {
        self.player.is_some()
    }

    pub fn sample_rate(&self) -> Option<u32> {
        self.player.as_ref().map(|player| player.sample_rate)
    }

    /// Owned data: the worker builds fresh voices without reading live state or opening CPAL.
    pub fn export_snapshot(&self) -> Result<crate::audio::piano::PianoSnapshot, String> {
        let banks = if self.banks.is_empty() {
            discover_soundfonts()
        } else {
            self.banks.clone()
        };
        let bank = banks
            .get(self.bank_index)
            .ok_or("No SoundFont available to export MIDI")?;
        let mut midi = Vec::new();
        if let Some(preset) = self.presets.get(self.preset_index) {
            midi.extend([(0xB0, 0x00, preset.bank), (0xC0, preset.patch, 0)]);
        }
        let mut master_volume = 0.7;
        for spec in piano_params::specs(self.is_coopiano()) {
            for control in piano_params::controls(spec.id, self.params.get(spec.id)) {
                match control {
                    Control::Midi(command, a, b) => midi.push((command, a, b)),
                    Control::MasterVolume(value) => master_volume = value,
                }
            }
        }
        if self.is_coopiano() {
            midi.extend([(0xb0, 16, self.mics[0]), (0xb0, 17, self.mics[1])]);
        }
        Ok(crate::audio::piano::PianoSnapshot {
            path: bank.path.clone(),
            midi,
            master_volume,
            filter: self.params.filter(),
            settings: self.settings(),
        })
    }

    /// Opens the device on the first note. Returns whether the request was accepted.
    fn ensure_started(&mut self, gain: f32, utility: UtilitySlot) -> Result<bool, String> {
        if self.player.is_some() {
            return Ok(true);
        }
        let Some(prepared) = self.loading.prepared.take() else {
            // A new performance gesture can retry a disconnected output.
            // Passive editor refreshes still leave a failed load alone.
            self.loading.error = None;
            self.request_resources();
            return Ok(false);
        };
        let player = prepared
            .start(gain, utility, self.pan, self.fx_gain)
            .map_err(|error| {
                self.loading.error = Some(error.clone());
                error
            })?;
        if let Some(preset) = self.presets.get(self.preset_index) {
            send_preset(&player, preset);
        }
        for spec in piano_params::specs(self.is_coopiano())
            .iter()
            .filter(|s| s.applies == Applies::Live)
        {
            send(&player, spec.id, self.playing_value(spec.id));
        }
        self.send_mics(&player);
        player.set_fx_rack(self.fx_rack.clone());
        player.set_filter(self.params.filter());
        self.player = Some(player);
        Ok(true)
    }

    pub fn note_on(
        &mut self,
        note: u8,
        velocity: u8,
        gain: f32,
        utility: UtilitySlot,
    ) -> Result<bool, String> {
        if note > 127 || self.held.contains(&note) {
            return Ok(false);
        }
        if !self.ensure_started(gain, utility.clone())? {
            let pending = self
                .loading
                .pending
                .get_or_insert_with(|| PendingPlayback::Notes {
                    notes: Default::default(),
                    gain,
                    utility,
                });
            if let PendingPlayback::Notes { notes, .. } = pending {
                notes.insert(note, velocity);
            }
        }
        if let Some(player) = &self.player {
            player.note_on(note, velocity);
        }
        self.held.insert(note, velocity);
        Ok(true)
    }

    pub fn play_clip(
        &mut self,
        clip: &MidiClip,
        edit_beat: f64,
        bpm: f64,
        gain: f32,
        utility: UtilitySlot,
    ) -> Result<(), String> {
        self.all_notes_off();
        if !self.ensure_started(gain, utility.clone())? {
            self.loading.pending = Some(PendingPlayback::Clip {
                clip: clip.clone(),
                beat: edit_beat,
                bpm,
                gain,
                utility,
            });
            return Ok(());
        }
        let offset_beats = (edit_beat - clip.start_beat).max(0.0);
        if let Some(player) = &self.player {
            player.set_channel(clip.channel.saturating_sub(1).min(15));
            if let Some(preset) = self.presets.get(self.preset_index) {
                send_preset(player, preset);
            }
            for spec in piano_params::specs(self.is_coopiano()) {
                send(player, spec.id, self.playing_value(spec.id));
            }
            self.send_mics(player);
            player.play_pattern(
                &clip.playback_pattern(),
                offset_beats,
                bpm,
                clip.props.looped,
            )?;
        }
        Ok(())
    }

    pub fn stop_clip(&mut self) {
        if matches!(self.loading.pending, Some(PendingPlayback::Clip { .. })) {
            self.loading.pending = None;
        }
        if let Some(player) = &self.player {
            player.stop_pattern();
        }
    }

    pub fn clip_playing(&self) -> bool {
        matches!(self.loading.pending, Some(PendingPlayback::Clip { .. }))
            || self.player.as_ref().is_some_and(PianoPlayer::plan_playing)
    }

    pub fn clip_finished(&self) -> bool {
        self.player.as_ref().is_some_and(PianoPlayer::plan_finished)
    }

    pub fn clip_beat(&self, clip_start_beat: f64, bpm: f64) -> Option<f64> {
        if let Some(PendingPlayback::Clip { beat, .. }) = self.loading.pending {
            return Some(beat);
        }
        let player = self.player.as_ref()?;
        if !player.plan_playing() {
            return None;
        }
        let seconds = player.plan_frame() as f64 / f64::from(player.sample_rate);
        Some(clip_start_beat + seconds * (bpm / 60.0))
    }

    pub fn note_off(&mut self, note: u8) -> bool {
        if !self.held.remove(&note) {
            return false;
        }
        if let Some(PendingPlayback::Notes { notes, .. }) = &mut self.loading.pending {
            notes.remove(&note);
            if notes.is_empty() {
                self.loading.pending = None;
            }
        }
        if let Some(player) = &self.player {
            player.note_off(note);
        }
        true
    }

    pub fn all_notes_off(&mut self) -> bool {
        if matches!(self.loading.pending, Some(PendingPlayback::Notes { .. })) {
            self.loading.pending = None;
        }
        self.mouse = None;
        let changed = !self.held.is_empty() || self.live_pedals != [0; 3];
        self.live_pedals = [0; 3];
        if let Some(player) = &self.player
            && (changed || self.is_coopiano())
        {
            // A key-up can leave strings ringing under a depressed damper.
            player.all_notes_off();
            if self.is_coopiano() {
                for id in piano_params::PEDAL_IDS {
                    send(player, id, self.params.get(id));
                }
            }
        }
        self.held.clear();
        changed
    }

    pub fn stop(&mut self) {
        self.loading.pending = None;
        self.all_notes_off();
        self.player = None;
        self.held.clear();
        self.mouse = None;
    }

    pub fn set_fx_gain(&mut self, gain: f32) {
        self.fx_gain = gain;
        if let Some(player) = &self.player {
            player.set_fx_gain(gain);
        }
    }
    pub fn set_gain(&mut self, gain: f32) {
        if let Some(
            PendingPlayback::Notes { gain: pending, .. }
            | PendingPlayback::Clip { gain: pending, .. },
        ) = &mut self.loading.pending
        {
            *pending = gain;
        }
        if let Some(player) = &self.player {
            player.set_gain(gain);
        }
    }

    pub fn set_pan(&mut self, pan: f32) {
        self.pan = pan.clamp(-1.0, 1.0);
        if let Some(player) = &self.player {
            player.set_pan(self.pan);
        }
    }

    pub fn failed(&self) -> bool {
        self.player.as_ref().is_some_and(PianoPlayer::failed)
    }
}

#[cfg(test)]
mod instance_tests {
    use super::*;

    #[test]
    fn physical_pedals_follow_the_performance_without_rewriting_the_project() {
        let mut p = Piano::new();
        p.set_param(ParamId::Sustain, 32. / 127.);
        let before = p.project_state();
        assert_eq!(p.live_pedal(64, 79), 79);
        assert_eq!(p.live_pedal(66, 127), 127);
        assert_eq!(p.live_pedal(67, 45), 45);
        assert_eq!(p.project_state(), before);
        assert_eq!(p.live_pedal(64, 0), 32);
        assert!(p.all_notes_off());
        assert_eq!(p.live_pedals(), [0; 3]);
        assert_eq!(p.project_state(), before);
    }

    #[test]
    fn two_pianos_keep_distinct_ids_and_parameter_state() {
        let mut first = Piano::new_with_id(InstrumentId(1));
        let second = Piano::new_with_id(InstrumentId(1000));
        first.set_param(ParamId::Cutoff, 800.0);
        assert_ne!(first.id(), second.id());
        assert_ne!(first.param(ParamId::Cutoff), second.param(ParamId::Cutoff));
    }
}

fn send_preset(player: &PianoPlayer, preset: &PresetEntry) {
    player.midi(0xB0, 0x00, preset.bank);
    player.midi(0xC0, preset.patch, 0);
}

fn send(player: &PianoPlayer, id: ParamId, value: f32) {
    for control in piano_params::controls(id, value) {
        match control {
            Control::Midi(command, data1, data2) => player.midi(command, data1, data2),
            Control::MasterVolume(volume) => player.set_master_volume(volume),
        }
    }
}
