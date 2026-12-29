//! Sampler runtime state; reuses the shared instrument player and scheduler.
pub(crate) use crate::audio::sampler::SampleAsset;
use crate::audio::{
    piano::PianoPlayer,
    sampler::{SamplerSnapshot, SfizzEngine},
};
use elevate::{
    devices::{sampler::SamplerParams, utility_slot::UtilitySlot},
    musical::{clip::MidiClip, midi::MidiMessage, model::InstrumentId},
};
use std::sync::Arc;

pub(crate) const SAMPLER_ID: InstrumentId = InstrumentId(2);
// The first hardware message may arrive before a standalone audio stream exists.
// These are live gestures, never sample parameters or part of the saved patch.
#[derive(Default, Clone, Copy)]
struct LiveControls {
    pedal: bool,
    bend: i16,
}
impl LiveControls {
    fn active(self) -> impl Iterator<Item = MidiMessage> {
        [
            self.pedal
                .then_some(MidiMessage::ControlChange { cc: 64, value: 127 }),
            (self.bend != 0).then_some(MidiMessage::PitchBend { bend: self.bend }),
        ]
        .into_iter()
        .flatten()
    }
    fn send(player: &PianoPlayer, message: MidiMessage) {
        match message {
            MidiMessage::ControlChange { cc, value } => player.midi(0xb0, cc, value),
            MidiMessage::PitchBend { bend } => {
                let value = (i32::from(bend) + 8192).clamp(0, 16383) as u16;
                player.midi(0xe0, (value & 127) as u8, (value >> 7) as u8);
            }
            _ => {}
        }
    }
    fn restore(self, player: &PianoPlayer) {
        for message in self.active() {
            Self::send(player, message);
        }
    }
}

pub(crate) struct Sampler {
    pub params: SamplerParams,
    pub asset: Option<Arc<SampleAsset>>,
    player: Option<PianoPlayer>,
    fx_rack: Option<std::sync::Arc<crate::audio::effects::Rack>>,
    output_config: crate::audio::device::AudioConfig,
    prepared: Option<SfizzEngine>,
    held: super::HeldKeys,
    last_attack: Option<u8>,
    // A released Trigger can still be ringing in the audition stream after Play.
    standalone_tail: bool,
    live_hits: Arc<std::sync::atomic::AtomicU64>,
    controls: LiveControls,
    pub mouse: Option<u8>,
}
impl Default for Sampler {
    fn default() -> Self {
        Self {
            params: SamplerParams::default(),
            asset: None,
            player: None,
            fx_rack: None,
            output_config: Default::default(),
            prepared: None,
            held: Default::default(),
            last_attack: None,
            standalone_tail: false,
            live_hits: Default::default(),
            controls: Default::default(),
            mouse: None,
        }
    }
}
impl Sampler {
    pub fn set_fx_rack(&mut self, rack: Option<std::sync::Arc<crate::audio::effects::Rack>>) {
        if let Some(player) = &self.player {
            player.set_fx_rack(rack.clone());
        }
        self.fx_rack = rack;
    }

    pub fn configure_audio(&mut self, config: crate::audio::device::AudioConfig) {
        self.stop();
        self.output_config = config;
    }

    pub fn prepare(asset: Arc<SampleAsset>, params: SamplerParams) -> Result<SfizzEngine, String> {
        SfizzEngine::prepare(
            SamplerSnapshot {
                live_hits: None,
                asset,
                params,
            },
            48000,
        )
    }
    pub fn update_live(&mut self) {
        if let Some(engine) = &mut self.prepared {
            engine.parameters(&self.params);
        }
        if let Some(player) = &self.player {
            for id in 0..elevate::devices::sampler::PARAMS.len() {
                if let Some((cc, v)) = elevate::devices::sampler::live_control(&self.params, id) {
                    player.sampler_control(cc, v);
                }
            }
        }
    }
    pub fn update_live_param(&mut self, id: usize) {
        if let Some(engine) = &mut self.prepared {
            engine.parameters(&self.params);
        }
        if let Some(player) = &self.player
            && let Some((cc, v)) = elevate::devices::sampler::live_control(&self.params, id)
        {
            player.sampler_control(cc, v);
        }
    }
    pub fn snapshot(&self) -> Result<SamplerSnapshot, String> {
        Ok(SamplerSnapshot {
            live_hits: Some(self.live_hits.clone()),
            asset: self.asset.clone().ok_or("Load a sample in Hay Sampler")?,
            params: self.params.clone(),
        })
    }
    pub fn install(&mut self, asset: Arc<SampleAsset>, mut engine: SfizzEngine) {
        engine.attach_live_hits(self.live_hits.clone());
        // A mode edit on the same sample keeps the existing preview stream
        // warm. Rapid edits with a swap still pending use the cold path.
        if self.params.chop.is_some()
            && self.player.is_some()
            && self
                .asset
                .as_ref()
                .is_some_and(|old| Arc::ptr_eq(old, &asset))
        {
            self.stop_clip();
            self.release_keys();
            if let Some(player) = self.player.as_mut() {
                engine.parameters(&self.params);
                match player.replace_sampler(engine) {
                    Ok(()) => {
                        self.controls.restore(player);
                        return;
                    }
                    Err(next) => engine = next,
                }
            }
        }
        let controls = self.controls;
        self.stop();
        self.controls = controls;
        self.asset = Some(asset);
        self.prepared = Some(engine);
        self.update_live();
    }
    pub fn ready(&self) -> bool {
        self.prepared.is_some() || self.player.is_some()
    }
    pub fn name(&self) -> &str {
        self.asset.as_ref().map_or(
            if self.params.chop.is_some() {
                "Hay Chop"
            } else {
                "Hay Sampler"
            },
            |a| a.file.name.as_str(),
        )
    }
    pub fn held(&self, note: u8) -> bool {
        self.held.contains(&note)
    }
    pub fn replaces_tail(&self, note: u8) -> bool {
        self.params.choke && self.params.maps_note(note)
    }
    pub fn has_standalone_tail(&self) -> bool {
        self.standalone_tail && self.params.choke
    }
    fn stop_standalone(&mut self) {
        self.standalone_tail = false;
        self.stop_clip();
        if let Some(player) = &self.player {
            player.all_notes_off();
            self.controls.restore(player);
        }
    }
    pub fn replace_standalone_tail(&mut self, note: u8) {
        if self.has_standalone_tail() && self.params.maps_note(note) {
            self.stop_standalone();
        }
    }
    pub fn note_on_shared(&mut self, note: u8, velocity: u8) -> bool {
        if self.params.retriggers_held_key() {
            // Keep held keys for MIDI ownership, with the latest attack last.
            self.held.remove(&note);
        }
        if !self.held.insert(note, velocity) {
            return false;
        }
        // Unmapped keys are still recordable, but cannot choke a sounding pad.
        if self.params.maps_note(note) {
            self.last_attack = Some(note);
        }
        true
    }
    pub fn note_off_shared(&mut self, note: u8) -> bool {
        self.held.remove(&note)
    }

    /// Transfer controllers before attacks. A choked voice is already dead,
    /// even if the performer still holds that earlier physical key.
    pub fn handoff_live_midi(&mut self) -> impl Iterator<Item = MidiMessage> + '_ {
        let mono = self.params.choke;
        let last = self.last_attack;
        // Trigger already fired. Play or a graph rebuild must never strike it again.
        let trigger = self.params.chop.is_some()
            && self.params.mode == elevate::devices::sampler::PlayMode::OneShot;
        let transferring = !trigger
            && if mono {
                last.is_some_and(|key| self.held(key))
            } else {
                !self.held.is_empty()
            };
        if transferring {
            self.stop_standalone();
        }
        self.controls
            .active()
            .chain(self.held.0.iter().filter_map(move |&(note, velocity)| {
                (!trigger && (!mono || Some(note) == last))
                    .then_some(MidiMessage::NoteOn { note, velocity })
            }))
    }
    pub fn start(
        &mut self,
        gain: f32,
        utility: UtilitySlot,
        pan: f32,
        fx: f32,
    ) -> Result<(), String> {
        if self.player.is_none() {
            let engine = self
                .prepared
                .take()
                .ok_or("Sampler is preparing; wait for loading to finish")?;
            self.player = Some(PianoPlayer::start_sampler(
                engine,
                gain,
                utility,
                pan,
                fx,
                &self.output_config,
            )?);
            self.update_live();
            if let Some(player) = &self.player {
                self.controls.restore(player);
            }
        }
        if let Some(player) = &self.player {
            player.set_fx_rack(self.fx_rack.clone());
        }
        self.mix(gain, pan, fx);
        Ok(())
    }
    pub fn note_on(&mut self, note: u8, velocity: u8) {
        if self.player.is_some()
            && self.note_on_shared(note, velocity)
            && let Some(player) = &self.player
        {
            self.standalone_tail |= self.replaces_tail(note);
            player.note_on(note, velocity);
        }
    }
    pub fn note_off(&mut self, note: u8) {
        self.held.remove(&note);
        if let Some(player) = &self.player {
            player.note_off(note);
        }
    }
    pub fn all_off(&mut self) {
        self.controls = LiveControls::default();
        self.release_keys();
    }
    fn release_keys(&mut self) {
        self.held.clear();
        self.last_attack = None;
        self.standalone_tail = false;
        self.mouse = None;
        if let Some(player) = &self.player {
            player.all_notes_off();
        }
    }
    pub fn controller(&mut self, message: MidiMessage, shared: bool) {
        match message {
            MidiMessage::ControlChange { cc: 64, value } => self.controls.pedal = value >= 64,
            MidiMessage::PitchBend { bend } => self.controls.bend = bend,
            _ if shared => return,
            _ => {}
        }
        // A standalone tail may still be sustained when Play takes over.
        // Keep it in sync so that pedal-up also releases that old voice.
        if let Some(player) = &self.player {
            LiveControls::send(player, message);
        }
    }
    pub fn play_clip(&mut self, clip: &MidiClip, beat: f64, bpm: f64) -> Result<(), String> {
        self.release_keys();
        let player = self.player.as_ref().ok_or("Sampler not prepared")?;
        player.set_channel(clip.channel.saturating_sub(1).min(15));
        player.play_pattern(
            &clip.playback_pattern(),
            (beat - clip.start_beat).max(0.),
            bpm,
            clip.props.looped,
        )?;
        self.controls.restore(player);
        Ok(())
    }
    pub fn clip_playing(&self) -> bool {
        self.player.as_ref().is_some_and(PianoPlayer::plan_playing)
    }
    pub fn clip_finished(&self) -> bool {
        self.player.as_ref().is_some_and(PianoPlayer::plan_finished)
    }
    pub fn beat(&self, start: f64, bpm: f64) -> Option<f64> {
        self.player
            .as_ref()
            .filter(|p| p.plan_playing())
            .map(|p| start + p.plan_frame() as f64 / p.sample_rate as f64 * bpm / 60.)
    }
    pub fn stop_clip(&mut self) {
        if let Some(player) = &self.player {
            player.stop_pattern();
        }
    }
    pub fn failed(&self) -> bool {
        self.player.as_ref().is_some_and(PianoPlayer::failed)
    }
    /// Stop the pattern and release physical keys without choking an audition
    /// that is already decaying. Panic and instrument removal still use silence.
    pub fn release_performance(&mut self) {
        if self.params.chop.is_none()
            || self.params.mode != elevate::devices::sampler::PlayMode::OneShot
        {
            self.silence();
            return;
        }
        self.stop_clip();
        if let Some(player) = &self.player {
            for &(key, _) in &self.held.0 {
                player.note_off(key);
            }
            player.midi(0xb0, 64, 0);
            player.midi(0xe0, 0, 64);
        }
        self.held.clear();
        self.last_attack = None;
        self.controls = LiveControls::default();
        self.mouse = None;
    }
    /// Musical stop keeps the engine prepared for the next note-on.
    pub fn silence(&mut self) {
        self.stop_clip();
        self.all_off();
    }
    pub fn stop(&mut self) {
        self.silence();
        self.player = None;
        self.prepared = None;
    }
    pub fn mix(&self, gain: f32, pan: f32, fx: f32) {
        if let Some(p) = &self.player {
            p.set_gain(gain);
            p.set_pan(pan);
            p.set_fx_gain(fx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use MidiMessage::{ControlChange, NoteOn, PitchBend};

    #[test]
    fn released_trigger_keeps_playing_until_a_mapped_mono_attack_takes_over() {
        use elevate::devices::sampler::chop::{Page, Playback};
        let mut sampler = Sampler {
            params: SamplerParams::new_chop(),
            ..Default::default()
        };
        let key = sampler.params.slices().unwrap().first_key;
        assert!(sampler.note_on_shared(key, 108));
        sampler.standalone_tail = true;
        sampler.note_off(key);
        assert_eq!(sampler.handoff_live_midi().count(), 0);
        sampler.replace_standalone_tail(127);
        assert!(sampler.has_standalone_tail());
        sampler.replace_standalone_tail(key + 1);
        assert!(!sampler.has_standalone_tail());
        for (page, playback, mono) in [
            (Page::Classic, Playback::Mono, false),
            (Page::Shot, Playback::Poly, true),
            (Page::Slice, Playback::Poly, false),
            (Page::Slice, Playback::Thru, true),
        ] {
            let chop = sampler.params.chop.as_mut().unwrap();
            chop.select_page(page);
            chop.playback = playback;
            sampler.params.sync_chop();
            assert_eq!(sampler.replaces_tail(key), mono);
        }
    }

    #[test]
    fn pedal_and_bend_before_first_key_survive_transfer_and_reset_on_panic() {
        let mut sampler = Sampler::default();
        let pedal = ControlChange { cc: 64, value: 127 };
        let bend = PitchBend { bend: -2187 };
        sampler.controller(pedal, false);
        sampler.controller(bend, false);
        assert_eq!(
            sampler.handoff_live_midi().collect::<Vec<_>>(),
            [pedal, bend]
        );
        assert!(sampler.note_on_shared(62, 97));
        assert!(sampler.note_on_shared(65, 54));
        assert_eq!(
            sampler.handoff_live_midi().collect::<Vec<_>>(),
            [
                pedal,
                bend,
                NoteOn {
                    note: 62,
                    velocity: 97
                },
                NoteOn {
                    note: 65,
                    velocity: 54
                }
            ]
        );
        sampler.controller(ControlChange { cc: 64, value: 0 }, true);
        sampler.controller(PitchBend { bend: 0 }, true);
        assert_eq!(sampler.handoff_live_midi().count(), 2);
        sampler.controller(pedal, true);
        sampler.controller(bend, true);
        sampler.all_off();
        assert_eq!(sampler.handoff_live_midi().count(), 0);
    }

    #[test]
    fn unmapped_slice_keys_do_not_displace_the_last_playable_pad() {
        let mut sampler = Sampler {
            params: SamplerParams::new_chop(),
            ..Default::default()
        };
        let key = sampler.params.slices().unwrap().first_key;
        sampler.params.chop.as_mut().unwrap().gate = true;
        sampler.params.sync_chop();
        assert!(sampler.note_on_shared(key, 99));
        assert!(sampler.note_on_shared(127, 12));
        assert_eq!(
            sampler.handoff_live_midi().collect::<Vec<_>>(),
            [NoteOn {
                note: key,
                velocity: 99
            }]
        );
    }

    #[test]
    fn play_never_restarts_a_trigger_even_while_the_key_is_held() {
        use elevate::devices::sampler::chop::{Page, Playback};
        let mut sampler = Sampler {
            params: SamplerParams::new_chop(),
            ..Default::default()
        };
        for page in [Page::Shot, Page::Slice] {
            sampler.params.chop.as_mut().unwrap().select_page(page);
            sampler.params.chop.as_mut().unwrap().playback = Playback::Poly;
            sampler.params.sync_chop();
            let key = sampler.params.chop.unwrap().first_key;
            assert!(sampler.note_on_shared(key, 110));
            assert_eq!(sampler.handoff_live_midi().count(), 0);
            assert!(sampler.held(key));
            sampler.release_performance();
            assert!(!sampler.held(key));
        }
    }

    #[test]
    fn play_only_retriggers_the_surviving_monophonic_gate_key() {
        let mut sampler = Sampler {
            params: SamplerParams::new_chop(),
            ..Default::default()
        };
        sampler
            .params
            .chop
            .as_mut()
            .unwrap()
            .select_page(elevate::devices::sampler::chop::Page::Shot);
        sampler.params.chop.as_mut().unwrap().gate = true;
        sampler.params.sync_chop();
        for first_release in [60, 64] {
            sampler.all_off();
            assert!(sampler.note_on_shared(60, 120));
            assert!(sampler.note_on_shared(64, 40));
            assert!(sampler.note_off_shared(first_release));
            let actual = sampler.handoff_live_midi().collect::<Vec<_>>();
            if first_release == 64 {
                assert!(actual.is_empty());
            } else {
                assert_eq!(
                    actual,
                    [NoteOn {
                        note: 64,
                        velocity: 40
                    }]
                );
            }
        }
    }
}
