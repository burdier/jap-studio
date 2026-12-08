//! Prepared instrument voice: MIDI state and pattern without owning a CPAL stream.
use super::{InstrumentState, NoteCommand, SynthBackend, plan::render_plan_block};
use crate::audio::vst3::{SharedInstrument, TransportContext};
use elevate::musical::model::InstrumentId;
use elevate::musical::scheduler::PreparedPattern;
use elevate::musical::{
    arrangement_midi::PreparedMidiArrangement, midi::MidiMessage, time::FrameWindow,
};
use std::sync::{Arc, atomic::Ordering};

pub(super) struct InstrumentVoice {
    synth: SynthBackend,
    plan: Option<(Arc<PreparedPattern>, u64, bool, u64)>,
    channel: u8,
}

impl InstrumentVoice {
    pub fn new(synth: SynthBackend) -> Self {
        Self {
            synth,
            plan: None,
            channel: 0,
        }
    }

    pub fn command(&mut self, command: NoteCommand) {
        match command {
            NoteCommand::Channel(value) => {
                self.synth.panic();
                self.channel = value;
            }
            NoteCommand::SamplerControl(cc, value) => match &mut self.synth {
                SynthBackend::Sampler(sampler) => sampler.control(cc, value),
                SynthBackend::NativeSynth(synth) => synth.control(cc, value),
                _ => {}
            },
            NoteCommand::SynthControl(id, value) => {
                if let SynthBackend::NativeSynth(synth) = &mut self.synth {
                    synth.control_param(id, value);
                }
            }
            NoteCommand::SynthWavetable { slot, table } => {
                if let SynthBackend::NativeSynth(synth) = &mut self.synth {
                    synth.set_custom_wavetable(slot, table);
                }
            }
            NoteCommand::On { note, velocity } => {
                self.synth.midi(0x90 | self.channel, note, velocity);
            }
            NoteCommand::Off { note } => self.synth.midi(0x80 | self.channel, note, 0),
            NoteCommand::AllOff => self.synth.panic(),
            NoteCommand::Midi {
                command,
                data1,
                data2,
            } => {
                self.synth
                    .midi((command & 0xf0) | self.channel, data1, data2);
            }
            NoteCommand::MasterVolume(volume) => self.synth.set_master_volume(volume),
            NoteCommand::Polyphony(polyphony) => self.synth.set_polyphony(polyphony),
            NoteCommand::Effects(enabled) => self.synth.set_effects(enabled),
            NoteCommand::PlayPlan {
                plan,
                start_frame,
                looped,
            } => {
                self.synth.panic();
                self.plan = Some((plan, start_frame, looped, 0));
            }
            NoteCommand::StopPlan => {
                if self.plan.take().is_some() {
                    self.synth.panic();
                }
            }
            NoteCommand::Filter(_) => {}
        }
    }

    pub fn render(
        &mut self,
        left: &mut [f32],
        right: &mut [f32],
        state: &InstrumentState,
        time: Option<TransportContext>,
    ) {
        self.render_params(left, right, state, time, &[]);
    }

    pub fn render_params(
        &mut self,
        left: &mut [f32],
        right: &mut [f32],
        state: &InstrumentState,
        time: Option<TransportContext>,
        params: &[(u32, f64)],
    ) {
        if let Some((plan, position, looped, cycle)) = self.plan.as_mut() {
            let finished = render_plan_block(
                &mut self.synth,
                plan,
                position,
                *looped,
                self.channel,
                cycle,
                left,
                right,
            );
            state.plan_frame.store(*position, Ordering::Relaxed);
            if finished {
                self.plan = None;
                state.plan_playing.store(false, Ordering::Relaxed);
                state.plan_finished.store(true, Ordering::Relaxed);
            }
        } else {
            self.synth.render_timed_params(left, right, time, params);
        }
    }

    pub fn failed(&self) -> bool {
        self.synth.failed()
    }
}

/// Voices prepared outside the callback, identified by instance.
/// Does not open devices; the common engine can render them in its own block.
pub(super) struct PreparedVoices {
    voices: Vec<(InstrumentId, InstrumentVoice, Arc<InstrumentState>)>,
    last_end: Option<u64>,
}

#[derive(Clone)]
pub(crate) enum LiveControl {
    SynthParam(u16, f32),
    SynthWavetable {
        slot: u8,
        table: Option<Arc<elevate::devices::synth::CustomWavetable>>,
    },
    SamplerControl(u8, f32),
    PianoFilter(elevate::devices::filter::FilterSettings),
    PianoVolume(f32),
    PianoPolyphony(usize),
    PianoEffects(bool),
}

#[derive(Clone)]
pub(crate) enum VoiceSource {
    Piano(super::PianoSnapshot),
    Sampler(crate::audio::sampler::SamplerSnapshot),
    Synth(elevate::devices::synth::SynthParams),
    Vst(Arc<SharedInstrument>),
}

/// One instance per track, prepared by the worker before publishing the Mix.
pub(crate) struct PreparedArrangementVoice {
    id: InstrumentId,
    voices: PreparedVoices,
    filter: Option<super::filter::StereoFilter>,
    filter_settings: elevate::devices::filter::FilterSettings,
    parallel_safe: bool,
}

impl PreparedArrangementVoice {
    pub fn parallel_safe(&self) -> bool {
        self.parallel_safe
    }

    pub fn prepare(id: InstrumentId, source: VoiceSource, rate: u32) -> Result<Self, String> {
        let mut filter_settings = elevate::devices::filter::FilterSettings::default();
        let (backend, filter) = match source {
            VoiceSource::Piano(snapshot) => {
                filter_settings = snapshot.filter;
                let filter = super::filter::StereoFilter::new(rate, snapshot.filter);
                let font = super::load_soundfont(&snapshot.path)?;
                let mut synth = SynthBackend::new(&snapshot.path, &font, rate, snapshot.settings)?;
                synth.set_master_volume(snapshot.master_volume);
                for (command, a, b) in snapshot.midi {
                    synth.midi(command, a, b);
                }
                (synth, Some(filter))
            }
            VoiceSource::Sampler(snapshot) => (
                SynthBackend::Sampler(crate::audio::sampler::SfizzEngine::prepare(snapshot, rate)?),
                None,
            ),
            VoiceSource::Synth(params) => (
                SynthBackend::NativeSynth(Box::new(crate::audio::synth::NativeSynthEngine::new(
                    params, rate,
                ))),
                None,
            ),
            VoiceSource::Vst(shared) => {
                if shared.rate != rate {
                    return Err("Output sample rate changed; reload the VST3 instrument".into());
                }
                (
                    SynthBackend::Vst(crate::audio::vst3::InstrumentVoice::arrangement(shared)),
                    None,
                )
            }
        };
        // `libfluidsynth` shares global C state across instances; its tracks run serially.
        let parallel_safe = !matches!(backend, SynthBackend::Fluid(_));
        let mut voices = PreparedVoices::new();
        voices
            .insert(
                id,
                backend,
                Arc::new(InstrumentState::new(1.0, Default::default(), 0.0, 1.0)),
            )
            .map_err(|_| "Duplicate instrument ID")?;
        Ok(Self {
            id,
            voices,
            filter,
            filter_settings,
            parallel_safe,
        })
    }

    pub fn id(&self) -> InstrumentId {
        self.id
    }

    pub fn live_control(
        &mut self,
        control: LiveControl,
    ) -> Option<Arc<elevate::devices::synth::CustomWavetable>> {
        match control {
            LiveControl::SynthParam(param_id, value) => {
                if let Some((_, voice, _)) = self
                    .voices
                    .voices
                    .iter_mut()
                    .find(|(key, _, _)| *key == self.id)
                    && let SynthBackend::NativeSynth(synth) = &mut voice.synth
                {
                    synth.control_param(param_id, value);
                }
                None
            }
            LiveControl::SynthWavetable { slot, table } => {
                if let Some((_, voice, _)) = self
                    .voices
                    .voices
                    .iter_mut()
                    .find(|(key, _, _)| *key == self.id)
                    && let SynthBackend::NativeSynth(synth) = &mut voice.synth
                {
                    return synth.replace_custom_wavetable(slot, table);
                }
                table
            }
            LiveControl::SamplerControl(cc, value) => {
                self.voices
                    .command(self.id, NoteCommand::SamplerControl(cc, value));
                None
            }
            LiveControl::PianoFilter(settings) => {
                self.filter_settings = settings;
                if let Some(filter) = &mut self.filter {
                    filter.set(settings);
                }
                None
            }
            LiveControl::PianoVolume(volume) => {
                self.voices
                    .command(self.id, NoteCommand::MasterVolume(volume));
                None
            }
            LiveControl::PianoPolyphony(polyphony) => {
                self.voices
                    .command(self.id, NoteCommand::Polyphony(polyphony));
                None
            }
            LiveControl::PianoEffects(enabled) => {
                self.voices.command(self.id, NoteCommand::Effects(enabled));
                None
            }
        }
    }

    pub fn live_midi(&mut self, message: MidiMessage) {
        let command = match message {
            MidiMessage::NoteOn { note, velocity } => NoteCommand::On { note, velocity },
            MidiMessage::NoteOff { note } => NoteCommand::Off { note },
            MidiMessage::ControlChange { cc, value } => NoteCommand::Midi {
                command: 0xb0,
                data1: cc,
                data2: value,
            },
            MidiMessage::PitchBend { bend } => {
                let value = (i32::from(bend) + 8192).clamp(0, 16383) as u16;
                NoteCommand::Midi {
                    command: 0xe0,
                    data1: (value & 127) as u8,
                    data2: (value >> 7) as u8,
                }
            }
            MidiMessage::ProgramChange { program } => NoteCommand::Midi {
                command: 0xc0,
                data1: program,
                data2: 0,
            },
            MidiMessage::AllNotesOff => NoteCommand::AllOff,
        };
        self.voices.command(self.id, command);
    }

    pub fn render_timed(
        &mut self,
        plan: &PreparedMidiArrangement,
        at: u64,
        output: &mut [[f32; 2]],
        time: Option<TransportContext>,
    ) {
        self.render_timed_params(plan, at, output, time, &[]);
    }

    fn apply_piano_filter_params(&mut self, params: &[(u32, f64)]) {
        if self.filter.is_none() || params.is_empty() {
            return;
        }
        let mut settings = self.filter_settings;
        let mut changed = false;
        let mut explicit_enable = false;
        for &(id, norm) in params {
            let n = (norm as f32).clamp(0.0, 1.0);
            match id {
                14 => {
                    settings.enabled = n >= 0.5;
                    explicit_enable = true;
                    changed = true;
                }
                15 => {
                    settings.mode = match (n * 2.0).round() as u8 {
                        1 => elevate::devices::filter::FilterMode::HighPass,
                        2 => elevate::devices::filter::FilterMode::BandPass,
                        _ => elevate::devices::filter::FilterMode::LowPass,
                    };
                    changed = true;
                }
                16 => {
                    settings.cutoff = 20.0 * (20_000.0_f32 / 20.0).powf(n);
                    if !explicit_enable {
                        settings.enabled = true;
                    }
                    changed = true;
                }
                17 => {
                    settings.resonance = 0.5 + n * 9.5;
                    if !explicit_enable {
                        settings.enabled = true;
                    }
                    changed = true;
                }
                _ => {}
            }
        }
        if changed && let Some(filter) = &mut self.filter {
            self.filter_settings = settings;
            filter.set(settings);
        }
    }

    pub fn render_timed_params(
        &mut self,
        plan: &PreparedMidiArrangement,
        at: u64,
        output: &mut [[f32; 2]],
        time: Option<TransportContext>,
        params: &[(u32, f64)],
    ) {
        self.voices
            .render_arrangement_timed_params(plan, at, output, time, params);
        self.apply_piano_filter_params(params);
        if let Some(filter) = &mut self.filter {
            filter.process(output);
        }
    }

    /// Continues export tails without reading events past the chosen range.
    pub fn render_tail(&mut self, output: &mut [[f32; 2]]) {
        self.render_tail_timed(output, None);
    }

    pub fn render_tail_timed(&mut self, output: &mut [[f32; 2]], time: Option<TransportContext>) {
        self.render_tail_timed_params(output, time, &[]);
    }

    pub fn render_tail_timed_params(
        &mut self,
        output: &mut [[f32; 2]],
        time: Option<TransportContext>,
        params: &[(u32, f64)],
    ) {
        self.voices.render_timed_params(output, time, params);
        self.apply_piano_filter_params(params);
        if let Some(filter) = &mut self.filter {
            filter.process(output);
        }
    }

    pub fn change_note(
        &mut self,
        routed: elevate::musical::arrangement_midi::ArrangementEvent,
        reserved: u16,
    ) {
        if let Some((_, voice, _)) = self
            .voices
            .voices
            .iter_mut()
            .find(|(id, _, _)| *id == routed.instrument)
        {
            voice
                .synth
                .scheduled(routed.channel, routed.event, 0, reserved);
        }
    }

    pub fn finish_input(&mut self) {
        for (_, voice, _) in &mut self.voices.voices {
            for channel in 0..16 {
                voice.synth.midi(0xb0 | channel, 64, 0);
            }
            voice.synth.note_off_all();
        }
    }
}

impl PreparedVoices {
    pub fn new() -> Self {
        Self {
            voices: Vec::new(),
            last_end: None,
        }
    }

    /// Transfers an already prepared backend. Rejects duplicate IDs without altering the set.
    pub fn insert(
        &mut self,
        id: InstrumentId,
        synth: SynthBackend,
        state: Arc<InstrumentState>,
    ) -> Result<(), SynthBackend> {
        if self.voices.len() >= 256 || self.voices.iter().any(|(existing, _, _)| *existing == id) {
            return Err(synth);
        }
        self.voices.push((id, InstrumentVoice::new(synth), state));
        Ok(())
    }

    pub fn command(&mut self, id: InstrumentId, command: NoteCommand) -> bool {
        let Some((_, voice, _)) = self.voices.iter_mut().find(|(key, _, _)| *key == id) else {
            return false;
        };
        voice.command(command);
        true
    }

    /// Sums in floating point; scratch buffers live on the stack, never heap-allocated per block.
    pub fn render(&mut self, output: &mut [[f32; 2]]) {
        self.render_timed(output, None);
    }
    fn render_timed(&mut self, output: &mut [[f32; 2]], time: Option<TransportContext>) {
        self.render_timed_params(output, time, &[]);
    }
    fn render_timed_params(
        &mut self,
        output: &mut [[f32; 2]],
        time: Option<TransportContext>,
        params: &[(u32, f64)],
    ) {
        for (index, chunk) in output.chunks_mut(512).enumerate() {
            chunk.fill([0.0; 2]);
            for (_, voice, state) in &mut self.voices {
                let mut left = [0.0; 512];
                let mut right = [0.0; 512];
                voice.render_params(
                    &mut left[..chunk.len()],
                    &mut right[..chunk.len()],
                    state,
                    time.map(|time| time.offset(index * 512)),
                    params,
                );
                if voice.failed() {
                    state.failed.store(true, Ordering::Relaxed);
                }
                for (frame, (l, r)) in chunk.iter_mut().zip(left.iter().zip(right.iter())) {
                    frame[0] += l;
                    frame[1] += r;
                }
            }
        }
    }

    /// Renders absolute events from all clips. Segments between events share the
    /// transport frame; no event shifts with the block size.
    #[cfg(test)]
    pub fn render_arrangement(
        &mut self,
        plan: &PreparedMidiArrangement,
        position: u64,
        output: &mut [[f32; 2]],
    ) {
        self.render_arrangement_timed_params(plan, position, output, None, &[]);
    }
    pub fn render_arrangement_timed_params(
        &mut self,
        plan: &PreparedMidiArrangement,
        position: u64,
        output: &mut [[f32; 2]],
        time: Option<TransportContext>,
        params: &[(u32, f64)],
    ) {
        let jumped = self.last_end != Some(position);
        if self.last_end.is_some_and(|end| end != position) {
            for (_, voice, _) in &mut self.voices {
                voice.command(NoteCommand::AllOff);
            }
        }
        if jumped && position > 0 {
            for routed in plan.chased_notes_at(position) {
                if let Some((_, voice, _)) = self
                    .voices
                    .iter_mut()
                    .find(|(id, _, _)| *id == routed.instrument)
                {
                    voice.synth.scheduled(
                        routed.channel,
                        routed.event,
                        0,
                        if routed.event.initial_pitch_cents.is_some() {
                            plan.conventional_channels(routed.instrument)
                        } else {
                            0
                        },
                    );
                }
            }
        }
        for (index, block) in output.chunks_mut(512).enumerate() {
            let at = position.saturating_add(index as u64 * 512);
            let Ok(window) = FrameWindow::new(at, block.len() as u32) else {
                block.fill([0.0; 2]);
                break;
            };
            let mut written = 0;
            for routed in plan.events_in(window) {
                let offset = routed.event.sample_offset as usize;
                if offset > written {
                    self.render_timed_params(
                        &mut block[written..offset],
                        time.map(|time| time.offset(index * 512 + written)),
                        params,
                    );
                    written = offset;
                }
                if let Some((_, voice, _)) = self
                    .voices
                    .iter_mut()
                    .find(|(id, _, _)| *id == routed.instrument)
                {
                    voice.synth.scheduled(
                        routed.channel,
                        routed.event,
                        0,
                        if routed.event.initial_pitch_cents.is_some() {
                            plan.conventional_channels(routed.instrument)
                        } else {
                            0
                        },
                    );
                }
            }
            if written < block.len() {
                self.render_timed_params(
                    &mut block[written..],
                    time.map(|time| time.offset(index * 512 + written)),
                    params,
                );
            }
        }
        self.last_end = position.checked_add(output.len() as u64);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use elevate::musical::{
        clip::MidiClip,
        model::Pattern,
        time::{PPQ, Tick},
        track::DEMO_TRACKS,
    };
    use rustysynth::{Synthesizer, SynthesizerSettings};

    fn synth(font: &Arc<rustysynth::SoundFont>) -> SynthBackend {
        let settings = SynthesizerSettings::new(48_000);
        SynthBackend::Rusty(Synthesizer::new(font, &settings).unwrap())
    }

    fn add(set: &mut PreparedVoices, id: InstrumentId, font: &Arc<rustysynth::SoundFont>) {
        assert!(
            set.insert(
                id,
                synth(font),
                Arc::new(InstrumentState::new(1.0, Default::default(), 0.0, 1.0)),
            )
            .is_ok()
        );
    }

    #[test]
    fn two_instances_keep_notes_separate_and_mix_as_their_sum() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("assets/soundfonts/UprightPianoKW-20220221.sf2");
        let font = super::super::load_soundfont(&path).unwrap();
        let a = InstrumentId(41);
        let b = InstrumentId(42);
        let mut together = PreparedVoices::new();
        let mut only_a = PreparedVoices::new();
        let mut only_b = PreparedVoices::new();
        add(&mut together, a, &font);
        add(&mut together, b, &font);
        add(&mut only_a, a, &font);
        add(&mut only_b, b, &font);
        assert!(
            together
                .insert(
                    a,
                    synth(&font),
                    Arc::new(InstrumentState::new(1.0, Default::default(), 0.0, 1.0))
                )
                .is_err()
        );
        assert!(!together.command(InstrumentId(99), NoteCommand::AllOff));
        for set in [&mut together, &mut only_a] {
            assert!(set.command(
                a,
                NoteCommand::On {
                    note: 60,
                    velocity: 100
                }
            ));
        }
        for set in [&mut together, &mut only_b] {
            assert!(set.command(b, NoteCommand::MasterVolume(0.35)));
            assert!(set.command(
                b,
                NoteCommand::On {
                    note: 67,
                    velocity: 88
                }
            ));
        }
        for pass in 0..2 {
            if pass == 1 {
                assert!(together.command(a, NoteCommand::Off { note: 60 }));
                assert!(only_a.command(a, NoteCommand::Off { note: 60 }));
            }
            let mut mixed = [[0.0; 2]; 256];
            let mut left = [[0.0; 2]; 256];
            let mut right = [[0.0; 2]; 256];
            together.render(&mut mixed);
            only_a.render(&mut left);
            only_b.render(&mut right);
            assert!(right.iter().any(|frame| frame[0].abs() > 0.00001));
            for ((both, a), b) in mixed.iter().zip(&left).zip(&right) {
                assert!((both[0] - a[0] - b[0]).abs() < 0.00001);
                assert!((both[1] - a[1] - b[1]).abs() < 0.00001);
            }
        }
    }

    #[test]
    fn arrangement_events_drive_two_voices_independently_of_block_size() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("assets/soundfonts/UprightPianoKW-20220221.sf2");
        let font = super::super::load_soundfont(&path).unwrap();
        let mut tracks = DEMO_TRACKS;
        tracks[0].instrument = Some(InstrumentId(41));
        tracks[1].instrument = Some(InstrumentId(42));
        let mut first = Pattern::new(Tick(PPQ)).unwrap();
        first
            .add_note(InstrumentId(41), Tick(0), Tick(4), 60, 100)
            .unwrap();
        let mut second = Pattern::new(Tick(PPQ)).unwrap();
        second
            .add_note(InstrumentId(42), Tick(1), Tick(4), 67, 90)
            .unwrap();
        let clips = [
            MidiClip::new("A", 0, 0.0, first),
            MidiClip::new("B", 1, 0.0, second),
        ];
        let plan = PreparedMidiArrangement::compile(&clips, &tracks, 48_000, 120.0).unwrap();
        let make = || {
            let mut set = PreparedVoices::new();
            add(&mut set, InstrumentId(41), &font);
            add(&mut set, InstrumentId(42), &font);
            set
        };
        let mut whole = make();
        let mut split = make();
        let mut a = [[0.0; 2]; 256];
        let mut b = a;
        whole.render_arrangement(&plan, 0, &mut a);
        for (index, block) in b.chunks_mut(13).enumerate() {
            split.render_arrangement(&plan, (index * 13) as u64, block);
        }
        assert!(a.iter().any(|frame| frame[0].abs() > 0.00001));
        for (x, y) in a.iter().zip(b) {
            assert!((x[0] - y[0]).abs() < 0.0001);
            assert!((x[1] - y[1]).abs() < 0.0001);
        }
    }

    #[test]
    fn arrangement_voice_applies_live_synth_params_and_returns_replaced_wavetable() {
        use elevate::devices::synth::{
            CUSTOM_WT_FRAMES, CUSTOM_WT_SIZE, CustomWavetable, SynthParams, param,
        };
        let params = SynthParams::default();
        let mut voice =
            PreparedArrangementVoice::prepare(InstrumentId(4), VoiceSource::Synth(params), 48_000)
                .unwrap();
        let wt_a = Arc::new(CustomWavetable::new(
            "wt-a".into(),
            [[0.25; CUSTOM_WT_SIZE]; CUSTOM_WT_FRAMES],
        ));
        let wt_b = Arc::new(CustomWavetable::new(
            "wt-b".into(),
            [[0.5; CUSTOM_WT_SIZE]; CUSTOM_WT_FRAMES],
        ));
        assert!(
            voice
                .live_control(LiveControl::SynthWavetable {
                    slot: 0,
                    table: Some(wt_a.clone()),
                })
                .is_none()
        );
        let retired = voice
            .live_control(LiveControl::SynthWavetable {
                slot: 0,
                table: Some(wt_b.clone()),
            })
            .expect("old custom wavetable must be retired off-RT");
        assert!(Arc::ptr_eq(&retired, &wt_a));
        assert!(
            voice
                .live_control(LiveControl::SynthParam(param::TONE, 0.75))
                .is_none()
        );
        if let SynthBackend::NativeSynth(synth) = &voice.voices.voices[0].1.synth {
            assert!((synth.params().get_param(param::TONE) - 0.75).abs() < 1e-5);
            assert!(
                synth
                    .params()
                    .custom_wt_a
                    .as_ref()
                    .is_some_and(|w| Arc::ptr_eq(w, &wt_b))
            );
        } else {
            panic!("expected native synth backend");
        }
    }
}
