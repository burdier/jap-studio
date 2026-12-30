//! Clip mixer: single stream and shared frame position.
mod conversions;
mod deadline;
pub(crate) use conversions::PlaybackCache;
mod graph;
mod mix;
mod pool;
mod preplay;
mod recovery;
mod render;
mod score;
pub(crate) use preplay::apply_preplay;
mod transport;
use super::analyzer::{
    SpectrumAnalyzer,
    loudness::{Loudness, MasterTelemetry},
    tap::{Samples, Tap},
};

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ChannelMeter {
    pub peak: [f32; 2],
    pub rms: [f32; 2],
    pub hold: f32,
}
use super::drums::{DrumBlock, DrumInput, DrumPreview, DrumScore, LiveDrums};
use super::metronome::{MetronomeControl, MetronomeSynth};
use super::piano::LiveControl;
use super::publication::Publication;
use super::{
    AudioClip, clip_source::ClipSource, output::choose_output_config, stereo_pan::StereoPan,
};
use cpal::{FromSample, SampleFormat, SizedSample};
use elevate::devices::utility_slot::UtilitySlot;
use elevate::musical::time::{Meter, Tempo};
use elevate::musical::track::TrackId;
use elevate::musical::{drums::DrumKit, midi::MidiMessage, model::InstrumentId};
use elevate::{Primitive, ProcessSpec, primitives::amplitude::Volume};
use mix::TrackControl;
pub(crate) use mix::{HiloBranchInput, MidiTrackInput, TrackInput};
pub(crate) use mix::{Mix, Stem, StemBuffers};
use rtrb::{Producer, RingBuffer};
use std::collections::HashMap;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering},
};
use transport::{Cursor, Request, beat_frame, loop_frames};

const MAX_TRACKS: usize = 256;

struct PlaybackState {
    request: Publication<Request>,
    applied_request: AtomicU64,
    metronome: Arc<MetronomeControl>,
    master_fx: super::fx_gain::FxGain,
    utility: UtilitySlot,
    master_tap: Arc<Tap>,
    position: AtomicU64,
    bpm: AtomicU64,
    counting_in: AtomicBool,
    finished: AtomicBool,
    stopping: AtomicBool,
    deadlines: deadline::Deadlines,
    device_xruns: AtomicU32,
}

pub(crate) struct Player {
    graph: graph::Updates,
    tracks: Vec<Arc<TrackControl>>,
    delays: Arc<Publication<mix::MasterDelays>>,
    retire: Arc<Publication<[bool; MAX_TRACKS]>>,
    edits: score::Edits,
    master: MasterMeter,
    stream: Option<recovery::Output>,
    vsts: Vec<Arc<super::vst3::SharedInstrument>>,
    live_midi: Mutex<Producer<Option<(InstrumentId, MidiMessage)>>>,
    live_controls: Mutex<Producer<(InstrumentId, LiveControl)>>,
    retired_controls: Mutex<rtrb::Consumer<Arc<elevate::devices::synth::CustomWavetable>>>,
    all_off: Arc<AtomicBool>,
    state: Arc<PlaybackState>,
    track_indices: HashMap<TrackId, usize>,
    pub sample_rate: u32,
    beats_per_second: f64,
    request: Request,
    drums: Option<(LiveDrums, Producer<DrumPreview>)>,
}

struct MasterMeter {
    samples: rtrb::Consumer<Samples>,
    loudness: Loudness,
    spectrum: SpectrumAnalyzer,
    dropped: u64,
}

pub(crate) struct PreparedPlayback {
    device: cpal::Device,
    setup: super::output::StreamSetup,
    mix: Mix,
}
impl PreparedPlayback {
    /// Expensive device lookup and resampling outside the UI and audio callback.
    pub fn load(
        inputs: Vec<TrackInput>,
        drums: Option<DrumInput>,
        bpm: f64,
        meter: Meter,
        audio: super::device::AudioConfig,
        vsts: Vec<Arc<super::vst3::SharedInstrument>>,
        cache: &PlaybackCache,
    ) -> Result<Self, String> {
        let device = audio.device(false)?;
        let setup = choose_output_config(&device, &audio)?;
        let mut mix = Mix::prepare_sources(
            inputs,
            drums,
            setup.config.sample_rate,
            bpm,
            meter,
            None,
            Some(cache),
            true,
        )?;
        for vst in vsts {
            if vst.rate != setup.config.sample_rate {
                return Err("Output sample rate changed; reload the VST3 instrument".into());
            }
            if !mix.vsts.iter().any(|existing| Arc::ptr_eq(existing, &vst)) {
                mix.vsts.push(vst);
            }
        }
        Ok(Self { device, setup, mix })
    }
    pub fn update_drums(&mut self, kit: &DrumKit, score: Option<&DrumScore>) -> Result<(), String> {
        if let Some(drums) = self.mix.live_drums() {
            drums.edit(kit, score)?;
        }
        Ok(())
    }

    pub fn start(
        self,
        start_beat: f64,
        bpm: f64,
        meter: Meter,
        utility: UtilitySlot,
        master_fx_gain: f32,
        master_rack: Option<Arc<super::effects::Rack>>,
        loop_range: Option<(f64, f64)>,
        metronome: Arc<MetronomeControl>,
        count_in_bars: u32,
        before_play: impl FnOnce(&Player),
    ) -> Result<Player, String> {
        let Self {
            device,
            setup,
            mut mix,
        } = self;
        let vsts = mix.vsts.clone();
        let track_indices = mix
            .tracks
            .iter()
            .enumerate()
            .map(|(index, track)| (track.control.id, index))
            .collect();
        let (live_midi, live_rx) = RingBuffer::new(512);
        let (live_controls, live_ctrl_rx) = RingBuffer::new(2048);
        let (retired_ctrl_tx, retired_controls) = RingBuffer::new(64);
        let all_off = Arc::new(AtomicBool::new(false));
        let beats_per_second = Tempo::new(bpm)
            .map_err(|error| error.to_string())?
            .beats_per_second();
        let rate = setup.config.sample_rate;
        let request = Request {
            loop_range: loop_frames(loop_range, rate, beats_per_second)?,
            ..Default::default()
        };
        let start = beat_frame(start_beat, rate, beats_per_second)?;
        // Start the first chord while the device opens. A missing or late
        // prediction leaves transport timing and the live path untouched.
        if start == 0 {
            let frames = match setup.config.buffer_size {
                cpal::BufferSize::Fixed(n) => n as usize,
                cpal::BufferSize::Default => 1024,
            };
            mix.prepare_next_synths(0, frames);
        }
        let drums = mix.take_drum_io();
        let (master_tap, master_samples) = Tap::new();
        master_tap.activate(true);
        let metro_synth = MetronomeSynth::new(rate, beats_per_second, meter, count_in_bars);
        let starts_counting_in = metro_synth.in_count_in();
        if !starts_counting_in {
            metronome.clear_count_in();
        }
        if master_rack
            .as_ref()
            .is_some_and(|rack| rack.rate != 0 && rack.rate != rate)
        {
            return Err(
                "Output sample rate changed; reload the Master VST3 effects before playing".into(),
            );
        }
        let master_fx = super::fx_gain::FxGain::new(master_fx_gain);
        master_fx.set_rack(master_rack, rate);
        let state = Arc::new(PlaybackState {
            master_tap,
            request: Publication::new(request),
            applied_request: AtomicU64::new(0),
            metronome,
            master_fx,
            utility,
            position: AtomicU64::new(start),
            bpm: AtomicU64::new(bpm.to_bits()),
            counting_in: AtomicBool::new(starts_counting_in),
            finished: AtomicBool::new(false),
            stopping: AtomicBool::new(false),
            deadlines: deadline::Deadlines::default(),
            device_xruns: AtomicU32::new(0),
        });
        let (edits, audio_edits) = score::Edits::new(mix.score.clone());
        let delays = mix.delays.clone();
        let tracks = mix.tracks.iter().map(|t| t.control.clone()).collect();
        let retire = Arc::new(Publication::new([false; MAX_TRACKS]));
        let (graph, receiver) = graph::Updates::new(graph::Render {
            mix,
            edits: audio_edits,
            retire: retire.clone(),
            drums: drums.as_ref().map(|(live, _)| live.state.clone()),
        });
        let stream = match setup.format {
            SampleFormat::F32 => Player::stream::<f32>(
                &device,
                setup.config,
                setup.first_channel,
                receiver,
                live_rx,
                live_ctrl_rx,
                retired_ctrl_tx,
                all_off.clone(),
                state.clone(),
                metro_synth,
            ),
            SampleFormat::I16 => Player::stream::<i16>(
                &device,
                setup.config,
                setup.first_channel,
                receiver,
                live_rx,
                live_ctrl_rx,
                retired_ctrl_tx,
                all_off.clone(),
                state.clone(),
                metro_synth,
            ),
            SampleFormat::I32 => Player::stream::<i32>(
                &device,
                setup.config,
                setup.first_channel,
                receiver,
                live_rx,
                live_ctrl_rx,
                retired_ctrl_tx,
                all_off.clone(),
                state.clone(),
                metro_synth,
            ),
            SampleFormat::U16 => Player::stream::<u16>(
                &device,
                setup.config,
                setup.first_channel,
                receiver,
                live_rx,
                live_ctrl_rx,
                retired_ctrl_tx,
                all_off.clone(),
                state.clone(),
                metro_synth,
            ),
            _ => return Err("Unsupported output format".into()),
        }?;
        for (index, vst) in vsts.iter().enumerate() {
            if let Err(error) = vst.enter_arrangement() {
                for entered in &vsts[..index] {
                    entered.leave_arrangement();
                }
                return Err(error);
            }
        }
        let mut player = Player {
            graph,
            tracks,
            delays,
            retire,
            edits,
            master: MasterMeter {
                samples: master_samples,
                loudness: Loudness::new(rate),
                spectrum: SpectrumAnalyzer::new(rate),
                dropped: 0,
            },
            stream: Some(stream),
            vsts,
            live_midi: Mutex::new(live_midi),
            live_controls: Mutex::new(live_controls),
            retired_controls: Mutex::new(retired_controls),
            all_off,
            state,
            track_indices,
            sample_rate: rate,
            beats_per_second,
            request,
            drums,
        };
        // Prime the input queues before the callback can play the first clip
        // attack. Player::drop returns the VST routes even if play fails.
        before_play(&player);
        player.stream.as_mut().unwrap().play()?;
        Ok(player)
    }
}

impl Player {
    pub fn poll_master_meter(&mut self, spectrum_visible: bool) {
        let dropped = self.state.master_tap.dropped.load(Ordering::Relaxed);
        if self.master.dropped != dropped {
            self.master.dropped = dropped;
            self.master.loudness = Loudness::new(self.sample_rate);
            self.master.spectrum.clear();
            for _ in 0..self.master.samples.slots() {
                let _ = self.master.samples.pop();
            }
            return;
        }
        for _ in 0..self.master.samples.slots() {
            let Ok(block) = self.master.samples.pop() else {
                break;
            };
            self.master.loudness.push_block(&block.frames[..block.len]);
            if spectrum_visible {
                for frame in &block.frames[..block.len] {
                    let clean = frame.map(|sample| {
                        if sample.is_finite() {
                            sample.clamp(-1., 1.)
                        } else {
                            0.
                        }
                    });
                    self.master.spectrum.push_stereo(clean);
                }
            }
        }
        if !spectrum_visible {
            self.master.spectrum.silence();
        }
    }

    pub fn master_loudness(&self) -> [Option<f64>; 2] {
        self.master.loudness.levels()
    }

    pub fn master_telemetry(&self) -> MasterTelemetry {
        self.master.loudness.telemetry()
    }

    pub fn transport_peaks(&self) -> (f32, f32) {
        self.master.loudness.transport_peaks()
    }

    pub fn reset_master_meter(&mut self) {
        self.master.loudness.reset_peaks();
    }

    pub fn master_spectrum(&self) -> &SpectrumAnalyzer {
        &self.master.spectrum
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        // Close the shared callback before returning the processor to audition.
        drop(self.stream.take());
        self.graph.release_routes();
        for vst in &self.vsts {
            vst.leave_arrangement();
        }
    }
}

impl Player {
    pub fn guitar_frets(&self, id: InstrumentId) -> Option<[Option<u8>; 6]> {
        Some(
            self.tracks
                .iter()
                .find(|t| t.instrument == Some(id))?
                .lfo_trace
                .as_ref()?
                .guitar_frets(),
        )
    }
    pub fn guitar_phase(&self, id: InstrumentId) -> Option<f32> {
        Some(
            self.tracks
                .iter()
                .find(|t| t.instrument == Some(id))?
                .lfo_trace
                .as_ref()?
                .guitar_phase(),
        )
    }
    pub fn lfo_wave(&self, id: InstrumentId, seconds: f64) -> Option<(Vec<[f32; 2]>, f64)> {
        self.tracks
            .iter()
            .find(|t| t.instrument == Some(id))?
            .lfo_trace
            .as_ref()?
            .read(seconds)
    }
    pub fn has_instrument(&self, id: InstrumentId) -> bool {
        self.retire.read(|retired| {
            self.tracks
                .iter()
                .zip(retired)
                .any(|(track, retired)| !*retired && track.instrument == Some(id))
        })
    }
    /// Publishes retired branches in bulk. The audio thread retains their resources until Stop.
    pub fn retire_tracks(&self, ids: &[TrackId]) -> bool {
        if self.graph.preparing() {
            return false;
        }
        let mut retired = self.retire.read(|mask| *mask);
        for (track, removed) in self.tracks.iter().zip(&mut retired) {
            *removed |= ids.contains(&track.id);
        }
        self.retire.publish(retired);
        true
    }
    pub fn send_live_midi(&self, id: InstrumentId, message: MidiMessage) -> bool {
        if !self.has_instrument(id) {
            return false;
        }
        // Do not replay a burst of keys played while disconnected. Still
        // deliver releases for keys and pedals held before the interruption.
        if self.reconnecting() && matches!(message, MidiMessage::NoteOn { velocity: 1.., .. }) {
            return true;
        }
        let sent = self
            .live_midi
            .try_lock()
            .is_ok_and(|mut queue| queue.push(Some((id, message))).is_ok());
        if !sent
            && matches!(
                message,
                MidiMessage::NoteOff { .. }
                    | MidiMessage::AllNotesOff
                    | MidiMessage::NoteOn { velocity: 0, .. }
                    | MidiMessage::ControlChange {
                        cc: 64 | 66,
                        value: 0..=63
                    }
                    | MidiMessage::ControlChange { cc: 67, value: 0 }
                    | MidiMessage::ControlChange {
                        cc: 120 | 121 | 123,
                        ..
                    }
            )
        {
            self.all_off.store(true, Ordering::Release);
        }
        sent
    }
    pub fn send_live_control(&self, id: InstrumentId, control: LiveControl) -> bool {
        if !self.has_instrument(id) {
            return false;
        }
        self.live_controls
            .try_lock()
            .is_ok_and(|mut queue| queue.push((id, control)).is_ok())
    }
    pub fn send_synth_midi(&self, id: InstrumentId, bytes: [u8; 3]) -> bool {
        if self.reconnecting() && bytes[0] & 0xf0 == 0x90 && bytes[2] > 0 {
            return self.has_instrument(id);
        }
        let sent = self.send_live_control(id, LiveControl::SynthMidi(bytes));
        if !sent
            && (matches!(bytes[0] & 0xf0, 0x80 | 0xb0)
                || (bytes[0] & 0xf0 == 0x90 && bytes[2] == 0))
        {
            self.all_off.store(true, Ordering::Release);
        }
        sent
    }
    pub fn send_synth_control(&self, id: InstrumentId, param_id: u16, value: f32) -> bool {
        self.send_live_control(id, LiveControl::SynthParam(param_id, value))
    }
    pub fn send_synth_wavetable(
        &self,
        id: InstrumentId,
        slot: u8,
        table: Option<Arc<elevate::devices::synth::CustomWavetable>>,
    ) -> bool {
        self.send_live_control(id, LiveControl::SynthWavetable { slot, table })
    }
    pub fn send_sampler_control(&self, id: InstrumentId, cc: u8, value: f32) -> bool {
        self.send_live_control(id, LiveControl::SamplerControl(cc, value))
    }
    pub fn send_piano_filter(
        &self,
        id: InstrumentId,
        settings: elevate::devices::filter::FilterSettings,
    ) -> bool {
        self.send_live_control(id, LiveControl::PianoFilter(settings))
    }
    pub fn send_piano_volume(&self, id: InstrumentId, volume: f32) -> bool {
        self.send_live_control(id, LiveControl::PianoVolume(volume))
    }
    pub fn send_piano_polyphony(&self, id: InstrumentId, polyphony: usize) -> bool {
        self.send_live_control(id, LiveControl::PianoPolyphony(polyphony))
    }
    pub fn send_piano_effects(&self, id: InstrumentId, enabled: bool) -> bool {
        self.send_live_control(id, LiveControl::PianoEffects(enabled))
    }
    pub fn all_live_notes_off(&self) {
        // Preserve ordering with a new attack in the same callback.
        if !self
            .live_midi
            .try_lock()
            .is_ok_and(|mut q| q.push(None).is_ok())
        {
            self.all_off.store(true, Ordering::Release);
        }
    }
    pub fn stop_with_tail(&self) {
        self.state.stopping.store(true, Ordering::Release);
    }
    pub fn update_drums(&mut self, kit: &DrumKit, score: Option<&DrumScore>) -> Result<(), String> {
        if let Some((drums, _)) = &mut self.drums {
            drums.edit(kit, score)?;
        }
        Ok(())
    }

    pub fn update_drum_kit(&mut self, kit: &DrumKit) {
        if let Some((drums, _)) = &mut self.drums {
            drums.edit_kit(kit);
        }
    }

    pub fn drum_bus_solo(&self) -> bool {
        self.drums
            .as_ref()
            .is_some_and(|(live, _)| live.state.read(|block| block.bus_solo))
    }

    pub fn has_drum_kit(&self) -> bool {
        self.drums.is_some()
    }

    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    pub fn preview_drum(&mut self, note: DrumPreview) -> bool {
        if self.reconnecting() {
            return self.drums.is_some();
        }
        self.drums
            .as_mut()
            .is_some_and(|(_, previews)| previews.push(note).is_ok())
    }

    pub fn drum_piece_peak(&self, id: InstrumentId) -> f32 {
        self.drums
            .as_ref()
            .map_or(0.0, |(drums, _)| drums.peak(Some(id)))
    }

    pub fn drum_bus_peak(&self) -> f32 {
        self.drums
            .as_ref()
            .map_or(0.0, |(drums, _)| drums.peak(None))
    }

    pub fn seek(&mut self, beat: f64) -> Result<(), String> {
        self.request.seek = beat_frame(beat, self.sample_rate, self.beats_per_second)?;
        self.request.generation = self.request.generation.wrapping_add(1);
        self.state.finished.store(false, Ordering::Relaxed);
        self.request.revision = self.request.revision.wrapping_add(1);
        self.state.request.publish(self.request);
        Ok(())
    }

    /// Changes BPM in real time without pausing playback or closing the stream.
    /// Preserves the current musical beat and updates the loop, metronome, Drums, and synced FX.
    pub fn set_bpm(&mut self, bpm: f64, loop_range: Option<(f64, f64)>) -> Result<(), String> {
        let new_bps = Tempo::new(bpm)
            .map_err(|error| error.to_string())?
            .beats_per_second();
        let current_beat = self.beat();
        self.beats_per_second = new_bps;
        self.state.bpm.store(bpm.to_bits(), Ordering::Relaxed);
        self.request.loop_range = loop_frames(loop_range, self.sample_rate, new_bps)?;
        self.request.seek = beat_frame(current_beat, self.sample_rate, new_bps)?;
        self.request.generation = self.request.generation.wrapping_add(1);
        self.request.revision = self.request.revision.wrapping_add(1);
        self.state.request.publish(self.request);
        if let Some((drums, _)) = &mut self.drums {
            drums.set_bpm(bpm)?;
        }
        Ok(())
    }
    pub fn set_loop(&mut self, range: Option<(f64, f64)>) -> Result<(), String> {
        self.request.loop_range = loop_frames(range, self.sample_rate, self.beats_per_second)?;
        self.request.revision = self.request.revision.wrapping_add(1);
        self.state.request.publish(self.request);
        Ok(())
    }
    fn track_control(&self, track: TrackId) -> Option<&TrackControl> {
        self.track_indices
            .get(&track)
            .map(|&index| self.tracks[index].as_ref())
    }

    /// True bus peak after FX, fader, and pan, before summing into the master bus.
    pub fn track_peak(&self, track: TrackId) -> f32 {
        self.track_control(track).map_or(0.0, |control| {
            f32::from_bits(control.peak.load(Ordering::Relaxed))
        })
    }

    /// Precision stereo meter (Peak L/R, RMS L/R, and Peak Hold) per track.
    pub fn track_meter(&self, track: TrackId) -> ChannelMeter {
        self.track_control(track)
            .map_or_default(|control| ChannelMeter {
                peak: [
                    f32::from_bits(control.peak_l.load(Ordering::Relaxed)),
                    f32::from_bits(control.peak_r.load(Ordering::Relaxed)),
                ],
                rms: [
                    f32::from_bits(control.rms_l.load(Ordering::Relaxed)),
                    f32::from_bits(control.rms_r.load(Ordering::Relaxed)),
                ],
                hold: f32::from_bits(control.peak_hold.load(Ordering::Relaxed)),
            })
    }

    pub fn reset_track_hold(&self, track: TrackId) {
        if let Some(control) = self.track_control(track) {
            control.peak_hold.store(0, Ordering::Relaxed);
        }
    }

    pub fn set_fx_rack(&self, track: TrackId, rack: Option<Arc<super::effects::Rack>>) -> bool {
        if let Some(t) = self.track_control(track) {
            let latency = rack.as_ref().map_or(0, |r| r.latency_samples());
            t.fx.set_rack(rack, self.sample_rate);
            return t.rack_latency.swap(latency, Ordering::Relaxed) != latency;
        }
        false
    }

    pub fn refresh_track_delays(&self) -> Result<(), String> {
        let latencies: Vec<_> = self
            .tracks
            .iter()
            .map(|t| t.rack_latency.load(Ordering::Relaxed))
            .collect();
        let parents: Vec<_> = self.tracks.iter().map(|t| t.parent).collect();
        let plan = self
            .delays
            .read(|old| mix::MasterDelays::prepare(&latencies, &parents, Some(old), Some))?;
        self.delays.publish(plan);
        Ok(())
    }
    pub fn set_fx_gain(&self, track: TrackId, gain: f32) {
        if let Some(t) = self.track_control(track) {
            t.fx.set(gain);
        }
    }
    pub fn set_master_fx_rack(&self, rack: Option<Arc<super::effects::Rack>>) {
        self.state.master_fx.set_rack(rack, self.sample_rate);
    }
    pub fn set_master_fx_gain(&self, gain: f32) {
        self.state.master_fx.set(gain);
    }
    pub fn set_source_audible(&self, track: TrackId, audible: bool) {
        if let Some(t) = self.track_control(track) {
            t.source_audible.store(audible, Ordering::Relaxed);
        }
    }
    pub fn set_audible(&self, track: TrackId, audible: bool) {
        if let Some(t) = self.track_control(track) {
            t.audible.store(audible, Ordering::Relaxed);
        }
    }
    pub fn set_track_automation(
        &self,
        track: TrackId,
        automation: elevate::musical::track_automation::TrackAutomation,
    ) {
        if let Some(t) = self.track_control(track) {
            t.has_external_env.store(
                automation.modulation.has_external_env_source(),
                Ordering::Relaxed,
            );
            t.automation.publish(automation);
        }
    }

    pub fn track_env_levels(
        &self,
        track: TrackId,
    ) -> [(u32, f32, f32); elevate::musical::env_follower::MAX_TRACK_ENVS] {
        let mut out = [(0u32, 0.0_f32, 0.0_f32); elevate::musical::env_follower::MAX_TRACK_ENVS];
        if let Some(t) = self.track_control(track) {
            for (dst, slot) in out.iter_mut().zip(t.env_meters.iter()) {
                let id = slot.0.load(Ordering::Relaxed);
                if id != 0 {
                    *dst = (
                        id,
                        f32::from_bits(slot.1.load(Ordering::Relaxed)),
                        f32::from_bits(slot.2.load(Ordering::Relaxed)),
                    );
                }
            }
        }
        out
    }
    pub fn set_track_sends(&self, track: TrackId, sends: &[(TrackId, f32)]) {
        let Some(control) = self.track_control(track) else {
            return;
        };
        if control.is_return {
            return;
        }
        let resolved: Vec<(usize, f32)> = sends
            .iter()
            .filter_map(|&(target, gain)| {
                if !gain.is_finite() || gain <= 0.0 || target == track {
                    return None;
                }
                let idx = *self.track_indices.get(&target)?;
                self.tracks
                    .get(idx)
                    .filter(|dest| dest.is_return)
                    .map(|_| (idx, gain.clamp(0.0, 2.0)))
            })
            .collect();
        control.sends.publish(resolved);
    }
    pub fn set_gain(&self, track: TrackId, gain: f32) {
        if let Some(t) = self.track_control(track) {
            t.gain
                .store(gain.clamp(0., 2.).to_bits(), Ordering::Relaxed);
        }
    }
    pub fn set_pan(&self, track: TrackId, pan: f32) {
        if let Some(t) = self.track_control(track) {
            t.pan.set(pan);
        }
    }
    pub fn beat(&self) -> f64 {
        self.state.position.load(Ordering::Relaxed) as f64 / f64::from(self.sample_rate)
            * self.beats_per_second
    }
    pub fn is_counting_in(&self) -> bool {
        self.state.counting_in.load(Ordering::Acquire)
    }
    pub fn finished(&self) -> bool {
        self.state.applied_request.load(Ordering::Acquire) == self.request.revision
            && self.state.finished.load(Ordering::Relaxed)
    }
    pub fn failed(&self) -> bool {
        self.stream.as_ref().is_none_or(recovery::Output::failed)
    }

    pub fn reconnecting(&self) -> bool {
        self.stream
            .as_ref()
            .is_some_and(recovery::Output::reconnecting)
    }

    pub fn poll_output(&mut self, can_resume: bool) -> Result<(), String> {
        if self.finished() {
            return Ok(());
        }
        let output = self.stream.as_mut().ok_or("Audio output closed")?;
        let result = output.poll(&self.state, can_resume, std::time::Instant::now());
        if result.is_err() {
            self.stream = None;
        }
        result
    }
    pub fn dsp_load_pct(&self) -> f32 {
        self.state.deadlines.load()
    }
    pub fn worst_block_pct(&self) -> f32 {
        self.state.deadlines.peak()
    }
    pub fn callback_count(&self) -> u32 {
        self.state.deadlines.blocks()
    }
    pub fn callback_frames(&self) -> u32 {
        self.state.deadlines.frames()
    }
    pub fn xrun_count(&self) -> u32 {
        self.state.deadlines.late()
    }
    pub fn device_xruns(&self) -> u32 {
        self.state.device_xruns.load(Ordering::Relaxed)
    }
    pub fn reset_xruns(&self) {
        self.state.deadlines.reset();
        self.state.device_xruns.store(0, Ordering::Relaxed);
    }
    pub fn track_latency_samples(&self, track: TrackId) -> u64 {
        self.track_control(track)
            .map_or(0, |t| t.rack_latency.load(Ordering::Relaxed))
    }
}
