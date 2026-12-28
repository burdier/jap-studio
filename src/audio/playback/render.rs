//! The shared output callback. Device recovery retains this entire closure.
use super::*;

impl Player {
    pub(super) fn stream<T: SizedSample + FromSample<f32>>(
        device: &cpal::Device,
        config: cpal::StreamConfig,
        first_channel: u16,
        mut receiver: graph::Receiver,
        mut live_midi: rtrb::Consumer<Option<(InstrumentId, MidiMessage)>>,
        mut live_ctrl: rtrb::Consumer<(InstrumentId, LiveControl)>,
        mut retired_ctrl: Producer<Arc<elevate::devices::synth::CustomWavetable>>,
        all_off: Arc<AtomicBool>,
        state: Arc<PlaybackState>,
        mut metro: MetronomeSynth,
    ) -> Result<recovery::Output, String> {
        let channels = usize::from(config.channels);
        let first = usize::from(first_channel);
        let mut utility = state
            .utility
            .prepare(ProcessSpec::new(f64::from(config.sample_rate)).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
        let mut master_fx = state.master_fx.prepare();
        let mut bpm = receiver.active.mix.timing_bpm();
        let mut meter = receiver.active.mix.timing_meter();
        let rate = config.sample_rate;
        let clip_end = receiver.active.mix.end;
        let mut drum_end = 0;
        let mut cursor = Cursor::new(state.position.load(Ordering::Relaxed), clip_end);
        let mut stop_tail = None;
        let mut fade = Reentry::new(rate);
        let mut output_monitor =
            crate::audio::output::Monitor::new(crate::audio::safety::Source::Playback, rate);
        recovery::Output::new(
            device,
            config,
            state.clone(),
            move |output: &mut [T], resumed| {
                output_monitor.begin();
                if resumed {
                    fade.start();
                }
                let mut flush_stale_attacks = resumed;
                let cb_start = std::time::Instant::now();
                let cb_frames = output.len() / channels.max(1);
                let live_bpm = f64::from_bits(state.bpm.load(Ordering::Relaxed));
                if live_bpm.is_finite() && live_bpm > 0.0 && (live_bpm - bpm).abs() > 1e-6 {
                    bpm = live_bpm;
                    receiver.active.mix.set_timing_bpm(bpm);
                    metro.set_bpm(bpm, meter);
                }
                let request = state.request.read(|r| *r);
                let mut block = [[0.0_f32; 2]; 256];
                for output_block in output.chunks_mut(256 * channels) {
                    let count = output_block.len() / channels;
                    let stopping = state.stopping.load(Ordering::Acquire);
                    if !stopping && receiver.install(cursor.frame()) {
                        receiver.active.mix.set_timing_bpm(bpm);
                        if meter != receiver.active.mix.timing_meter() {
                            meter = receiver.active.mix.timing_meter();
                            metro.set_bpm(bpm, meter);
                        }
                    }
                    let graph::Render {
                        mix,
                        edits,
                        drums,
                        retire,
                    } = receiver.active.as_mut();
                    if stopping {
                        // A new strike can arrive on the standalone sampler
                        // while Stop is still draining its old transport voice.
                        // Honor targeted cuts, never start fresh notes here.
                        for _ in 0..512 {
                            match live_midi.pop() {
                                Ok(Some((id, MidiMessage::AllNotesOff))) => {
                                    mix.live_midi(id, MidiMessage::AllNotesOff);
                                }
                                Ok(None) => mix.all_live_notes_off(),
                                Ok(_) => {}
                                Err(_) => break,
                            }
                        }
                        if all_off.swap(false, Ordering::AcqRel) {
                            mix.all_live_notes_off();
                        }
                        let tail: &mut transport::StopTail = stop_tail.get_or_insert_with(|| {
                            let at = cursor.frame();
                            let frames = mix
                                .stop_transport(at)
                                .saturating_add(state.master_fx.tail_frames());
                            transport::StopTail::new(at, rate, frames)
                        });
                        let mut render = |drums: Option<&DrumBlock>| {
                            tail.render(
                                &mut block[..count],
                                mix.has_one_shot_tail(),
                                |at, frames| {
                                    mix.render_block(at, frames, None, drums, true, None);
                                    let ctx = crate::audio::vst3::TransportContext::new(
                                        at, rate, bpm, meter, None,
                                    )
                                    .ok()
                                    .map(|mut c| {
                                        c.playing = false;
                                        c
                                    });
                                    master_fx.process_timed(&state.master_fx, frames, ctx);
                                    utility.process(frames);
                                },
                            );
                        };
                        if let Some(drums) = drums.as_ref() {
                            drums.read(|drums| render(Some(drums)));
                        } else {
                            render(None);
                        }
                        state.master_tap.capture(&block[..count], rate);
                        fade.apply(&mut block[..count]);
                        output_monitor.write(output_block, &block[..count], channels, first);
                        continue;
                    }
                    edits.apply(mix, cursor.frame());
                    let retire = retire.read(|mask| *mask);
                    let tail = mix.begin_retirements(&retire);
                    for _ in 0..2048 {
                        let Ok((id, control)) = live_ctrl.pop() else {
                            break;
                        };
                        if flush_stale_attacks
                            && matches!(&control, LiveControl::SynthMidi([cmd, _, vel]) if cmd & 0xf0 == 0x90 && *vel > 0)
                        {
                            continue;
                        }
                        if let Some(old) = mix.live_control(id, control) {
                            let _ = retired_ctrl.push(old);
                        }
                    }
                    for _ in 0..512 {
                        match live_midi.pop() {
                            Ok(Some((_, MidiMessage::NoteOn { velocity: 1.., .. })))
                                if flush_stale_attacks => {}
                            Ok(Some((id, message))) => mix.live_midi(id, message),
                            Ok(None) => mix.all_live_notes_off(),
                            Err(_) => break,
                        }
                    }
                    flush_stale_attacks = false;
                    if all_off.swap(false, Ordering::AcqRel) {
                        mix.all_live_notes_off();
                    }
                    let mut ci = 0usize;
                    if metro.in_count_in() {
                        block[..count].fill([0.0; 2]);
                        let mut click_buf = [[0.0_f32; 2]; 256];
                        ci = metro.render_count_in(&mut click_buf[..count], &state.metronome);
                        // Keep live instruments audible during count-in without triggering clips.
                        mix.render_block(cursor.frame(), &mut block[..ci], None, None, true, None);
                        utility.process(&mut block[..ci]);
                        for i in 0..ci {
                            block[i][0] =
                                crate::audio::output::click_sum(block[i][0], click_buf[i][0]);
                            block[i][1] =
                                crate::audio::output::click_sum(block[i][1], click_buf[i][1]);
                        }
                        state
                            .counting_in
                            .store(metro.in_count_in(), Ordering::Release);
                        if ci == count {
                            fade.apply(&mut block[..count]);
                            output_monitor.write(output_block, &block[..count], channels, first);
                            continue;
                        }
                    } else {
                        state.counting_in.store(false, Ordering::Release);
                    }
                    let rem = count - ci;
                    let keep_open = state.metronome.is_enabled() || state.metronome.keep_running();
                    let mut metro_click_block = [[0.0_f32; 2]; 256];
                    let mut metro_offset = 0usize;
                    let block_start = cursor.frame();
                    let mut render = |drums: Option<&DrumBlock>| {
                        let end = if drums.is_some_and(DrumBlock::loops) || keep_open {
                            u64::MAX
                        } else {
                            // Shortening or removing the last drum clip must not
                            // pull the end of the arrangement behind the playhead.
                            drum_end = drum_end.max(drums.map_or(0, DrumBlock::arrangement_end));
                            let longest = mix.delays.read(|d| d.longest);
                            let end = mix
                                .end
                                .saturating_sub(mix.score.latency)
                                .saturating_add(longest)
                                .max(drum_end);
                            let block_end = cursor.frame().saturating_add(rem as u64);
                            // Arrangement end waits for any one-shot still ringing out.
                            if request.loop_range.is_none()
                                && block_end >= end
                                && mix.has_one_shot_tail()
                            {
                                end.max(block_end.saturating_add(1))
                            } else {
                                end
                            }
                        };
                        cursor.set_end(end);
                        cursor.render_with_tail(
                            request,
                            tail,
                            &mut block[ci..count],
                            |at, frames| {
                                let len = frames.len();
                                mix.render_with_drums(at, frames, request.loop_range, drums);
                                metro.mix_segment(
                                    at,
                                    &mut metro_click_block[metro_offset..metro_offset + len],
                                    &state.metronome,
                                );
                                metro_offset += len;
                            },
                        );
                    };
                    if let Some(drums) = drums.as_ref() {
                        drums.read(|drums| render(Some(drums)));
                    } else {
                        render(None);
                    }
                    let master_ctx = crate::audio::vst3::TransportContext::new(
                        block_start,
                        rate,
                        bpm,
                        meter,
                        request.loop_range,
                    )
                    .ok();
                    master_fx.process_timed(&state.master_fx, &mut block[ci..count], master_ctx);
                    utility.process(&mut block[ci..count]);
                    state.master_tap.capture(&block[ci..count], rate);
                    // The click is added after master capture so it does not affect LUFS or spectrum.
                    for i in 0..rem {
                        let c = metro_click_block[i];
                        if c[0] != 0.0 || c[1] != 0.0 {
                            block[ci + i][0] =
                                crate::audio::output::click_sum(block[ci + i][0], c[0]);
                            block[ci + i][1] =
                                crate::audio::output::click_sum(block[ci + i][1], c[1]);
                        }
                    }
                    fade.apply(&mut block[..count]);
                    output_monitor.write(output_block, &block[..count], channels, first);
                }
                output_monitor.finish(output);
                state.position.store(cursor.frame(), Ordering::Relaxed);
                state.finished.store(
                    stop_tail
                        .as_ref()
                        .map_or_else(|| cursor.finished(), transport::StopTail::finished),
                    Ordering::Relaxed,
                );
                state
                    .applied_request
                    .store(request.revision, Ordering::Release);
                let budget = deadline::Budget::new(cb_frames, rate);
                if stop_tail.is_none()
                    && !cursor.finished()
                    && !state.stopping.load(Ordering::Acquire)
                {
                    receiver
                        .active
                        .mix
                        .prepare_next_synths(cursor.frame(), budget.lookahead(cb_start.elapsed()));
                }
                state.deadlines.record(budget, cb_start.elapsed());
            },
        )
    }
}

// Only the first 3 ms at the physical output change after a reconnect.
// The FX state, metering and subsequent samples retain their original values.
struct Reentry {
    len: usize,
    remaining: usize,
}
impl Reentry {
    fn new(rate: u32) -> Self {
        Self {
            len: (rate as usize * 3 / 1000).max(1),
            remaining: 0,
        }
    }
    fn start(&mut self) {
        self.remaining = self.len;
    }
    fn apply(&mut self, frames: &mut [[f32; 2]]) {
        if self.remaining == 0 {
            return;
        }
        for frame in frames.iter_mut().take(self.remaining) {
            let gain = (self.len - self.remaining) as f32 / self.len as f32;
            frame[0] *= gain;
            frame[1] *= gain;
            self.remaining -= 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Reentry;

    #[test]
    fn reentry_is_continuous_across_short_buffers_and_transparent_otherwise() {
        let mut fade = Reentry::new(48_000);
        let mut frames = [[0.5, -0.25]; 512];
        fade.apply(&mut frames);
        assert_eq!(frames, [[0.5, -0.25]; 512]);
        fade.start();
        for part in frames.chunks_mut(37) {
            fade.apply(part);
        }
        assert_eq!(frames[0], [0., 0.]);
        assert!(
            frames
                .windows(2)
                .all(|w| w[0][0] <= w[1][0] && w[0][1] >= w[1][1])
        );
        assert_eq!(frames[72], [0.25, -0.125]);
        assert!(frames[144..].iter().all(|&x| x == [0.5, -0.25]));
    }
}
