//! Synthesis engine shared by live audition and offline rendering. No output device.
use super::{PianoSettings, fluidsynth::FluidEngine};
use rustysynth::{SoundFont, Synthesizer, SynthesizerSettings};
use std::{path::Path, sync::Arc};

pub(crate) enum SynthBackend {
    Vst(crate::audio::vst3::InstrumentVoice),
    Sampler(crate::audio::sampler::SfizzEngine),
    NativeSynth(Box<crate::audio::synth::NativeSynthEngine>),
    Coopiano(super::coopiano::Coopiano),
    Fluid(FluidEngine),
    Rusty(Synthesizer),
}

impl SynthBackend {
    // Apply before the first NoteOn. In particular, moving the action for
    // una corda after the hammer struck would miss the whole attack.
    pub(super) fn automate_pedals(&mut self, params: &[(u32, f64)]) {
        let Self::Coopiano(p) = self else {
            return;
        };
        for &(id, norm) in params {
            let cc = match id {
                7 => 64,
                18 => 66,
                19 => 67,
                _ => continue,
            };
            if !norm.is_finite() {
                continue;
            }
            let value = (norm.clamp(0., 1.) * 127.).round() as u8;
            for channel in 0..16 {
                p.automated_pedal(channel, cc, value);
            }
        }
    }

    pub fn scheduled(
        &mut self,
        channel: u8,
        event: elevate::musical::scheduler::ScheduledEvent,
        cycle: u64,
        reserved: u16,
    ) {
        use elevate::musical::scheduler::EventKind;
        if let EventKind::Control { lane, value } = event.kind {
            let (command, a, b) = lane.midi(value);
            if command == 0xb0
                && matches!(a, 64 | 66 | 67)
                && let Self::Coopiano(p) = self
            {
                p.automated_pedal(channel, a, b);
                return;
            }
            // Track automation always drives the global channel of a native
            // instrument, even when the track itself uses a nonzero channel.
            let status = if matches!(self, Self::NativeSynth(_)) {
                command
            } else {
                command | channel
            };
            self.midi(status, a, b);
            return;
        }
        if !event.expression.plays(event.note, cycle) {
            return;
        }
        if let Self::NativeSynth(synth) = self {
            crate::audio::synth::scheduled(synth, event);
            return;
        }
        if let Self::Sampler(sampler) = self {
            sampler.scheduled_mpe(event);
            return;
        }
        if event.initial_pitch_cents.is_some()
            && let Self::Vst(voice) = self
            && voice.note_pitch_event(event, reserved)
        {
            return;
        }
        match event.kind {
            EventKind::NoteOn { velocity } => {
                self.note_on_expression(channel, event.pitch, velocity, event.expression);
            }
            EventKind::NoteOff => self.midi(
                0x80 | channel,
                event.pitch,
                event.expression.release_velocity,
            ),
            _ => {}
        }
    }

    pub(super) fn piano(
        path: &Path,
        rate: u32,
        settings: PianoSettings,
        presets: Option<&mut Vec<super::PresetEntry>>,
    ) -> Result<Self, String> {
        if path == Path::new(super::COOPIANO) {
            return super::coopiano::Coopiano::with_preset(
                rate,
                settings.maximum_polyphony,
                settings.choppin,
            )
            .map(Self::Coopiano);
        }
        let font = super::load_soundfont(path)?;
        if let Some(entries) = presets {
            *entries = super::soundfont::presets_of(&font);
        }
        Self::new(path, &font, rate, settings)
    }
    fn new(
        sf_path: &Path,
        sound_font: &Arc<SoundFont>,
        sample_rate: u32,
        piano: PianoSettings,
    ) -> Result<Self, String> {
        if let Ok(fluid) = FluidEngine::new(
            sf_path,
            sample_rate,
            piano.maximum_polyphony,
            piano.reverb_and_chorus,
        ) {
            return Ok(Self::Fluid(fluid));
        }
        let mut settings = SynthesizerSettings::new(sample_rate as i32);
        settings.block_size = 64;
        settings.maximum_polyphony = piano.maximum_polyphony;
        settings.enable_reverb_and_chorus = piano.reverb_and_chorus;
        let mut synthesizer = Synthesizer::new(sound_font, &settings)
            .map_err(|error| format!("Failed to create synthesizer: {error}"))?;
        synthesizer.set_master_volume(0.7);
        Ok(Self::Rusty(synthesizer))
    }
    fn note_on(&mut self, channel: i32, note: u8, velocity: u8) {
        match self {
            Self::Vst(v) => v.midi(0x90 | channel as u8, note, velocity),
            Self::Sampler(s) => s.note_on(note, velocity),
            Self::NativeSynth(s) => s.note_on(note, velocity, 0.0),
            Self::Coopiano(p) => p.midi(0x90 | channel as u8, note, velocity),
            Self::Fluid(f) => f.note_on(channel, i32::from(note), i32::from(velocity)),
            Self::Rusty(r) => r.note_on(channel, i32::from(note), i32::from(velocity)),
        }
    }
    pub fn note_on_expression(
        &mut self,
        channel: u8,
        note: u8,
        velocity: u8,
        expression: elevate::musical::note_expression::NoteExpression,
    ) {
        if let Self::Fluid(fluid) = self {
            fluid.note_on_pan(
                i32::from(channel),
                i32::from(note),
                i32::from(velocity),
                expression.pan,
            );
        } else if let Self::NativeSynth(synth) = self {
            synth.note_on(note, velocity, expression.pan as f32 / 100.0);
        } else {
            // sfizz/RustySynth do not expose per-voice pan in these adapters.
            // Do not convert it to CC10: that would affect all other notes on the channel.
            self.note_on(i32::from(channel), note, velocity);
        }
    }
    fn note_off(&mut self, channel: i32, note: u8, release_velocity: u8) {
        match self {
            Self::Vst(v) => v.midi(0x80 | channel as u8, note, release_velocity),
            Self::Sampler(s) => s.note_off_velocity(note, release_velocity),
            Self::NativeSynth(s) => s.note_off(note),
            Self::Coopiano(p) => p.midi(0x80 | channel as u8, note, release_velocity),
            Self::Fluid(f) => f.note_off(channel, i32::from(note)),
            Self::Rusty(r) => r.note_off(channel, i32::from(note)),
        }
    }
    pub fn note_off_all(&mut self) {
        match self {
            Self::Vst(v) => v.panic(),
            Self::Coopiano(p) => {
                for channel in 0..16 {
                    p.midi(0xb0 | channel, 123, 0);
                }
            }
            Self::Sampler(s) => s.all_off(),
            Self::NativeSynth(s) => s.all_off(),
            Self::Fluid(f) => {
                for channel in 0..16 {
                    f.note_off_all(channel);
                }
            }
            Self::Rusty(r) => r.note_off_all(false),
        }
    }
    pub fn panic(&mut self) {
        match self {
            Self::Coopiano(p) => p.reset(),
            Self::Sampler(s) => s.panic(),
            Self::NativeSynth(s) => s.panic(),
            _ => {
                for channel in 0..16 {
                    self.midi(0xb0 | channel, 64, 0);
                }
                self.note_off_all();
            }
        }
    }
    pub fn midi(&mut self, command: u8, data1: u8, data2: u8) {
        if let Self::NativeSynth(synth) = self {
            synth.midi(command, data1, data2);
            return;
        }
        let channel = i32::from(command & 0x0f);
        let command = command & 0xf0;
        if command == 0x90 && data2 > 0 {
            self.note_on(channel, data1, data2);
            return;
        }
        if command == 0x80 || command == 0x90 {
            self.note_off(channel, data1, if command == 0x90 { 64 } else { data2 });
            return;
        }
        match self {
            Self::Vst(v) => v.midi(command | channel as u8, data1, data2),
            Self::Sampler(s) => s.midi(command, data1, data2),
            Self::NativeSynth(s) => s.midi(command, data1, data2),
            Self::Coopiano(p) => p.midi(command | channel as u8, data1, data2),
            Self::Fluid(f) => f.process_midi(channel, command, data1, data2),
            Self::Rusty(r) => r.process_midi_message(
                channel,
                i32::from(command),
                i32::from(data1),
                i32::from(data2),
            ),
        }
    }
    pub fn set_master_volume(&mut self, volume: f32) {
        match self {
            Self::Sampler(_) | Self::Vst(_) => {}
            Self::NativeSynth(s) => s.set_master_volume(volume),
            Self::Coopiano(p) => p.master = volume.clamp(0., 2.),
            Self::Fluid(f) => f.set_master_volume(volume),
            Self::Rusty(r) => r.set_master_volume(volume),
        }
    }
    pub fn set_polyphony(&mut self, polyphony: usize) {
        if let Self::Fluid(f) = self {
            f.set_polyphony(polyphony);
        }
    }
    pub fn set_effects(&mut self, enabled: bool) {
        if let Self::Fluid(f) = self {
            f.set_effects(enabled);
        }
    }
    pub fn render(&mut self, left: &mut [f32], right: &mut [f32]) {
        self.render_timed(left, right, None);
    }
    pub fn render_timed(
        &mut self,
        left: &mut [f32],
        right: &mut [f32],
        time: Option<crate::audio::vst3::TransportContext>,
    ) {
        self.render_timed_params(left, right, time, &[]);
    }
    pub fn render_timed_params(
        &mut self,
        left: &mut [f32],
        right: &mut [f32],
        time: Option<crate::audio::vst3::TransportContext>,
        params: &[(u32, f64)],
    ) {
        match self {
            Self::Vst(v) => v.render_params(left, right, time, params),
            Self::Sampler(s) => {
                for &(id, norm) in params {
                    if let Some((cc, val)) =
                        elevate::devices::sampler::live_control_normalized(id as usize, norm as f32)
                    {
                        s.control(cc, val);
                    }
                }
                s.render(left, right);
            }
            Self::NativeSynth(s) => {
                if let Some(ctx) = time {
                    s.set_tempo(ctx.bpm as f32);
                }
                for &(id, norm) in params {
                    if let Ok(param_id) = u16::try_from(id) {
                        s.control_param_normalized(param_id, norm as f32);
                    }
                }
                s.render(left, right);
            }
            Self::Coopiano(_) | Self::Fluid(_) | Self::Rusty(_) => {
                for &(id, norm) in params {
                    let n = (norm as f32).clamp(0.0, 1.0);
                    let cc7 = (n * 127.0).round().clamp(0.0, 127.0) as u8;
                    match id {
                        0 => self.set_master_volume(n * 2.0),
                        1 => self.midi(0xb0, 7, cc7),
                        2 => self.midi(0xb0, 11, cc7),
                        3 => self.midi(0xb0, 10, cc7),
                        4 => self.midi(0xb0, 1, cc7),
                        5 => self.midi(0xb0, 91, cc7),
                        6 => self.midi(0xb0, 93, cc7),
                        7 if !matches!(self, Self::Coopiano(_)) => {
                            self.midi(0xb0, 64, if n >= 0.5 { 127 } else { 0 })
                        }
                        8 => {
                            let raw = (n * 16383.0).round().clamp(0.0, 16383.0) as u16;
                            self.midi(0xe0, (raw & 0x7f) as u8, (raw >> 7) as u8);
                        }
                        _ => {}
                    }
                }
                match self {
                    Self::Coopiano(p) => p.render(left, right),
                    Self::Fluid(f) => f.render(left, right),
                    Self::Rusty(r) => r.render(left, right),
                    _ => {}
                }
            }
        }
    }

    pub fn failed(&self) -> bool {
        matches!(self, Self::Vst(v) if v.failed()) || matches!(self,Self::Coopiano(p) if p.failed)
    }
}
