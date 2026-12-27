//! UI → audio adapter coordination; background decoding.
use super::{CenterView, DawApp};
mod lab_midi;
use crate::instruments::piano_params::{self, Applies, ParamId, SPECS};
use elevate::musical::{
    controller::DEFAULT_VELOCITY,
    drums::DrumPlaybackSource,
    midi::{MidiInputEvent, MidiMessage, MidiTarget, RoutedMidi},
    midi_map::{MappedEffect, MidiAction, MidiBindTarget},
    model::InstrumentId,
    pitch::note_name,
    track::{HiloMode, TrackKind, UNITY_LEVEL, assign_instrument, effective_mix},
};

impl DawApp {
    pub(super) fn toggle_track_mute(&mut self, track: usize) {
        let (target_id, name, muted) = {
            let Some(track_state) = self.tracks.get(track) else {
                return;
            };
            (track_state.id, track_state.name.clone(), !track_state.muted)
        };
        let ganged = self.selected_tracks.len() > 1 && self.selected_tracks.contains(&target_id);
        let mut count = 0usize;
        for item in &mut self.tracks {
            if item.id == target_id || (ganged && self.selected_tracks.contains(&item.id)) {
                item.muted = muted;
                count += 1;
            }
        }
        self.track_revision = self.track_revision.wrapping_add(1);
        self.apply_track_gains();
        if self.pattern_editor.session.source == DrumPlaybackSource::Arrangement {
            self.publish_drum_edit();
        }
        let state = if muted { "Mute ON" } else { "Mute OFF" };
        self.status_message = if ganged && count > 1 {
            format!("{count} tracks: {state}")
        } else {
            format!("{name}: {state}")
        };
    }

    pub(super) fn toggle_track_solo(&mut self, track: usize) {
        let (target_id, name, solo) = {
            let Some(track_state) = self.tracks.get(track) else {
                return;
            };
            (track_state.id, track_state.name.clone(), !track_state.solo)
        };
        let ganged = self.selected_tracks.len() > 1 && self.selected_tracks.contains(&target_id);
        let mut count = 0usize;
        for item in &mut self.tracks {
            if item.id == target_id || (ganged && self.selected_tracks.contains(&item.id)) {
                item.solo = solo;
                count += 1;
            }
        }
        self.track_revision = self.track_revision.wrapping_add(1);
        self.apply_track_gains();
        if self.pattern_editor.session.source == DrumPlaybackSource::Arrangement {
            self.publish_drum_edit();
        }
        let state = if solo { "Solo ON" } else { "Solo OFF" };
        self.status_message = if ganged && count > 1 {
            format!("{count} tracks: {state}")
        } else {
            format!("{name}: {state}")
        };
    }

    pub(in crate::ui) fn soloed_count(&self) -> usize {
        self.tracks.iter().filter(|t| t.solo).count()
            + self
                .pattern_editor
                .session
                .kit
                .pieces
                .iter()
                .filter(|p| p.mix.solo)
                .count()
            + usize::from(self.pattern_editor.session.kit.bus.solo)
    }

    pub(in crate::ui) fn muted_count(&self) -> usize {
        self.tracks.iter().filter(|t| t.muted).count()
            + self
                .pattern_editor
                .session
                .kit
                .pieces
                .iter()
                .filter(|p| p.mix.muted)
                .count()
            + usize::from(self.pattern_editor.session.kit.bus.muted)
    }

    pub(in crate::ui) fn clear_all_solo(&mut self) {
        let cleared = clear_mix_flags(&mut self.tracks, &mut self.pattern_editor.session.kit, true);
        if cleared == 0 {
            return;
        }
        self.track_revision = self.track_revision.wrapping_add(1);
        self.apply_track_gains();
        self.publish_drum_mix();
        self.commit_history_now("Unsolo all tracks");
        self.status_message = format!("Unsoloed {cleared} channel(s)");
    }

    pub(in crate::ui) fn clear_all_mute(&mut self) {
        let cleared = clear_mix_flags(
            &mut self.tracks,
            &mut self.pattern_editor.session.kit,
            false,
        );
        if cleared == 0 {
            return;
        }
        self.track_revision = self.track_revision.wrapping_add(1);
        self.apply_track_gains();
        self.publish_drum_mix();
        self.commit_history_now("Unmute all tracks");
        self.status_message = format!("Unmuted {cleared} channel(s)");
    }

    pub(in crate::ui) fn master_true_peak_hold(&self) -> f32 {
        self.master_transport_peaks().1
    }

    pub(in crate::ui) fn master_transport_peaks(&self) -> (f32, f32) {
        self.player
            .as_ref()
            .map_or((0., 0.), |player| player.transport_peaks())
    }

    pub(in crate::ui) fn reset_master_peak(&mut self) {
        if let Some(player) = &mut self.player {
            player.reset_master_meter();
        }
        self.status_message = "Master true-peak / CLIP indicator reset".into();
    }

    pub(in crate::ui) fn toggle_midi_overdub(&mut self) {
        self.midi_overdub = !self.midi_overdub;
        self.status_message = if self.midi_overdub {
            "MIDI Overdub ON · recording merges into overlapping track clip".into()
        } else {
            "MIDI Overdub OFF · recording creates a new clip".into()
        };
    }

    pub(super) fn toggle_track_record(&mut self, track: usize) {
        if !self.track_accepts_clips(track) {
            return;
        }
        self.cursor_row = track;
        if self.is_audio_recording()
            || self
                .tracks
                .get(track)
                .is_some_and(|t| t.kind == TrackKind::Audio && t.instrument.is_none())
        {
            self.toggle_audio_record(Some(track));
        } else {
            self.toggle_midi_record();
        }
    }

    pub(super) fn toggle_track_midi(&mut self, track: usize) {
        let Some(entry) = self.tracks.get(track) else {
            return;
        };
        if entry.instrument.is_none() && entry.hilo.is_none() {
            self.status_message =
                "Assign an instrument or configure a Thread to enable MIDI".into();
            return;
        }
        if entry.hilo.is_some()
            && !self
                .tracks
                .iter()
                .any(|child| child.parent == Some(entry.id) && child.instrument.is_some())
        {
            self.status_message = "Add instruments to the Thread's child tracks".into();
            return;
        }
        let id = entry.id;
        let name = entry.name.to_string();
        let enabled = if self.midi_armed_tracks.insert(id) {
            true
        } else {
            self.midi_armed_tracks.remove(&id);
            false
        };
        let mut count = 1usize;
        if let Some(peers) = self.ganged_track_indices(track) {
            let eligible_ids: Vec<_> = peers
                .into_iter()
                .filter_map(|idx| {
                    let t = &self.tracks[idx];
                    let has_child_inst = t.hilo.is_some()
                        && self
                            .tracks
                            .iter()
                            .any(|child| child.parent == Some(t.id) && child.instrument.is_some());
                    (t.instrument.is_some() || has_child_inst).then_some(t.id)
                })
                .collect();
            count = 0;
            for peer_id in eligible_ids {
                if enabled {
                    self.midi_armed_tracks.insert(peer_id);
                } else {
                    self.midi_armed_tracks.remove(&peer_id);
                }
                count += 1;
            }
        }
        self.sync_midi_focus();
        self.status_message = if count > 1 {
            format!(
                "{count} tracks: MIDI {}",
                if enabled { "ON" } else { "OFF" }
            )
        } else {
            format!("{name}: MIDI {}", if enabled { "ON" } else { "OFF" })
        };
    }

    pub(super) fn set_track_pan(&mut self, track: usize, value: i32) {
        let next = value.clamp(0, 100);
        let Some(pan) = self.track_pans.get_mut(track) else {
            return;
        };
        if *pan == next {
            return;
        }
        *pan = next;
        self.track_revision = self.track_revision.wrapping_add(1);
        self.apply_track_gains();
    }

    pub(super) fn set_track_level(&mut self, track: usize, value: i32) {
        let next = value.clamp(0, 100);
        let Some(level) = self.track_levels.get_mut(track) else {
            return;
        };
        if *level == next {
            return;
        }
        *level = next;
        self.track_revision = self.track_revision.wrapping_add(1);
        self.apply_track_gains();
    }

    pub(super) fn set_track_send(
        &mut self,
        track: usize,
        target: elevate::musical::track::TrackId,
        amount: u8,
    ) {
        let Some(entry) = self.tracks.get_mut(track) else {
            return;
        };
        if entry.is_return() || entry.id == target {
            return;
        }
        let clamped = amount.min(100);
        if entry.send_amount(target) == clamped {
            return;
        }
        entry.set_send(target, clamped);
        self.track_revision = self.track_revision.wrapping_add(1);
        self.publish_track_sends(track);
        let src_name = self.tracks[track].name.clone();
        let dst_name = self
            .tracks
            .iter()
            .find(|t| t.id == target)
            .map_or("Return", |t| t.name.as_ref());
        self.status_message = format!("↗ Send {src_name} → {dst_name}: {clamped}%");
    }

    pub(in crate::ui) fn publish_track_sends(&self, track: usize) {
        let Some(player) = &self.player else {
            return;
        };
        let Some(entry) = self.tracks.get(track) else {
            return;
        };
        let sends: Vec<(elevate::musical::track::TrackId, f32)> = entry
            .sends
            .iter()
            .filter(|s| s.amount > 0)
            .map(|s| (s.target, s.gain()))
            .collect();
        player.set_track_sends(entry.id, &sends);
    }

    fn instrument_track(&self) -> Option<usize> {
        self.tracks
            .iter()
            .position(|track| track.instrument == Some(self.instrument.id()))
            .or_else(|| self.timeline.midi_clip.as_ref().map(|clip| clip.track))
    }

    pub(in crate::ui) fn now_ns(&self) -> u64 {
        self.midi_event_ns_override
            .unwrap_or_else(|| self.session_epoch.elapsed().as_nanos() as u64)
    }
    pub(super) fn note_on(&mut self, note: u8) {
        self.follow_played_key(false, note);
        self.note_on_velocity(note, DEFAULT_VELOCITY);
    }
    /// Determines the MIDI client from the current context and updates the server.
    /// If focus moves away from another instrument/sequencer, the server automatically
    /// releases any notes held by the previous client.
    pub(super) fn sync_midi_focus(&mut self) {
        self.prune_vst_instances();
        let selected = self
            .tracks
            .get(self.cursor_row)
            .and_then(|track| track.instrument);
        if selected != Some(self.active_synth_id) {
            self.cancel_lab_preview();
        }
        if let Some(id) = selected {
            if self.is_piano_id(id) {
                self.activate_piano(id);
            } else if self.is_sampler_id(id) {
                self.activate_sampler(id);
            } else if self.is_synth_id(id) {
                self.activate_synth(id);
            } else if self.is_vst_id(id) {
                self.activate_vst(id);
            }
        }
        let (targets, mode, hilo_id) = match self.center_view {
            CenterView::Session
                if !matches!(
                    self.workspace_focus.active,
                    super::workspace_focus::Panel::PianoRoll
                        | super::workspace_focus::Panel::Instrument
                ) =>
            {
                (vec![MidiTarget::Sequencer], HiloMode::Layer, None)
            }
            CenterView::Arrangement | CenterView::Mixer | CenterView::Session => {
                let armed: Vec<_> = self
                    .tracks
                    .iter()
                    .enumerate()
                    .filter(|(_, track)| self.midi_armed_tracks.contains(&track.id))
                    .map(|(index, _)| index)
                    .collect();
                let selected = if armed.is_empty() {
                    vec![self.cursor_row]
                } else {
                    armed
                };
                let hilo_id = if selected.len() == 1 {
                    self.tracks
                        .get(selected[0])
                        .filter(|track| track.hilo.is_some())
                        .map(|track| track.id)
                } else {
                    None
                };
                let mode = if selected.len() == 1 {
                    self.tracks
                        .get(selected[0])
                        .and_then(|track| track.hilo)
                        .unwrap_or(HiloMode::Layer)
                } else {
                    HiloMode::Layer
                };
                let mut targets = Vec::new();
                for index in selected {
                    if let Some(track) = self.tracks.get(index) {
                        if track.hilo.is_some() {
                            targets.extend(
                                self.tracks
                                    .iter()
                                    .filter(|child| child.parent == Some(track.id))
                                    .filter_map(|child| {
                                        child.instrument.map(MidiTarget::Instrument)
                                    }),
                            );
                        } else if let Some(id) = track.instrument {
                            targets.push(MidiTarget::Instrument(id));
                        } else if track.kind == TrackKind::Drum {
                            targets.push(MidiTarget::Sequencer);
                        }
                    }
                }
                (targets, mode, hilo_id)
            }
        };
        let rule = if mode == HiloMode::RoundRobin {
            match hilo_id
                .map(|id| self.rule_for_hilo(id))
                .unwrap_or_else(|| self.weave_rule.clone())
            {
                Ok(rule) => rule,
                Err(error) => {
                    self.status_message = error;
                    let released = self.midi_server.focus_targets_mode([], HiloMode::Layer);
                    self.dispatch_routed_midi(released);
                    return;
                }
            }
        } else {
            None
        };
        if rule
            .as_ref()
            .is_some_and(|rule| !rule.valid_for(targets.len()))
        {
            self.status_message = "Thread order refers to a missing instrument".into();
            let released = self.midi_server.focus_targets_mode([], HiloMode::Layer);
            self.dispatch_routed_midi(released);
            return;
        }
        if !targets.is_empty() {
            self.piano_roll.unrouted_keys.fill(0);
        }
        let released = self.midi_server.focus_targets_mode(targets, mode);
        self.dispatch_routed_midi(released);
        match self.midi_server.set_weave_rule(rule) {
            Ok(released) => self.dispatch_routed_midi(released),
            Err(error) => self.status_message = error,
        }
    }
    pub(super) fn poll_midi_hotplug(&mut self) -> bool {
        let Some((added, removed)) = self.midi_hw.poll_hotplug() else {
            return false;
        };
        if !added.is_empty() {
            self.sync_midi_focus();
            self.status_message = format!("🎹 MIDI connected: {}", added.join(", "));
        } else if !removed.is_empty() {
            self.status_message = format!("MIDI disconnected: {}", removed.join(", "));
        }
        true
    }

    pub(super) fn midi_live_pitch_badge(&self) -> Option<String> {
        let note = self.midi_last_note;
        let bend = self.midi_pitch_bend;
        if note.is_none() && bend.abs() < 32 {
            return None;
        }
        let mut parts = Vec::new();
        if let Some(n) = note {
            let name = elevate::musical::pitch::note_name(n);
            let oct = i16::from(n / 12) - 1;
            parts.push(format!("{name} (C{oct})"));
        }
        if bend.abs() >= 32 {
            let semis = (f32::from(bend) / 8192.0) * 2.0;
            parts.push(format!("PB {semis:+.1}st"));
        }
        Some(parts.join(" · "))
    }

    pub(super) fn poll_live_midi(&mut self) -> bool {
        let changed = self.poll_midi_hotplug();
        let messages = self.midi_hw.drain();
        if messages.is_empty() {
            return changed;
        }
        for item in messages {
            let event_ns = item
                .at
                .saturating_duration_since(self.session_epoch)
                .as_nanos() as u64;
            self.midi_event_ns_override = Some(event_ns);
            match item.event {
                crate::audio::HardwareMessage::Routed(event) => self.apply_midi_inputs([event]),
                crate::audio::HardwareMessage::Pressure(bytes) => self.lab_pressure(bytes),
            }
            self.midi_event_ns_override = None;
        }
        true
    }
    pub(super) fn focus_midi_instrument(&mut self) {
        self.sync_midi_focus();
    }
    pub(super) fn midi_target_label(&self) -> &'static str {
        match self.midi_server.active_target() {
            Some(MidiTarget::Instrument(_)) => "Instrument",
            Some(MidiTarget::Sequencer) => "Sequencer",
            None => "No client",
        }
    }
    /// Publishes messages from any controller to the MIDI server, evaluates mappings/MIDI Learn,
    /// and dispatches each routed event to its target client.
    pub(super) fn apply_midi(&mut self, messages: impl IntoIterator<Item = MidiMessage>) {
        self.apply_midi_inputs(messages.into_iter().map(|message| MidiInputEvent {
            channel: 0,
            message,
        }));
    }

    fn apply_midi_inputs(&mut self, inputs: impl IntoIterator<Item = MidiInputEvent>) {
        let mut to_publish = Vec::new();
        let chord_midi_active = self.piano_roll.chord_pad.midi_chord_mode
            && self.midi_server.active_target() != Some(MidiTarget::Sequencer);
        let routing_to_instrument = self.midi_server.active_target() != Some(MidiTarget::Sequencer);
        for input in inputs {
            match input.message {
                MidiMessage::NoteOn { note, velocity } if velocity > 0 => {
                    self.midi_last_note = Some(note);
                    self.midi_last_vel = velocity;
                }
                MidiMessage::PitchBend { bend } => {
                    self.midi_pitch_bend = bend;
                    let semis = (f32::from(bend) / 8192.0) * 2.0;
                    if let Some(last) = self.midi_last_note {
                        let shifted = (i32::from(last) + semis.round() as i32).clamp(0, 127) as u8;
                        let oct = i16::from(shifted / 12) - 1;
                        let note_lbl = elevate::musical::pitch::note_name(shifted);
                        self.status_message = if bend.abs() < 32 {
                            format!("🎹 MIDI · {note_lbl} (C{oct}) · Pitch center")
                        } else {
                            format!("🎹 MIDI · {note_lbl} (C{oct}) · Pitch {semis:+.1} st")
                        };
                    } else if bend.abs() >= 32 {
                        self.status_message = format!("🎹 MIDI · Pitch {semis:+.1} st");
                    }
                }
                _ => {}
            }
            let effects = self.midi_mapper.process(input.message);
            let mut learned = false;
            let mut consumed_by_map = false;
            for effect in effects {
                if matches!(effect, MappedEffect::Learned { .. }) {
                    learned = true;
                } else {
                    consumed_by_map = true;
                }
                self.apply_mapped_effect(effect);
            }
            if learned {
                continue;
            }
            // Capture Mod Wheel, Sustain, Pitch Bend, and any unmapped CC in MidiCapture
            // (works in both explicit ● REC recording and retrospective +MIDI capture).
            if routing_to_instrument
                && !consumed_by_map
                && matches!(
                    input.message,
                    MidiMessage::ControlChange { .. } | MidiMessage::PitchBend { .. }
                )
            {
                if self.midi_capture.is_recording() {
                    if !self.recording_member_control(input) {
                        self.midi_capture.record(
                            input.message,
                            self.now_ns(),
                            self.timeline.tempo.bpm(),
                        );
                    }
                } else {
                    for index in 0..self.midi_server.active_targets().len() {
                        if let MidiTarget::Instrument(id) = self.midi_server.active_targets()[index]
                            && !self.lab_member_control(input, id)
                        {
                            self.record_instrument_midi(id, input.message);
                        }
                    }
                }
            }
            if chord_midi_active {
                match input.message {
                    MidiMessage::NoteOn { note, velocity } if velocity > 0 => {
                        let scale_root = self.piano_roll.scale_root;
                        let scale_minor = self.piano_roll.scale_minor;
                        let (degree, voices) = self.piano_roll.chord_pad.voices_for_midi_note(
                            note,
                            scale_root,
                            scale_minor,
                        );
                        self.piano_roll.chord_pad.select_degree(degree);
                        let roman = super::piano_roll::chord::ChordPadState::degree_roman(
                            scale_minor,
                            degree,
                        );
                        let name = super::piano_roll::chord::ChordPadState::degree_chord_name(
                            scale_root,
                            scale_minor,
                            degree,
                            self.piano_roll.chord_pad.color,
                        );
                        self.status_message = format!("🎹 Hay Chord · {roman} · {name}");
                        to_publish.extend(
                            self.piano_roll.chord_sequence.midi_expander.expand_note_on(
                                input.channel,
                                note,
                                velocity,
                                &voices,
                            ),
                        );
                        continue;
                    }
                    MidiMessage::NoteOff { note } | MidiMessage::NoteOn { note, velocity: 0 } => {
                        if self
                            .piano_roll
                            .chord_sequence
                            .midi_expander
                            .has_trigger(input.channel, note)
                        {
                            to_publish.extend(
                                self.piano_roll
                                    .chord_sequence
                                    .midi_expander
                                    .expand_note_off(input.channel, note),
                            );
                            continue;
                        }
                    }
                    MidiMessage::AllNotesOff => {
                        to_publish
                            .extend(self.piano_roll.chord_sequence.midi_expander.release_all());
                    }
                    _ => {}
                }
            } else if self.piano_roll.chord_sequence.midi_expander.is_active() {
                to_publish.extend(self.piano_roll.chord_sequence.midi_expander.release_all());
            }
            to_publish.push(input);
        }
        let capture_unrouted = self.should_capture_unrouted_notes();
        if capture_unrouted {
            for input in &to_publish {
                self.record_unrouted_midi(input.message);
            }
        }
        let last_key = self.roll_input_batch(&to_publish, capture_unrouted);
        let was_full = self.midi_server.capacity_exceeded();
        self.publish_lab_inputs(to_publish);
        if let Some(key) = last_key {
            self.follow_played_key(
                self.midi_server.active_target() == Some(MidiTarget::Sequencer),
                key,
            );
        }
        if !was_full && self.midi_server.capacity_exceeded() {
            self.status_message =
                "Weave: too many active notes; voices released. Press Stop to resume MIDI".into();
        }
    }
    fn apply_mapped_effect(&mut self, effect: MappedEffect) {
        match effect {
            MappedEffect::Learned { source, target } => {
                self.status_message = format!(
                    "🎯 MIDI Learn: {} bound to {}",
                    source.label(),
                    target.label()
                );
            }
            MappedEffect::SetNormalized { target, fraction } => {
                match target {
                    MidiBindTarget::TrackVolume(track_id) => {
                        if let Some(idx) = self.tracks.iter().position(|t| t.id == track_id) {
                            self.set_track_level(idx, (fraction * 100.0).round() as i32);
                            self.status_message =
                                format!("{}: {}%", self.tracks[idx].name, self.track_levels[idx]);
                        }
                    }
                    MidiBindTarget::TrackPan(track_id) => {
                        if let Some(idx) = self.tracks.iter().position(|t| t.id == track_id) {
                            self.set_track_pan(idx, (fraction * 100.0).round() as i32);
                            let signed = self.track_pans[idx] - 50;
                            self.status_message =
                                format!("{} · Pan: {signed:+}", self.tracks[idx].name);
                        }
                    }
                    MidiBindTarget::TrackSend { track, target } => {
                        if let Some(idx) = self.tracks.iter().position(|t| t.id == track) {
                            self.set_track_send(idx, target, (fraction * 100.0).round() as u8);
                        }
                    }
                    MidiBindTarget::MasterGain => {
                        let target_gain = (fraction * 2.0).clamp(0.0, 2.0);
                        self.change_gain(target_gain - self.utility.state().gain);
                    }
                    MidiBindTarget::InstrumentParam(idx) => {
                        if let Some(spec) = SPECS.get(usize::from(idx)) {
                            self.set_piano_param(spec.id, spec.from_fraction(fraction));
                        }
                    }
                    MidiBindTarget::FxParam { track, fx, param } => {
                        if let Some(effect) = self.vst_effects.instances.get(&fx) {
                            effect.editor.set_parameter(param, f64::from(fraction));
                        } else if let Some(component) = self.lua_components.instances.get(&fx)
                            && let Some(spec) = component
                                .descriptor()
                                .controls
                                .iter()
                                .find(|c| c.id == param)
                        {
                            let value = spec.from_fraction(fraction);
                            let _ = self.edit_fx(
                                track,
                                elevate::musical::fx::FxEdit::Parameter(fx, param, value),
                            );
                        }
                    }
                    MidiBindTarget::VstInstrumentParam { instrument, param } => {
                        let editor = if self.vst.id == instrument {
                            self.vst.editor()
                        } else {
                            self.vst_instances
                                .get(&instrument)
                                .and_then(|inst| inst.editor())
                        };
                        if let Some(editor) = editor {
                            editor.set_parameter(param, f64::from(fraction));
                        }
                    }
                    MidiBindTarget::Action(_) => {}
                }
                self.record_mapped_midi_automation(target, fraction);
            }
            MappedEffect::TriggerAction(action) => match action {
                MidiAction::PlayToggle => self.play_context(),
                MidiAction::Stop => self.stop_transport(),
                MidiAction::RecordToggle => self.toggle_midi_record(),
                MidiAction::CaptureMidi => self.capture_midi_to_track(),
                MidiAction::NextBank => self.step_soundfont_bank(1),
                MidiAction::PrevBank => self.step_soundfont_bank(-1),
                MidiAction::NextPreset => self.step_soundfont_preset(1),
                MidiAction::PrevPreset => self.step_soundfont_preset(-1),
            },
        }
    }
    /// While recording during playback, writes MIDI controller movements directly
    /// to the track's automation lane for later playback and editing.
    fn record_mapped_midi_automation(&mut self, target: MidiBindTarget, fraction: f32) {
        use elevate::musical::track_automation::AutomationParam;
        if !(self.midi_capture.is_recording() || self.is_audio_recording()) {
            return;
        }
        let Some(beat) = self.player.as_ref().map(|p| p.beat()) else {
            return;
        };
        if !beat.is_finite() || beat < 0.0 {
            return;
        }
        let resolved = match target {
            MidiBindTarget::TrackVolume(track_id) => Some((track_id, AutomationParam::Volume)),
            MidiBindTarget::TrackPan(track_id) => Some((track_id, AutomationParam::Pan)),
            MidiBindTarget::TrackSend { track, target } => {
                Some((track, AutomationParam::Send(target)))
            }
            MidiBindTarget::FxParam { track, fx, param } => {
                Some((track, AutomationParam::FxParam { fx, param }))
            }
            MidiBindTarget::VstInstrumentParam { instrument, param } => self
                .tracks
                .iter()
                .find(|t| t.instrument == Some(instrument))
                .map(|t| (t.id, AutomationParam::InstrumentParam(param))),
            MidiBindTarget::MasterGain
            | MidiBindTarget::InstrumentParam(_)
            | MidiBindTarget::Action(_) => None,
        };
        let Some((track_id, auto_param)) = resolved else {
            return;
        };
        if self
            .timeline
            .automation
            .lane_mut(track_id, auto_param)
            .record_live(beat, fraction.clamp(0.0, 1.0))
        {
            self.timeline
                .set_track_automation_param(track_id, auto_param);
            self.timeline.automation_mode = true;
            self.track_revision = self.track_revision.wrapping_add(1);
        }
    }

    pub(super) fn toggle_midi_learn(&mut self) {
        let on = self.midi_mapper.toggle_learn_mode();
        self.status_message = if on {
            "🎯 MIDI Learn ACTIVE · touch a control (track, send, FX) or use :learn.vst after moving a VST3 knob"
                .into()
        } else {
            "MIDI Learn disabled".into()
        };
    }
    pub(in crate::ui) fn arm_midi_learn(&mut self, target: MidiBindTarget) {
        self.midi_mapper.arm_target(target);
        self.status_message = format!(
            "🎯 Waiting for MIDI CC/Note for \"{}\" (press ' to test with CC21)…",
            target.label()
        );
    }
    pub(in crate::ui) fn last_touched_vst_target(&self) -> Option<(MidiBindTarget, String)> {
        let mut best: Option<(u64, MidiBindTarget, String)> = None;
        let mut consider = |seq: u64, target: MidiBindTarget, label: String| {
            if best
                .as_ref()
                .is_none_or(|(best_seq, _, _)| seq >= *best_seq)
            {
                best = Some((seq, target, label));
            }
        };
        if let Some(editor) = self.vst.editor()
            && let Some(touched) = editor.last_touched()
        {
            consider(
                touched.sequence,
                MidiBindTarget::VstInstrumentParam {
                    instrument: self.vst.id,
                    param: touched.id,
                },
                format!("{} · {}", self.vst.name, touched.title),
            );
        }
        for (id, inst) in &self.vst_instances {
            if let Some(editor) = inst.editor()
                && let Some(touched) = editor.last_touched()
            {
                consider(
                    touched.sequence,
                    MidiBindTarget::VstInstrumentParam {
                        instrument: *id,
                        param: touched.id,
                    },
                    format!("{} · {}", inst.name, touched.title),
                );
            }
        }
        for (&fx_id, effect) in &self.vst_effects.instances {
            if let Some(touched) = effect.editor.last_touched() {
                let track = self
                    .tracks
                    .iter()
                    .find(|t| t.chain.find(fx_id).is_some())
                    .map(|t| t.id)
                    .unwrap_or(elevate::musical::track::MASTER_TRACK_ID);
                let fx_name = self
                    .tracks
                    .iter()
                    .find_map(|t| t.chain.find(fx_id))
                    .or_else(|| self.master_chain.find(fx_id))
                    .map(|n| n.name.as_str())
                    .unwrap_or("VST3 FX");
                consider(
                    touched.sequence,
                    MidiBindTarget::FxParam {
                        track,
                        fx: fx_id,
                        param: touched.id,
                    },
                    format!("{fx_name} · {}", touched.title),
                );
            }
        }
        best.map(|(_, target, label)| (target, label))
    }
    pub(in crate::ui) fn arm_last_touched_vst_learn(&mut self) {
        if let Some((target, label)) = self.last_touched_vst_target() {
            self.midi_mapper.arm_target(target);
            self.status_message =
                format!("🎯 Waiting for MIDI CC/Note for \"{label}\" (press ' to test with CC21)…");
        } else {
            self.status_message =
                "Move a knob inside a VST3 plugin first before using Learn VST3".into();
        }
    }
    pub(in crate::ui) fn prune_midi_bindings_for(
        &mut self,
        tracks: &[elevate::musical::track::Track],
    ) {
        use std::collections::HashSet;
        let valid_tracks: HashSet<_> = tracks.iter().map(|t| t.id).collect();
        let mut valid_fx: HashSet<_> = self.vst_effects.instances.keys().copied().collect();
        valid_fx.extend(self.lua_components.instances.keys().copied());
        let mut valid_instruments: HashSet<_> =
            tracks.iter().filter_map(|t| t.instrument).collect();
        valid_instruments.insert(self.vst.id);
        valid_instruments.extend(self.vst_instances.keys().copied());
        self.midi_mapper
            .prune_orphans(&valid_tracks, &valid_fx, &valid_instruments);
    }
    fn pulse_hilo_branch(&mut self, id: InstrumentId) {
        let Some((branch_idx, branch)) = self
            .tracks
            .iter()
            .enumerate()
            .find(|(_, t)| t.instrument == Some(id))
        else {
            return;
        };
        let Some(hilo_id) = branch
            .parent
            .filter(|p| self.tracks.iter().any(|g| g.id == *p && g.hilo.is_some()))
        else {
            return;
        };
        self.hilo_branch_pulse.insert(id, std::time::Instant::now());
        let branch_pos = self
            .tracks
            .iter()
            .filter(|t| t.parent == Some(hilo_id) && t.instrument.is_some())
            .position(|t| t.instrument == Some(id))
            .map_or(1, |idx| idx + 1);
        let branch_name = self.tracks[branch_idx].name.as_ref();
        self.status_message = format!("Thread → Instrument #{branch_pos} · {branch_name}");
    }

    pub(in crate::ui) fn dispatch_routed_midi(
        &mut self,
        routed: impl IntoIterator<Item = RoutedMidi>,
    ) {
        let selected_piano = self.instrument.id();
        for RoutedMidi { target, message } in routed {
            if let MidiTarget::Instrument(id) = target
                && matches!(message, MidiMessage::NoteOn { velocity, .. } if velocity > 0)
            {
                self.pulse_hilo_branch(id);
            }
            match target {
                MidiTarget::Instrument(id) if self.is_piano_id(id) => {
                    self.activate_piano(id);
                    match message {
                        MidiMessage::NoteOn { note, velocity } => {
                            self.piano_note_on(note, velocity)
                        }
                        MidiMessage::NoteOff { note } => self.piano_note_off(note),
                        MidiMessage::ControlChange { cc: 1, value }
                            if self.instrument.is_coopiano() =>
                        {
                            self.set_piano_param(ParamId::Modulation, f32::from(value));
                        }
                        MidiMessage::ControlChange { .. } => {
                            if let Some(player) = &self.player {
                                player.send_live_midi(id, message);
                            }
                        }
                        MidiMessage::PitchBend { bend } => {
                            let scale = if bend < 0 { 8192. } else { 8191. };
                            self.set_piano_param(ParamId::PitchBend, f32::from(bend) / scale);
                        }
                        MidiMessage::ProgramChange { program } => {
                            if let Some(player) = &self.player {
                                player.send_live_midi(id, MidiMessage::AllNotesOff);
                                player.send_live_midi(id, message);
                            }
                            self.instrument.select_preset(usize::from(program));
                            self.track_revision = self.track_revision.wrapping_add(1);
                        }
                        MidiMessage::AllNotesOff => {
                            if let Some(player) = &self.player {
                                player.send_live_midi(id, message);
                            }
                            self.instrument.all_notes_off();
                        }
                    }
                }
                MidiTarget::Instrument(id) if self.is_sampler_id(id) => {
                    if id == self.active_sampler_id {
                        self.sampler_midi(message);
                    } else if self.sampler_instances.contains_key(&id) {
                        let player_has = self
                            .player
                            .as_ref()
                            .is_some_and(|player| player.has_instrument(id));
                        if let Some(sampler) = self.sampler_instances.get_mut(&id) {
                            match message {
                                MidiMessage::NoteOn { note, velocity } => {
                                    if player_has {
                                        if sampler.note_on_shared(note, velocity) {
                                            if self
                                                .player
                                                .as_ref()
                                                .is_some_and(|p| p.send_live_midi(id, message))
                                            {
                                                self.record_instrument_midi(id, message);
                                            } else {
                                                sampler.note_off_shared(note);
                                            }
                                        }
                                    } else {
                                        sampler.note_on(note, velocity);
                                        self.record_instrument_midi(id, message);
                                    }
                                }
                                MidiMessage::NoteOff { note } => {
                                    if player_has {
                                        if let Some(player) = &self.player {
                                            player.send_live_midi(id, message);
                                        }
                                        sampler.note_off_shared(note);
                                    } else {
                                        sampler.note_off(note);
                                    }
                                    self.record_instrument_midi(id, message);
                                }
                                MidiMessage::AllNotesOff => {
                                    if player_has && let Some(player) = &self.player {
                                        player.send_live_midi(id, message);
                                    }
                                    sampler.all_off();
                                    self.record_instrument_midi(id, message);
                                }
                                _ => {}
                            }
                        }
                    }
                }
                MidiTarget::Instrument(id) if self.is_synth_id(id) => {
                    if let MidiMessage::NoteOff { note } = message
                        && self.release_member_keys(id, note)
                    {
                        continue;
                    }
                    if id == self.active_synth_id {
                        self.synth_midi(message);
                    } else if self.synth_instances.contains_key(&id) {
                        let mix = self
                            .tracks
                            .iter()
                            .position(|t| t.instrument == Some(id))
                            .map(|t| {
                                (self.track_gain(t), self.track_pan(t), self.track_fx_gain(t))
                            });
                        let utility = self.utility.clone();
                        let player_has = self
                            .player
                            .as_ref()
                            .is_some_and(|player| player.has_instrument(id));
                        if let Some(synth) = self.synth_instances.get_mut(&id) {
                            match message {
                                MidiMessage::NoteOn { note, velocity } => {
                                    if player_has {
                                        if synth.note_on_shared(note, velocity) {
                                            if self
                                                .player
                                                .as_ref()
                                                .is_some_and(|p| p.send_live_midi(id, message))
                                            {
                                                self.record_instrument_midi(id, message);
                                            } else {
                                                synth.note_off_shared(note);
                                            }
                                        }
                                    } else if let Some((gain, pan, fx)) = mix {
                                        match synth.note_on(note, velocity, gain, utility, pan, fx)
                                        {
                                            Ok(true) => {
                                                self.clear_audio_output_error();
                                                self.record_instrument_midi(id, message);
                                            }
                                            Ok(false) => {}
                                            Err(error) => {
                                                self.report_audio_output_error(format!(
                                                    "Hay Synth: {error}"
                                                ));
                                                self.audio_feedback.insert_silent_note(id, note);
                                                self.record_instrument_midi(id, message);
                                            }
                                        }
                                    }
                                }
                                MidiMessage::NoteOff { note } => {
                                    if player_has {
                                        if let Some(player) = &self.player {
                                            player.send_live_midi(id, message);
                                        }
                                        synth.note_off_shared(note);
                                    } else {
                                        synth.note_off(note);
                                    }
                                    self.record_instrument_midi(id, message);
                                }
                                MidiMessage::AllNotesOff => {
                                    if player_has && let Some(player) = &self.player {
                                        player.send_live_midi(id, message);
                                    }
                                    synth.all_notes_off();
                                    self.record_instrument_midi(id, message);
                                }
                                _ => {}
                            }
                        }
                    }
                }
                MidiTarget::Instrument(id) if self.is_vst_id(id) => {
                    self.vst_midi_to(id, message);
                }
                MidiTarget::Instrument(_) => {}
                MidiTarget::Sequencer => {
                    if !self.pattern_editor.mixer_open {
                        if let Some(piece) = self.pattern_editor.roll.piece {
                            match message {
                                MidiMessage::NoteOn { note, velocity } if velocity > 0 => {
                                    self.trigger_drum_audition(piece, note, velocity);
                                    self.record_mpc_midi(MidiMessage::NoteOn { note, velocity });
                                }
                                MidiMessage::NoteOff { note }
                                | MidiMessage::NoteOn { note, velocity: 0 } => {
                                    self.record_mpc_midi(MidiMessage::NoteOff { note });
                                }
                                _ => {}
                            }
                        } else {
                            match message {
                                MidiMessage::NoteOn { note, velocity } if velocity > 0 => {
                                    self.handle_mpc_midi_note(note, velocity, true);
                                }
                                MidiMessage::NoteOff { note }
                                | MidiMessage::NoteOn { note, velocity: 0 } => {
                                    self.handle_mpc_midi_note(note, 0, false);
                                }
                                MidiMessage::AllNotesOff => self.mpc_pad_release(),
                                _ => {}
                            }
                        }
                    }
                }
            }
        }
        self.activate_piano(selected_piano);
    }
    pub(super) fn controller_status(&self) -> String {
        if self.controller.enabled() {
            format!(
                "MIDI keyboard enabled → {} · octave {} ({}) · velocity {}",
                self.midi_target_label(),
                self.controller.octave(),
                self.controller.base_label(),
                self.controller.velocity()
            )
        } else {
            "MIDI keyboard disabled".into()
        }
    }
    /// Controller keys for any window. `true` if the key was consumed.
    pub(super) fn controller_key_down(&mut self, key: &str, repeat: bool) -> bool {
        let prev_oct = self.controller.octave();
        let prev_vel = self.controller.velocity();
        let prev_enabled = self.controller.enabled();
        let Some(messages) = self.controller.key_down(key, repeat) else {
            return false;
        };
        let status_before = self.status_message.clone();
        self.apply_midi(messages);
        if self.status_message == status_before
            && (self.controller.octave() != prev_oct
                || self.controller.velocity() != prev_vel
                || self.controller.enabled() != prev_enabled)
        {
            self.status_message = self.controller_status();
        }
        true
    }
    pub(super) fn toggle_controller(&mut self) {
        let messages = self.controller.set_enabled(!self.controller.enabled());
        self.apply_midi(messages);
        if self.audio_feedback.output_error.is_none() {
            self.status_message = self.controller_status();
        }
    }
    fn note_on_velocity(&mut self, note: u8, velocity: u8) {
        if self.vst_selected() {
            self.vst_midi(MidiMessage::NoteOn { note, velocity });
            return;
        }
        if self.sampler_selected() {
            self.sample_note_on(note, velocity);
            return;
        }
        if self.synth_selected() {
            self.synth_note_on(note, velocity);
            return;
        }
        self.sampler.silence();
        self.piano_note_on(note, velocity);
    }
    fn piano_note_on(&mut self, note: u8, velocity: u8) {
        self.publish_track_fx();
        let id = self.instrument.id();
        if note > 127 || self.instrument.held(note) || self.audio_feedback.has_silent_note(id, note)
        {
            return;
        }
        if self
            .player
            .as_ref()
            .is_some_and(|player| player.has_instrument(id))
        {
            if self.instrument.note_on_shared(note, velocity) {
                let sent = self.player.as_ref().is_some_and(|player| {
                    player.send_live_midi(id, MidiMessage::NoteOn { note, velocity })
                });
                if sent {
                    self.record_instrument_midi(id, MidiMessage::NoteOn { note, velocity });
                    self.status_message = format!(
                        "Note On {} · {}",
                        note_name(note),
                        self.instrument.active_name()
                    );
                } else {
                    self.instrument.note_off_shared(note);
                    self.status_message = "Playback MIDI queue is full; play the note again".into();
                }
            }
            return;
        }
        match self
            .instrument
            .note_on(note, velocity, self.piano_gain(), self.utility.clone())
        {
            Ok(true) => {
                if self.instrument.is_running() {
                    self.clear_audio_output_error();
                }
                self.record_instrument_midi(id, MidiMessage::NoteOn { note, velocity });
                self.status_message = format!(
                    "Note On {} · {}",
                    note_name(note),
                    self.instrument.active_name()
                );
            }
            Ok(false) => {}
            Err(error) => {
                self.report_audio_output_error(format!(
                    "{}: {error}",
                    self.instrument.active_name()
                ));
                self.audio_feedback.insert_silent_note(id, note);
                self.record_instrument_midi(id, MidiMessage::NoteOn { note, velocity });
            }
        }
    }
    pub(super) fn note_off(&mut self, note: u8) {
        if self.vst.held.contains(&note) || self.audio_feedback.take_silent_note(self.vst.id, note)
        {
            self.vst_midi_to(self.vst.id, MidiMessage::NoteOff { note });
            return;
        }
        for vst in self.vst_instances.values_mut() {
            if vst.held.contains(&note) {
                vst.midi(0x80, note, 64);
                let id = vst.id;
                self.record_instrument_midi(id, MidiMessage::NoteOff { note });
                return;
            }
        }
        if self.sampler.held(note)
            || self
                .audio_feedback
                .take_silent_note(self.active_sampler_id, note)
        {
            self.sampler.note_off(note);
            self.record_instrument_midi(self.active_sampler_id, MidiMessage::NoteOff { note });
            return;
        }
        if self.synth.held(note)
            || self
                .audio_feedback
                .take_silent_note(self.active_synth_id, note)
        {
            self.synth_midi(MidiMessage::NoteOff { note });
            return;
        }
        self.piano_note_off(note);
    }
    fn piano_note_off(&mut self, note: u8) {
        let id = self.instrument.id();
        let shared = self
            .player
            .as_ref()
            .is_some_and(|player| player.has_instrument(id));
        let released = if shared {
            self.instrument.note_off_shared(note)
        } else {
            self.instrument.note_off(note)
        };
        let silent_released = self.audio_feedback.take_silent_note(id, note);
        if !released && !silent_released {
            return;
        }
        if shared && let Some(player) = &self.player {
            player.send_live_midi(id, MidiMessage::NoteOff { note });
        }
        self.record_instrument_midi(id, MidiMessage::NoteOff { note });
        if released && self.audio_feedback.output_error.is_none() {
            self.status_message = format!(
                "Note Off {} · {}",
                note_name(note),
                self.instrument.active_name()
            );
        }
    }
    pub(super) fn release_mouse_note(&mut self) {
        if let Some(note) = self.vst.mouse.take() {
            self.vst_midi_to(self.vst.id, MidiMessage::NoteOff { note });
        }
        let released: Vec<_> = self
            .vst_instances
            .values_mut()
            .filter_map(|vst| {
                let note = vst.mouse.take()?;
                vst.midi(0x80, note, 64);
                Some((vst.id, note))
            })
            .collect();
        for (id, note) in released {
            self.record_instrument_midi(id, MidiMessage::NoteOff { note });
        }
        if let Some(note) = self.sampler.mouse.take() {
            if self
                .player
                .as_ref()
                .is_some_and(|player| player.has_instrument(self.active_sampler_id))
            {
                if let Some(player) = &self.player {
                    player.send_live_midi(self.active_sampler_id, MidiMessage::NoteOff { note });
                }
                self.sampler.note_off_shared(note);
            } else {
                self.sampler.note_off(note);
            }
            self.record_instrument_midi(self.active_sampler_id, MidiMessage::NoteOff { note });
        }
        if let Some(note) = self.synth.mouse.take() {
            self.synth_midi(MidiMessage::NoteOff { note });
        }
        for synth in self.synth_instances.values_mut() {
            if let Some(note) = synth.mouse.take() {
                synth.note_off(note);
            }
        }
        if let Some(note) = self.instrument.take_mouse_note() {
            self.piano_note_off(note);
        }
        let selected_piano = self.instrument.id();
        let released: Vec<_> = self
            .piano_instances
            .iter_mut()
            .filter_map(|(id, piano)| piano.take_mouse_note().map(|note| (*id, note)))
            .collect();
        for (id, note) in released {
            self.activate_piano(id);
            self.piano_note_off(note);
        }
        self.activate_piano(selected_piano);
    }
    pub(super) fn all_notes_off(&mut self) {
        let _ = self.piano_roll.chord_sequence.audition.release();
        let _ = self.piano_roll.chord_sequence.midi_expander.release_all();
        if let Some(player) = &self.player {
            player.all_live_notes_off();
        }
        self.vst.all_off();
        for vst in self.vst_instances.values_mut() {
            vst.all_off();
        }
        self.sampler.all_off();
        self.synth.all_notes_off();
        for synth in self.synth_instances.values_mut() {
            synth.all_notes_off();
        }
        let controller_off = self.controller.release_all();
        self.apply_midi(controller_off);
        self.piano_roll.unrouted_keys.fill(0);
        let server_off = self.midi_server.release_all();
        self.dispatch_routed_midi(server_off);
        let now = self.now_ns();
        let bpm = self.timeline.tempo.bpm();
        self.midi_capture.record(MidiMessage::AllNotesOff, now, bpm);
        for capture in self.other_midi_captures.values_mut() {
            capture.record(MidiMessage::AllNotesOff, now, bpm);
        }
        if self.instrument.all_notes_off() {
            self.status_message = "All notes released".into();
        }
        for piano in self.piano_instances.values_mut() {
            piano.all_notes_off();
        }
    }
    pub(in crate::ui) fn record_instrument_midi(&mut self, id: InstrumentId, message: MidiMessage) {
        self.record_midi_to_source(id, None, message);
    }

    // Monitoring remains live. Gate only the recorder, using the audio clock
    // so a key on the downbeat need not wait for the next UI frame.
    pub(in crate::ui) fn midi_preroll_active(&self) -> bool {
        self.midi_capture.is_recording()
            && self.recording_waiting_count_in
            && self.player.as_ref().is_none_or(|p| p.is_counting_in())
    }

    pub(in crate::ui) fn record_mpc_midi(&mut self, message: MidiMessage) {
        if self.midi_preroll_active() {
            return;
        }
        let now = self.now_ns();
        let bpm = self.timeline.tempo.bpm();
        let note_on = matches!(message, MidiMessage::NoteOn { velocity, .. } if velocity > 0);
        if !self.midi_capture.is_recording() && !self.midi_capture_is_mpc {
            if !note_on {
                return;
            }
            if let Some(previous_source) = self.midi_capture_source.take() {
                let previous = std::mem::take(&mut self.midi_capture);
                self.other_midi_captures.insert(previous_source, previous);
            }
        }
        self.midi_capture_is_mpc = true;
        if note_on {
            let anchor = self
                .player
                .as_ref()
                .filter(|player| !player.is_counting_in())
                .map(|player| {
                    let lag = (self.session_epoch.elapsed().as_nanos() as u64).saturating_sub(now);
                    (player.beat() - lag as f64 / 1_000_000_000.0 * (bpm / 60.0)).max(0.0)
                })
                .or_else(|| self.file_playback.as_ref().map(|pending| pending.beat));
            if let Some(beat) = anchor {
                self.midi_capture.set_transport_anchor(beat, now, bpm);
            }
        }
        self.midi_capture.record(message, now, bpm);
    }

    /// Inserts the latest take into the track where it played, or syncs Drum hits
    /// into both Stepper/MPC and Arrangement when targeting Drums or a Drum track.
    pub(super) fn capture_midi_to_track(&mut self) {
        if !self.midi_capture.has_events() {
            self.status_message = "No recent MIDI notes to insert · play something first".into();
            return;
        }
        let targeting_drums = self.midi_capture_is_mpc
            || self.center_view == CenterView::Session
            || self.is_pure_drum_track(self.cursor_row);
        if targeting_drums {
            self.recover_mpc_midi_into_pattern();
            return;
        }
        let Some((id, track_id)) = self.midi_capture_source else {
            self.insert_recorded_midi();
            return;
        };
        let target = if let Some(track_id) = track_id {
            self.tracks.iter().position(|track| {
                track.id == track_id && (track.instrument == Some(id) || track.instrument.is_none())
            })
        } else {
            self.tracks
                .iter()
                .position(|track| track.instrument == Some(id))
                .or_else(|| {
                    self.tracks
                        .get(self.cursor_row)
                        .filter(|track| track.instrument.is_none() && track.hilo.is_none())
                        .map(|_| self.cursor_row)
                })
        };
        let Some(track) = target.filter(|&track| self.track_accepts_clips(track)) else {
            self.status_message =
                "The instrument track for the MIDI capture is not available".into();
            return;
        };
        let title = format!("MIDI · {}", self.tracks[track].name);
        self.insert_midi_capture(track, id, title);
    }

    pub(in crate::ui) fn insert_recorded_midi(&mut self) {
        if self.midi_capture_is_mpc
            || self.center_view == CenterView::Session
            || self.is_pure_drum_track(self.cursor_row)
        {
            self.recover_mpc_midi_into_pattern();
            return;
        }
        let track = self.cursor_row;
        if !self.track_accepts_clips(track) {
            self.status_message = "Select an audio/MIDI track".into();
            return;
        }
        let title = format!("MIDI · {}", self.active_instrument_name());
        let id = self.tracks[track]
            .instrument
            .unwrap_or_else(|| self.active_instrument_id());
        self.insert_midi_capture(track, id, title);
    }

    fn recover_mpc_midi_into_pattern(&mut self) {
        let Some(&first_piece) = self
            .pattern_editor
            .session
            .kit
            .pieces
            .first()
            .map(|p| &p.id)
        else {
            self.status_message =
                "Load at least 1 sample or kit in Drums before recovering hits".into();
            return;
        };
        let now = self.now_ns();
        let bpm = self.timeline.tempo.bpm();
        let clip = if self.pattern_loop_beats.is_some() {
            self.midi_capture.to_clip_with_meter(
                "MPC",
                0,
                self.timeline.edit_beat(),
                first_piece,
                now,
                bpm,
                self.timeline.meter,
            )
        } else {
            self.midi_capture.to_clip_aligned(
                "MPC",
                0,
                self.timeline.edit_beat(),
                first_piece,
                now,
                bpm,
                self.timeline.meter,
            )
        };
        let Some(clip) = clip else {
            self.status_message = "No captured Drum hits to recover · play the pads first".into();
            return;
        };
        let clip_start = clip.start_beat;
        let clip_end = clip_start + clip.duration_beats();
        let captured = Self::notes_to_captured(clip.notes());
        let prefer_mpc_linear = self.midi_capture_is_mpc;
        let unique_pitches: std::collections::HashSet<u8> =
            captured.iter().map(|note| note.pitch).collect();
        let roll_piece = self.pattern_editor.roll.piece;
        let drum_track_piece = (self.center_view != CenterView::Session
            && !self.midi_capture_is_mpc
            && unique_pitches.len() <= 1)
            .then(|| self.linked_drum_piece_for_track(self.cursor_row))
            .flatten();
        let target_piece = roll_piece.or(drum_track_piece);
        let switch_source = self.center_view == CenterView::Arrangement;

        match self.apply_midi_notes_to_drums_and_sync(
            &captured,
            crate::ui::timeline::drum_clips::DrumMidiSyncOptions {
                target_piece,
                prefer_mpc_linear,
                start_beat: clip_start,
                replace_target_piece: false,
                switch_source,
            },
            "Recover MIDI into Drums & Arrangement",
        ) {
            Ok((added, synced)) => {
                self.reset_midi_capture();
                self.ensure_recovered_drums_audible(clip_start, clip_end);
                self.status_message = if added > 0 {
                    format!(
                        "↶ MIDI recovered ({added} hits) → Stepper/MPC & {synced} Arrangement clips synced"
                    )
                } else {
                    format!("✓ Stepper/MPC & {synced} Arrangement clips synced")
                };
            }
            Err(error) => self.status_message = error,
        }
    }

    fn insert_midi_capture(&mut self, target_track: usize, id: InstrumentId, title: String) {
        let now = self.now_ns();
        let start_beat = self.timeline.edit_beat();
        let Some(clip) = self.midi_capture.to_clip_aligned(
            title,
            target_track,
            start_beat,
            id,
            now,
            self.timeline.tempo.bpm(),
            self.timeline.meter,
        ) else {
            self.status_message = "No recent MIDI notes to insert · play something first".into();
            return;
        };
        let note_count = clip.notes().len();
        let ctrl_count = clip.pattern.controls().points().len();
        let duration = clip.duration_beats();
        if !self.midi_capture_is_mpc
            && self.tracks[target_track].kind != TrackKind::Drum
            && self.tracks[target_track].hilo.is_none()
            && self.tracks[target_track].instrument.is_none()
        {
            if self.midi_capture_source.is_none() && self.is_piano_id(id) {
                self.assign_piano_instance(target_track);
            } else {
                assign_instrument(&mut self.tracks, target_track, id);
            }
            self.track_revision = self.track_revision.wrapping_add(1);
        }
        if let Some(instrument) = self.tracks[target_track].instrument {
            self.midi_capture_source = Some((instrument, Some(self.tracks[target_track].id)));
        }
        if self.midi_overdub
            && !self.midi_capture_is_mpc
            && let Some(merged_name) = self.try_overdub_into_track(target_track, &clip)
        {
            let clip_start = clip.start_beat;
            let clip_end = clip_start + duration;
            self.reset_midi_capture();
            self.publish_clip_edit();
            self.sync_midi_focus();
            self.commit_history_now("Overdub MIDI clip");
            self.ensure_recovered_clip_audible(clip_start, clip_end);
            let ctrl_suffix = if ctrl_count > 0 {
                format!(", {ctrl_count} CC/Pitch")
            } else {
                String::new()
            };
            self.status_message =
                format!("● Overdubbed +{note_count} notes{ctrl_suffix} into \"{merged_name}\"");
            return;
        }
        let clip_start = clip.start_beat;
        let clip_end = clip_start + duration;
        if clip.props.takes.is_some() {
            self.timeline.clear_pointer_selection();
        }
        self.timeline.insert_midi_clip(clip);
        self.reset_midi_capture();
        self.publish_clip_edit();
        self.sync_midi_focus();
        self.commit_history_now("Recover MIDI clip");
        self.ensure_recovered_clip_audible(clip_start, clip_end);
        let ctrl_suffix = if ctrl_count > 0 {
            format!(", {ctrl_count} CC/Pitch")
        } else {
            String::new()
        };
        self.status_message = format!(
            "MIDI clip inserted on {} ({note_count} notes{ctrl_suffix}, {duration:.1} beats)",
            self.tracks[target_track].name
        );
    }

    fn ensure_recovered_clip_audible(&mut self, clip_start: f64, _clip_end: f64) {
        if !self.is_any_recording() && !self.transport_active() && self.tail_player.is_none() {
            self.play_audio_from(clip_start);
        }
    }

    fn ensure_recovered_drums_audible(&mut self, _clip_start: f64, _clip_end: f64) {
        if !self.is_any_recording() && !self.transport_active() && self.tail_player.is_none() {
            self.play_context();
        }
    }

    pub(in crate::ui) fn clear_midi_capture_buffer(&mut self) {
        let count = self.midi_capture.note_count();
        self.reset_midi_capture();
        self.status_message = if count > 0 {
            format!("MIDI capture buffer cleared ({count} notes)")
        } else {
            "MIDI capture buffer was already empty".into()
        };
    }
    pub(in crate::ui) fn reset_midi_capture(&mut self) {
        self.midi_capture.clear();
        self.midi_capture_source = None;
        self.midi_capture_is_mpc = false;
        self.other_midi_captures.clear();
    }
    pub(in crate::ui) fn toggle_metronome(&mut self) {
        let on = self.metronome.toggle();
        let pct = (self.metronome.gain() * 100.0).round() as u32;
        self.status_message = if on {
            format!("♩ Metronome ON ({pct}% · Ctrl+K)")
        } else {
            "♩ Metronome OFF".into()
        };
    }

    pub(in crate::ui) fn cycle_count_in(&mut self) {
        let bars = self.metronome.cycle_count_in();
        self.status_message = match bars {
            0 => "Count-in disabled".into(),
            1 => "Count-in: 1 bar when recording".into(),
            n => format!("Count-in: {n} bars when recording"),
        };
    }

    pub(in crate::ui) fn set_count_in_bars(&mut self, bars: u32) {
        let clamped = bars.min(2);
        self.metronome.set_count_in_bars(clamped);
        self.status_message = match clamped {
            0 => "Count-in disabled".into(),
            1 => "Count-in: 1 bar when recording".into(),
            n => format!("Count-in: {n} bars when recording"),
        };
    }

    pub(in crate::ui) fn step_metronome_gain(&mut self, delta: f32) {
        let next = (self.metronome.gain() + delta).clamp(0.0, 1.5);
        self.metronome.set_gain(next);
        self.status_message = format!("♩ Metronome volume: {:.0}%", next * 100.0);
    }

    pub(in crate::ui) fn set_metronome_gain(&mut self, gain: f32) {
        self.metronome.set_gain(gain);
        self.status_message = format!("♩ Metronome volume: {:.0}%", self.metronome.gain() * 100.0);
    }

    /// Starts or stops explicit MIDI output recording into a `MidiClip`.
    /// If count-in is active (1 or 2 bars), starts transport with an RT count-in.
    pub(super) fn toggle_midi_record(&mut self) {
        if !self.midi_capture.is_recording()
            && self.player.as_ref().is_some_and(|p| p.reconnecting())
        {
            self.status_message = self.tr("audio.wait_record").into();
            return;
        }
        let on_drum_focus =
            self.center_view == CenterView::Session || self.is_pure_drum_track(self.cursor_row);
        if !self.midi_capture.is_recording()
            && !on_drum_focus
            && !self.track_accepts_clips(self.cursor_row)
        {
            self.status_message = "Select a track or open Drums to record MIDI".into();
            return;
        }
        if self.midi_capture.is_recording() {
            let now = self.now_ns();
            self.recording_waiting_count_in = false;
            self.metronome.set_keep_running(false);
            self.metronome.clear_count_in();
            self.midi_capture
                .stop_recording(now, self.timeline.tempo.bpm());
            if self.midi_capture.has_events() {
                self.insert_recorded_midi();
            } else if self.timeline.automation_mode {
                self.status_message = "● Recording stopped · MIDI automation saved on track".into();
            } else {
                self.status_message = "MIDI recording stopped (no notes or controls)".into();
            }
        } else {
            self.all_notes_off();
            self.reset_midi_capture();
            if on_drum_focus {
                self.midi_capture_is_mpc = true;
            }
            self.midi_capture.start_recording();
            let take_loop = self
                .audio_loop
                .filter(|_| !on_drum_focus && !self.midi_overdub && !self.punch_in_out);
            self.midi_capture.set_take_loop(take_loop);
            self.metronome.set_keep_running(true);
            if !self.controller.enabled() {
                let _ = self.controller.set_enabled(true);
            }
            self.focus_midi_instrument();
            let bars = self.metronome.count_in_bars();
            if self.player.is_none() && self.file_playback.is_none() {
                self.recording_waiting_count_in = bars > 0;
                self.publish_track_fx();
                self.pattern_loop_beats = None;
                self.stop_instrument();
                self.request_file_playback_with_count_in(
                    take_loop.map_or_else(|| self.timeline.edit_beat(), |r| r.0),
                    bars,
                );
            } else {
                self.recording_waiting_count_in = false;
                let target_name = if self.center_view == CenterView::Session {
                    "Drums (Stepper/MPC & Arrangement)"
                } else {
                    self.tracks
                        .get(self.cursor_row)
                        .map_or("track", |track| track.name.as_ref())
                };
                self.status_message =
                    format!("● Recording MIDI on {target_name} · press REC / Space to finish");
            }
        }
    }
    pub(super) fn set_coopiano_mics(&mut self, values: [u8; 2]) {
        if !self.instrument.is_coopiano() || values == self.instrument.virtual_mics() {
            return;
        }
        self.instrument.set_virtual_mics(values);
        let id = self.instrument.id();
        if let Some(player) = &self.player
            && player.has_instrument(id)
        {
            for (cc, value) in [(16, values[0]), (17, values[1])] {
                player.send_live_midi(id, MidiMessage::ControlChange { cc, value });
            }
        }
        self.track_revision = self.track_revision.wrapping_add(1);
    }

    pub(super) fn set_piano_param(&mut self, id: ParamId, value: f32) {
        let restart = self.instrument.set_param(id, value);
        let applied = self.instrument.param(id);
        let piano_id = self.instrument.id();
        if let Some(player) = &self.player
            && player.has_instrument(piano_id)
        {
            match piano_params::spec_of(id).applies {
                Applies::Live => {
                    for control in piano_params::controls(id, applied) {
                        match control {
                            crate::instruments::piano_params::Control::Midi(
                                command,
                                data1,
                                data2,
                            ) => {
                                let msg = match command & 0xf0 {
                                    0xb0 => Some(MidiMessage::ControlChange {
                                        cc: data1,
                                        value: data2,
                                    }),
                                    0xc0 => Some(MidiMessage::ProgramChange { program: data1 }),
                                    0xe0 => Some(MidiMessage::PitchBend {
                                        bend: ((i16::from(data2) << 7) | i16::from(data1)) - 8192,
                                    }),
                                    _ => None,
                                };
                                if let Some(msg) = msg {
                                    player.send_live_midi(piano_id, msg);
                                }
                            }
                            crate::instruments::piano_params::Control::MasterVolume(vol) => {
                                player.send_piano_volume(piano_id, vol);
                            }
                        }
                    }
                    if matches!(
                        id,
                        ParamId::FilterEnabled
                            | ParamId::FilterMode
                            | ParamId::Cutoff
                            | ParamId::Resonance
                    ) {
                        player.send_piano_filter(piano_id, self.instrument.filter_settings());
                    }
                }
                Applies::Restart if crate::audio::piano::fluidsynth_available() => match id {
                    ParamId::Polyphony => {
                        player.send_piano_polyphony(piano_id, applied as usize);
                    }
                    ParamId::Effects => {
                        player.send_piano_effects(piano_id, applied >= 0.5);
                    }
                    _ => {}
                },
                _ => {}
            }
        }
        self.track_revision = self.track_revision.wrapping_add(1);
        let spec = piano_params::spec_of(id);
        self.status_message = format!(
            "{} = {}{}",
            spec.label,
            spec.display(self.instrument.param(id)),
            if restart {
                " · applies on next note-on (notes cut)"
            } else if spec.applies == Applies::Restart {
                " · applies when opening the piano"
            } else {
                ""
            }
        );
    }
    pub(super) fn step_soundfont_bank(&mut self, delta: isize) {
        self.all_notes_off();
        match self.instrument.step_bank(delta) {
            Ok(()) => {
                self.track_revision = self.track_revision.wrapping_add(1);
                self.status_message = format!(
                    "Bank: {} ({}/{}) · {}",
                    self.instrument.active_name(),
                    self.instrument.bank_index() + 1,
                    self.instrument.banks().len(),
                    self.instrument.active_credits()
                );
            }
            Err(error) => self.status_message = format!("SoundFont bank: {error}"),
        }
    }
    pub(in crate::ui) fn poll_piano_resources(&mut self, cx: &mut gpui::Context<Self>) {
        if let Some(result) = self.instrument.poll_resources() {
            let active_id = self.instrument.id();
            let playing_bank = result.is_ok()
                && self
                    .player
                    .as_ref()
                    .is_some_and(|p| p.has_instrument(active_id));
            if playing_bank {
                self.publish_routing_edit();
            }
            self.status_message = match result {
                Ok(()) => format!("{} · ready", self.instrument.active_name()),
                Err(error) => format!("Piano: {error}"),
            };
            cx.notify();
        }
        let mut resume_other = false;
        let ids: Vec<_> = self.piano_instances.keys().copied().collect();
        for id in ids {
            let Some(piano) = self.piano_instances.get_mut(&id) else {
                continue;
            };
            if let Some(result) = piano.poll_resources() {
                if result.is_ok()
                    && self
                        .player
                        .as_ref()
                        .is_some_and(|p| p.has_instrument(piano.id()))
                {
                    resume_other = true;
                }
                self.status_message = match result {
                    Ok(()) => format!("{} · ready", piano.active_name()),
                    Err(error) => format!("Piano: {error}"),
                };
                cx.notify();
            }
        }
        if resume_other {
            self.publish_routing_edit();
        }
    }
    pub(super) fn select_soundfont_bank(&mut self, index: usize) {
        self.all_notes_off();
        match self.instrument.select_bank(index) {
            Ok(()) => {
                self.track_revision = self.track_revision.wrapping_add(1);
                self.status_message = format!(
                    "Bank: {} · {}",
                    self.instrument.active_name(),
                    self.instrument.active_credits()
                );
            }
            Err(error) => self.status_message = format!("SoundFont bank: {error}"),
        }
    }
    pub(super) fn step_soundfont_preset(&mut self, delta: isize) {
        self.instrument.step_preset(delta);
        self.track_revision = self.track_revision.wrapping_add(1);
        if let Some(preset) = self
            .instrument
            .presets()
            .get(self.instrument.preset_index())
            .cloned()
        {
            let piano_id = self.instrument.id();
            if let Some(player) = &self.player
                && player.has_instrument(piano_id)
            {
                player.send_live_midi(piano_id, MidiMessage::AllNotesOff);
                player.send_live_midi(
                    piano_id,
                    MidiMessage::ControlChange {
                        cc: 0x00,
                        value: preset.bank,
                    },
                );
                player.send_live_midi(
                    piano_id,
                    MidiMessage::ProgramChange {
                        program: preset.patch,
                    },
                );
            }
            self.status_message = format!(
                "Preset: {:03}:{:03} {} ({}/{})",
                preset.bank,
                preset.patch,
                preset.name,
                self.instrument.preset_index() + 1,
                self.instrument.presets().len()
            );
        }
    }
    pub(super) fn stop_instrument_clips(&mut self) {
        self.vst.stop_clip();
        for vst in self.vst_instances.values() {
            vst.stop_clip();
        }
        self.sampler.stop_clip();
        for sampler in self.sampler_instances.values_mut() {
            sampler.stop_clip();
        }
        self.instrument.stop_clip();
        for piano in self.piano_instances.values_mut() {
            piano.stop_clip();
        }
    }
    pub(super) fn stop_instrument(&mut self) {
        let _ = self.piano_roll.chord_sequence.audition.release();
        self.vst.silence();
        for vst in self.vst_instances.values_mut() {
            vst.silence();
        }
        self.sampler.silence();
        for sampler in self.sampler_instances.values_mut() {
            sampler.silence();
        }
        self.synth.silence();
        for synth in self.synth_instances.values_mut() {
            synth.silence();
        }
        self.instrument.stop();
        for piano in self.piano_instances.values_mut() {
            piano.stop();
        }
    }
    /// Transfers notes held in standalone streams to the shared player when playback starts.
    pub(in crate::ui) fn handoff_held_to_player(&mut self, player: &crate::audio::Player) {
        let mut forward = Vec::new();
        for piano in std::iter::once(&mut self.instrument).chain(self.piano_instances.values_mut())
        {
            let id = piano.id();
            if player.has_instrument(id) {
                for (note, velocity) in piano.handoff_held_notes() {
                    forward.push((id, note, velocity));
                }
            }
        }
        let active_synth_id = self.active_synth_id;
        if player.has_instrument(active_synth_id) {
            for bytes in self.synth.member_messages() {
                player.send_synth_midi(active_synth_id, bytes);
            }
            for (note, velocity) in self.synth.handoff_held_notes() {
                forward.push((active_synth_id, note, velocity));
            }
        }
        for (&id, synth) in &mut self.synth_instances {
            if player.has_instrument(id) {
                for bytes in synth.member_messages() {
                    player.send_synth_midi(id, bytes);
                }
                for (note, velocity) in synth.handoff_held_notes() {
                    forward.push((id, note, velocity));
                }
            }
        }
        let active_sampler_id = self.active_sampler_id;
        if player.has_instrument(active_sampler_id) {
            for (note, velocity) in self.sampler.handoff_held_notes() {
                forward.push((active_sampler_id, note, velocity));
            }
        }
        for (&id, sampler) in &mut self.sampler_instances {
            if player.has_instrument(id) {
                for (note, velocity) in sampler.handoff_held_notes() {
                    forward.push((id, note, velocity));
                }
            }
        }
        for (id, note, velocity) in forward {
            player.send_live_midi(id, MidiMessage::NoteOn { note, velocity });
        }
    }
    /// Loops audition of the selected source. Edits publish a live plan.
    pub(super) fn play_pattern(&mut self) {
        let length = match self.pattern_editor.session.playback_length() {
            Ok(Some(length)) => length,
            Ok(None) => return self.play_audio_from(self.roll_play_start_beat()),
            Err(error) => {
                self.status_message = error;
                return;
            }
        };
        self.tail_player = None;
        self.stop_instrument_clips();
        self.pattern_loop_beats = Some(length.0 as f64 / elevate::musical::time::PPQ as f64);
        self.request_file_playback(self.pattern_play_start_beat());
    }
    pub(in crate::ui) fn transport_active(&self) -> bool {
        self.player.is_some() || self.file_playback.is_some()
    }

    pub(super) fn stop_transport(&mut self) {
        let player = self.player.take();
        if self.pattern_loop_beats.is_none()
            && let Some(player) = &player
        {
            self.timeline.last_stop_beat = Some(player.beat());
        }
        if let Some(player) = &player {
            player.stop_with_tail();
        }
        self.tail_player = player.filter(|p| !p.reconnecting() && !p.failed());
        self.finalize_transport();
    }

    fn finalize_transport(&mut self) {
        let was_recording = self.midi_capture.is_recording();
        let was_audio_recording = self.is_audio_recording();
        self.metronome.set_keep_running(false);
        self.controller.release_all();
        self.piano_roll.unrouted_keys.fill(0);
        self.midi_server.release_all();
        self.audio_feedback.clear_silent_notes();
        self.file_playback = None;
        self.clear_transport_state();
        self.stop_instrument();
        if was_audio_recording {
            self.finish_audio_recording();
        } else if was_recording {
            let now = self.now_ns();
            self.midi_capture
                .stop_recording(now, self.timeline.tempo.bpm());
            if self.midi_capture.has_events() {
                self.insert_recorded_midi();
            } else if self.timeline.automation_mode {
                self.status_message = "● Recording stopped · MIDI automation saved on track".into();
            } else {
                self.status_message = "Recording stopped (no notes or controls)".into();
            }
        } else {
            self.status_message = "Stopped".into();
        }
    }
    pub(super) fn play_audio(&mut self) {
        self.play_audio_from(self.timeline.edit_beat());
    }

    pub(super) fn play_audio_from(&mut self, beat: f64) {
        if self.transport_active() {
            return;
        }
        self.publish_track_fx();
        self.pattern_loop_beats = None;
        self.tail_player = None;
        self.stop_instrument_clips();
        self.request_file_playback(beat);
    }

    /// Render can release only a completed player or a failed device.
    /// An audition ending must never cancel a pending or running mix.
    pub(super) fn finish_playback(&mut self) {
        if self.file_playback.is_some()
            || self
                .player
                .as_ref()
                .is_some_and(|p| !p.finished() && !p.failed())
        {
            return;
        }
        let failed = self.player.as_ref().is_some_and(|player| player.failed());
        if failed && self.pattern_loop_beats.is_none() {
            self.timeline.last_stop_beat = self.player.as_ref().map(|player| player.beat());
        }
        self.player = None;
        if failed {
            self.finalize_transport();
        } else {
            self.clear_transport_state();
        }
    }

    fn clear_transport_state(&mut self) {
        self.metronome.clear_count_in();
        self.recording_waiting_count_in = false;
        self.stop_instrument_clips();
        self.timeline.playhead = None;
        self.pattern_loop_beats = None;
    }

    pub(super) fn change_gain(&mut self, delta: f32) {
        let gain = (self.utility.state().gain + delta).clamp(0.0, 2.0);
        self.apply_utility_action(elevate::devices::utility_slot::UtilityAction::SetGain(gain));
    }
    /// Track fader (`TRACK_UNITY_LEVEL` = 1.0x). Utility is an independent post stage.
    pub(super) fn track_gain(&self, track: usize) -> f32 {
        effective_mix(&self.tracks, &self.track_levels, &self.track_pans, track).gain
    }
    pub(super) fn arrangement_track_mix(&self, index: usize) -> (f32, f32, bool, bool) {
        let track = &self.tracks[index];
        let own = effective_mix(&self.tracks, &self.track_levels, &self.track_pans, index).audible;
        let audible = own
            || (track.kind == TrackKind::Effect && !track.muted)
            || (track.kind == TrackKind::Group
                && !track.muted
                && self
                    .tracks
                    .iter()
                    .any(|child| child.parent == Some(track.id) && child.solo && !child.muted));
        let gain = if audible {
            self.track_levels
                .get(index)
                .copied()
                .unwrap_or(UNITY_LEVEL)
                .clamp(0, 100) as f32
                / UNITY_LEVEL as f32
        } else {
            0.0
        };
        let pan = (self
            .track_pans
            .get(index)
            .copied()
            .unwrap_or(50)
            .clamp(0, 100)
            - 50) as f32
            / 50.0;
        (gain, pan, track.kind != TrackKind::Group || own, audible)
    }
    pub(in crate::ui) fn publish_track_automation(&self, id: elevate::musical::track::TrackId) {
        if let Some(player) = &self.player {
            player.set_track_automation(id, self.compiled_track_automation(id));
        }
    }
    pub(in crate::ui) fn publish_all_automation(&self) {
        if let Some(player) = &self.player {
            for track in &self.tracks {
                player.set_track_automation(track.id, self.compiled_track_automation(track.id));
            }
        }
    }
    fn piano_gain(&self) -> f32 {
        let id = self.instrument.id();
        let track = self
            .tracks
            .iter()
            .position(|t| t.instrument == Some(id))
            .or_else(|| self.timeline.midi_clip.as_ref().map(|c| c.track));
        track.map_or(1.0, |t| self.track_gain(t))
    }
    /// Pushes each track's gain to active streams (`Volume` reads the atomic per block).
    pub(super) fn apply_track_gains(&mut self) {
        if let Some(track) = self.sampler_track() {
            self.sampler.mix(
                self.sampler_gain(track),
                self.track_pan(track),
                self.track_fx_gain(track),
            );
        }
        if let Some(track) = self.synth_track() {
            self.synth.mix(
                self.track_gain(track),
                self.track_pan(track),
                self.track_fx_gain(track),
            );
        }
        let synth_mix: Vec<_> = self
            .synth_instances
            .keys()
            .filter_map(|id| {
                self.tracks
                    .iter()
                    .position(|track| track.instrument == Some(*id))
                    .map(|index| {
                        (
                            *id,
                            self.track_gain(index),
                            self.track_pan(index),
                            self.track_fx_gain(index),
                        )
                    })
            })
            .collect();
        for (id, gain, pan, fx) in synth_mix {
            if let Some(synth) = self.synth_instances.get(&id) {
                synth.mix(gain, pan, fx);
            }
        }
        if let Some(player) = &self.player {
            for (index, track) in self.tracks.iter().enumerate() {
                let (gain, pan, source_audible, audible) = self.arrangement_track_mix(index);
                player.set_gain(track.id, gain);
                player.set_pan(track.id, pan);
                player.set_source_audible(track.id, source_audible);
                player.set_audible(track.id, audible);
            }
        }
        self.instrument.set_gain(self.piano_gain());
        self.instrument.set_pan(self.piano_pan());
        let piano_mix: Vec<_> = self
            .piano_instances
            .keys()
            .filter_map(|id| {
                self.tracks
                    .iter()
                    .position(|track| track.instrument == Some(*id))
                    .map(|index| (*id, self.track_gain(index), self.track_pan(index)))
            })
            .collect();
        for (id, gain, pan) in piano_mix {
            if let Some(piano) = self.piano_instances.get_mut(&id) {
                piano.set_gain(gain);
                piano.set_pan(pan);
            }
        }
        self.publish_track_fx();
    }

    pub(in crate::ui) fn track_pan(&self, index: usize) -> f32 {
        effective_mix(&self.tracks, &self.track_levels, &self.track_pans, index).pan
    }
    fn piano_pan(&self) -> f32 {
        let Some(track) = self.instrument_track() else {
            return 0.0;
        };
        self.track_pan(track)
    }
    pub(super) fn toggle_bypass(&mut self) {
        self.apply_utility_action(elevate::devices::utility_slot::UtilityAction::ToggleBypass);
    }

    fn try_overdub_into_track(
        &mut self,
        target_track: usize,
        recorded: &elevate::musical::clip::MidiClip,
    ) -> Option<String> {
        let ticks_per_bar = self.timeline.meter.ticks_per_bar().max(1);
        let overlaps = |candidate: &elevate::musical::clip::MidiClip| {
            candidate.track == target_track
                && !candidate.props.locked
                && candidate.start_beat < recorded.end_beat() + 0.25
                && candidate.end_beat() + 0.25 > recorded.start_beat
        };
        if let Some(active) = self.timeline.midi_clip.as_ref().filter(|c| overlaps(c))
            && let Some(merged) = merge_midi_clip_overdub(active, recorded, ticks_per_bar)
        {
            let name = merged.name.clone();
            self.timeline.selected_midi = vec![merged.id];
            self.timeline.midi_clip = Some(merged);
            if self.piano_roll.open {
                self.open_piano_roll();
            }
            return Some(name);
        }
        let idx = self.timeline.other_midi_clips.iter().rposition(overlaps)?;
        let merged = merge_midi_clip_overdub(
            &self.timeline.other_midi_clips[idx],
            recorded,
            ticks_per_bar,
        )?;
        let name = merged.name.clone();
        self.timeline.other_midi_clips.remove(idx);
        self.timeline.insert_midi_clip(merged);
        if self.piano_roll.open {
            self.open_piano_roll();
        }
        Some(name)
    }
}

fn clear_mix_flags(
    tracks: &mut [elevate::musical::track::Track],
    kit: &mut elevate::musical::drums::DrumKit,
    solo: bool,
) -> usize {
    let mut cleared = 0usize;
    for track in tracks {
        let flag = if solo {
            &mut track.solo
        } else {
            &mut track.muted
        };
        if *flag {
            *flag = false;
            cleared += 1;
        }
    }
    for piece in &mut kit.pieces {
        let flag = if solo {
            &mut piece.mix.solo
        } else {
            &mut piece.mix.muted
        };
        if *flag {
            *flag = false;
            cleared += 1;
        }
    }
    let bus_flag = if solo {
        &mut kit.bus.solo
    } else {
        &mut kit.bus.muted
    };
    if *bus_flag {
        *bus_flag = false;
        cleared += 1;
    }
    cleared
}

/// Merges `recorded` notes & controls into `existing` at beat-aligned offsets, expanding length if needed.
pub(in crate::ui) fn merge_midi_clip_overdub(
    existing: &elevate::musical::clip::MidiClip,
    recorded: &elevate::musical::clip::MidiClip,
    ticks_per_bar: i64,
) -> Option<elevate::musical::clip::MidiClip> {
    use elevate::musical::time::{PPQ, Tick};
    if existing.props.locked {
        return None;
    }
    let bar = ticks_per_bar.max(PPQ);
    let content_origin = existing.start_beat - existing.trim_start;
    let new_origin = content_origin.min(recorded.start_beat);
    let shift_existing = ((content_origin - new_origin) * PPQ as f64)
        .round()
        .max(0.0) as i64;
    let shift_recorded = ((recorded.start_beat - new_origin) * PPQ as f64)
        .round()
        .max(0.0) as i64;

    let mut pattern = if shift_existing == 0 {
        existing.pattern.clone()
    } else {
        let needed_existing = existing.pattern.length().0.saturating_add(shift_existing);
        let shifted_len = Tick(((needed_existing + bar - 1) / bar).max(1) * bar);
        let shifted_notes: Vec<_> = existing
            .pattern
            .notes()
            .iter()
            .cloned()
            .map(|mut note| {
                note.start = Tick(note.start.0 + shift_existing);
                note
            })
            .collect();
        let mut resized = existing.pattern.clone();
        resized.resize(shifted_len).ok()?;
        let mut pat = resized
            .with_notes(shifted_notes, existing.pattern.next_id())
            .ok()?;
        let shifted_controls: Vec<_> = existing
            .pattern
            .controls()
            .points()
            .iter()
            .cloned()
            .map(|mut pt| {
                pt.at = Tick(pt.at.0 + shift_existing);
                pt
            })
            .collect();
        let next_ctrl_id = shifted_controls
            .iter()
            .map(|p| p.id)
            .max()
            .unwrap_or(0)
            .saturating_add(1);
        let _ = pat.restore_controls(shifted_controls, next_ctrl_id);
        pat
    };

    let rec_max_note = recorded
        .pattern
        .notes()
        .iter()
        .map(|n| n.start.0 + n.duration.0 + shift_recorded)
        .max()
        .unwrap_or(0);
    let rec_max_ctrl = recorded
        .pattern
        .controls()
        .points()
        .iter()
        .map(|p| p.at.0 + 1 + shift_recorded)
        .max()
        .unwrap_or(0);
    let required_end = pattern
        .length()
        .0
        .max(rec_max_note)
        .max(rec_max_ctrl)
        .max(recorded.pattern.length().0 + shift_recorded);
    let target_len = Tick(((required_end + bar - 1) / bar).max(1) * bar);
    if target_len > pattern.length() {
        let _ = pattern.resize(target_len);
    }

    for note in recorded.pattern.notes() {
        let _ = pattern.add_note_copy(
            note,
            Tick(note.start.0 + shift_recorded),
            note.duration,
            note.instrument,
        );
    }
    for pt in recorded.pattern.controls().points() {
        let _ = pattern.set_control(pt.lane, Tick(pt.at.0 + shift_recorded), pt.value);
    }

    let mut out = existing.clone();
    out.start_beat = new_origin.max(0.0);
    out.trim_start = if shift_existing > 0 {
        0.0
    } else {
        existing.trim_start
    };
    if let Some(len) = out.trim_len {
        let needed_beats = (required_end as f64 / PPQ as f64) - out.trim_start;
        if needed_beats > len {
            out.trim_len = None;
        }
    }
    out.replace_pattern(pattern);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::{clear_mix_flags, merge_midi_clip_overdub};
    use elevate::musical::{
        automation::ControlLane,
        clip::MidiClip,
        drums::DrumKit,
        model::{InstrumentId, Pattern},
        time::{PPQ, Tick},
        track::{Track, TrackKind},
    };

    #[test]
    fn overdub_merge_combines_notes_preserves_ids_and_extends_bounds() {
        let inst = InstrumentId(10);
        let mut base_pat = Pattern::new(Tick(4 * PPQ)).unwrap();
        let orig_id = base_pat
            .add_note(inst, Tick(0), Tick(PPQ), 60, 100)
            .unwrap();
        let existing = MidiClip::new("Chords", 0, 4.0, base_pat);

        let mut rec_pat = Pattern::new(Tick(4 * PPQ)).unwrap();
        rec_pat
            .add_note(inst, Tick(PPQ), Tick(PPQ), 64, 110)
            .unwrap();
        rec_pat
            .set_control(ControlLane::Cc(1), Tick(2 * PPQ), 90)
            .unwrap();
        let recorded = MidiClip::new("Rec", 0, 6.0, rec_pat);

        let merged = merge_midi_clip_overdub(&existing, &recorded, 4 * PPQ).expect("merged");
        assert_eq!(merged.id, existing.id);
        assert_eq!(merged.start_beat, 4.0);
        assert_eq!(merged.pattern.notes().len(), 2);
        assert!(
            merged
                .pattern
                .notes()
                .iter()
                .any(|n| n.id == orig_id && n.pitch == 60)
        );
        assert!(
            merged
                .pattern
                .notes()
                .iter()
                .any(|n| n.pitch == 64 && n.start == Tick(3 * PPQ))
        );
        assert_eq!(merged.pattern.controls().points().len(), 1);

        // Recording starting earlier shifts existing notes forward without dropping them.
        let mut earlier_pat = Pattern::new(Tick(2 * PPQ)).unwrap();
        earlier_pat
            .add_note(inst, Tick(0), Tick(PPQ), 55, 95)
            .unwrap();
        let earlier = MidiClip::new("Early", 0, 2.0, earlier_pat);
        let merged_earlier = merge_midi_clip_overdub(&existing, &earlier, 4 * PPQ).expect("early");
        assert_eq!(merged_earlier.start_beat, 2.0);
        assert!(
            merged_earlier
                .pattern
                .notes()
                .iter()
                .any(|n| n.id == orig_id && n.start == Tick(2 * PPQ))
        );
        assert!(
            merged_earlier
                .pattern
                .notes()
                .iter()
                .any(|n| n.pitch == 55 && n.start == Tick(0))
        );
    }

    #[test]
    fn clear_mix_flags_resets_both_tracks_and_drum_kit() {
        let mut t1 = Track::new("Bass", TrackKind::Synth);
        t1.solo = true;
        t1.muted = true;
        let mut tracks = vec![t1];
        let mut kit = DrumKit::default();
        kit.add_sample("/tmp/kick.wav".into()).unwrap();
        kit.pieces[0].mix.solo = true;
        kit.bus.muted = true;

        assert_eq!(clear_mix_flags(&mut tracks, &mut kit, true), 2);
        assert!(!tracks[0].solo && !kit.pieces[0].mix.solo);
        assert!(tracks[0].muted && kit.bus.muted);
        assert_eq!(clear_mix_flags(&mut tracks, &mut kit, false), 2);
        assert!(!tracks[0].muted && !kit.bus.muted);
    }
}
