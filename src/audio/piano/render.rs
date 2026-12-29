//! Common player for SoundFont and sfizz; shared musical timing.
//! Resources are prepared before opening the stream; lock-free `rtrb` queue.
use super::{InstrumentState, NoteCommand, SynthBackend, voice::PreparedVoices};
use cpal::{FromSample, SizedSample, traits::DeviceTrait};
use elevate::musical::model::InstrumentId;
use elevate::{Primitive, ProcessSpec, primitives::amplitude::Volume};
use std::sync::{Arc, atomic::Ordering};

const RENDER_CHUNK: usize = 512;

pub(super) fn build_stream<T: SizedSample + FromSample<f32>>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    first_channel: u16,
    synthesizer: SynthBackend,
    mut commands: super::preview::Receiver,
    mut spectrum: rtrb::Producer<[f32; 2]>,
    state: Arc<InstrumentState>,
) -> Result<cpal::Stream, String> {
    let channels = usize::from(config.channels);
    let first = usize::from(first_channel);
    let mut volume = Volume::with_gain(
        ProcessSpec::new(f64::from(config.sample_rate)).map_err(|error| error.to_string())?,
        f32::from_bits(state.gain.load(Ordering::Relaxed)),
    )
    .map_err(|error| error.to_string())?;
    let mut utility = state
        .utility
        .prepare(ProcessSpec::new(f64::from(config.sample_rate)).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    let mut fx = state.fx.prepare();
    let mut filter = super::filter::StereoFilter::new(config.sample_rate, Default::default());
    let mut block = [[0.0_f32; 2]; RENDER_CHUNK];
    let preview_vst = if let SynthBackend::Vst(voice) = &synthesizer {
        Some(voice.shared.clone())
    } else {
        None
    };
    let mut voices = PreparedVoices::new();
    // Local ID for the current exclusive path; PR-05 will connect real track IDs.
    let preview_id = InstrumentId(0);
    voices
        .insert(preview_id, synthesizer, state.clone())
        .map_err(|_| "Duplicate instance")?;
    let error_state = state.clone();
    let mut output_monitor = crate::audio::output::Monitor::new(
        crate::audio::safety::Source::Instrument,
        config.sample_rate,
    );
    let mut priority = crate::audio::priority::Priority::stream();
    device
        .build_output_stream(
            config,
            move |output: &mut [T], _: &cpal::OutputCallbackInfo| {
                output_monitor.begin();
                priority.entered();
                for _ in 0..super::COMMAND_QUEUE_CAP {
                    let Some(command) = commands.next(&mut voices, preview_id) else {
                        break;
                    };
                    if let NoteCommand::Filter(settings) = command {
                        filter.set(settings);
                    } else {
                        voices.command(preview_id, command);
                    }
                }
                if preview_vst.as_ref().is_some_and(|vst| vst.in_arrangement()) {
                    // Consume StopPlan/AllOff to clear audition state
                    // without processing the VST3 or FX chain from this stream.
                    output.fill(T::from_sample(0.0));
                    return;
                }
                let gain = f32::from_bits(state.gain.load(Ordering::Relaxed));
                if volume.gain() != gain && volume.set_gain(gain).is_err() {
                    state.failed.store(true, Ordering::Relaxed);
                }
                for output_block in output.chunks_mut(RENDER_CHUNK * channels) {
                    let frames = output_block.len() / channels;
                    voices.render(&mut block[..frames]);
                    filter.process(&mut block[..frames]);
                    fx.process(&state.fx, &mut block[..frames]);
                    volume.process(&mut block[..frames]);
                    state.pan.apply(&mut block[..frames]);
                    utility.process(&mut block[..frames]);
                    if state.spectrum_enabled.load(Ordering::Relaxed) {
                        for frame in &block[..frames] {
                            let _ = spectrum.push(*frame);
                        }
                    }
                    output_monitor.write(output_block, &block[..frames], channels, first);
                }
                output_monitor.finish(output);
            },
            move |error| {
                if crate::audio::priority::recovered(error.kind()) {
                    return;
                }
                error_state.failed.store(true, Ordering::Relaxed);
            },
            None,
        )
        .map_err(|error| error.to_string())
}
