//! Real-time de-clicking renderer and lock-free command state for sample preview.
use crate::audio::output::StreamSetup;
use cpal::{FromSample, SizedSample, traits::DeviceTrait};
use elevate::StereoFrame;
use std::{
    sync::{
        Arc,
        atomic::{
            AtomicBool, AtomicU8, AtomicU64, AtomicUsize,
            Ordering::{Acquire, Relaxed, Release},
        },
    },
    time::Duration,
};

pub(super) const COMMAND_CAPACITY: usize = 32;
pub(super) const RECYCLE_CAPACITY: usize = 64;
const MAX_FADE_TAILS: usize = 4;
const EDGE_CLICK_THRESHOLD: f32 = 0.002;
pub(super) const NO_SEEK: usize = usize::MAX;
pub(super) const PLAYING: u8 = 0;
pub(super) const FINISHED: u8 = 1;

pub(super) struct NextPreview {
    pub(super) frames: Arc<Vec<StereoFrame>>,
    pub(super) looping: bool,
    pub(super) level: u8,
    pub(super) generation: u64,
    pub(super) seq: u64,
}

pub(super) struct PreviewState {
    pub(super) looping: AtomicBool,
    pub(super) paused: AtomicBool,
    pub(super) playback: AtomicU8,
    pub(super) position: AtomicUsize,
    pub(super) requested_gen: AtomicU64,
    pub(super) finished_gen: AtomicU64,
    next_seq: AtomicU64,
    pub(super) stop_seq: AtomicU64,
    pub(super) rewind_seq: AtomicU64,
    pub(super) seek_seq: AtomicU64,
    pub(super) seek_frame: AtomicUsize,
    pub(super) level: AtomicU8,
    pub(super) failed: AtomicBool,
}

impl PreviewState {
    pub(super) fn new(looping: bool, level: u8) -> Arc<Self> {
        Arc::new(Self {
            looping: AtomicBool::new(looping),
            paused: AtomicBool::new(false),
            playback: AtomicU8::new(PLAYING),
            position: AtomicUsize::new(0),
            requested_gen: AtomicU64::new(1),
            finished_gen: AtomicU64::new(0),
            next_seq: AtomicU64::new(0),
            stop_seq: AtomicU64::new(0),
            rewind_seq: AtomicU64::new(0),
            seek_seq: AtomicU64::new(0),
            seek_frame: AtomicUsize::new(NO_SEEK),
            level: AtomicU8::new(level.min(100)),
            failed: AtomicBool::new(false),
        })
    }

    pub(super) fn bump_seq(&self) -> u64 {
        self.next_seq.fetch_add(1, Relaxed) + 1
    }
}

struct FadeTail {
    frames: Arc<Vec<StereoFrame>>,
    at: usize,
    looping: bool,
    remaining: usize,
    total: usize,
    start_gain: f32,
}

#[derive(Clone, Copy)]
enum PendingOp {
    Stop,
    Rewind,
    Seek(usize),
    Replace,
}

pub(super) struct PreviewRenderer {
    frames: Arc<Vec<StereoFrame>>,
    at: usize,
    looping: bool,
    stopped: bool,
    paused: bool,
    fade_in_remaining: usize,
    fade_in_total: usize,
    smoothed_level: f32,
    last_gain: f32,
    generation: u64,
    last_stop_seq: u64,
    last_rewind_seq: u64,
    last_seek_seq: u64,
    tails: [Option<FadeTail>; MAX_FADE_TAILS],
    fade_out_frames: usize,
    seek_fade_in_frames: usize,
    edge_fade_in_frames: usize,
    swap_rx: rtrb::Consumer<NextPreview>,
    recycle_tx: rtrb::Producer<Arc<Vec<StereoFrame>>>,
}

impl PreviewRenderer {
    pub(super) fn new(
        frames: Arc<Vec<StereoFrame>>,
        sample_rate: u32,
        looping: bool,
        initial_level: u8,
        swap_rx: rtrb::Consumer<NextPreview>,
        recycle_tx: rtrb::Producer<Arc<Vec<StereoFrame>>>,
    ) -> Self {
        let rate = sample_rate.max(8_000) as usize;
        let stopped = frames.is_empty();
        let fade_out_frames = (rate / 160).clamp(32, 1024);
        let seek_fade_in_frames = (rate / 250).clamp(16, 512);
        let edge_fade_in_frames = (rate / 2000).clamp(8, 64);
        let mut renderer = Self {
            frames,
            at: 0,
            looping,
            stopped,
            paused: false,
            fade_in_remaining: 0,
            fade_in_total: 0,
            smoothed_level: f32::from(initial_level.min(100)) / 100.0,
            last_gain: 0.0,
            generation: 1,
            last_stop_seq: 0,
            last_rewind_seq: 0,
            last_seek_seq: 0,
            tails: [const { None }; MAX_FADE_TAILS],
            fade_out_frames,
            seek_fade_in_frames,
            edge_fade_in_frames,
            swap_rx,
            recycle_tx,
        };
        renderer.start_edge_fade_in();
        renderer
    }

    fn process_commands(&mut self, state: &PreviewState, next_looping: bool) -> bool {
        let mut latest_swap: Option<NextPreview> = None;
        while let Ok(next) = self.swap_rx.pop() {
            if let Some(skipped) = latest_swap.replace(next) {
                Self::retire_buffer(&self.frames, &mut self.recycle_tx, skipped.frames);
            }
        }
        let stop_seq = state.stop_seq.load(Acquire);
        let rewind_seq = state.rewind_seq.load(Acquire);
        let seek_seq = state.seek_seq.load(Acquire);
        let mut ops: [(u64, PendingOp); 4] = [(0, PendingOp::Stop); 4];
        let mut len = 0;
        if stop_seq > self.last_stop_seq {
            self.last_stop_seq = stop_seq;
            ops[len] = (stop_seq, PendingOp::Stop);
            len += 1;
        }
        if rewind_seq > self.last_rewind_seq {
            self.last_rewind_seq = rewind_seq;
            ops[len] = (rewind_seq, PendingOp::Rewind);
            len += 1;
        }
        if seek_seq > self.last_seek_seq {
            self.last_seek_seq = seek_seq;
            let target = state.seek_frame.load(Relaxed);
            ops[len] = (seek_seq, PendingOp::Seek(target));
            len += 1;
        }
        if let Some(next) = &latest_swap {
            ops[len] = (next.seq, PendingOp::Replace);
            len += 1;
        }
        ops[..len].sort_unstable_by_key(|(seq, _)| *seq);

        let mut interrupted = false;
        let mut reset_end = false;
        let mut swap = latest_swap;
        for &(_, op) in &ops[..len] {
            if !interrupted {
                interrupted = self.spawn_active_tail();
            }
            reset_end = true;
            match op {
                PendingOp::Stop => {
                    self.stopped = true;
                    self.start_fade_in(0);
                }
                PendingOp::Rewind => {
                    self.at = 0;
                    self.stopped = self.frames.is_empty();
                    self.start_edge_fade_in();
                }
                PendingOp::Seek(target) => {
                    if self.frames.is_empty() {
                        self.at = 0;
                        self.stopped = true;
                    } else {
                        self.at = target.min(self.frames.len() - 1);
                        self.stopped = false;
                        self.start_fade_in(self.seek_fade_in_frames);
                    }
                }
                PendingOp::Replace => {
                    if let Some(next) = swap.take() {
                        let old = std::mem::replace(&mut self.frames, next.frames);
                        Self::retire_buffer(&self.frames, &mut self.recycle_tx, old);
                        self.generation = next.generation;
                        self.looping = next.looping;
                        self.at = 0;
                        self.paused = false;
                        self.stopped = self.frames.is_empty();
                        self.smoothed_level = f32::from(next.level.min(100)) / 100.0;
                        self.last_gain = 0.0;
                        self.start_edge_fade_in();
                    }
                }
            }
        }
        self.looping = next_looping;

        let want_paused = state.paused.load(Relaxed);
        if !self.paused && want_paused {
            if !interrupted {
                self.spawn_active_tail();
            }
            self.paused = true;
            self.last_gain = 0.0;
        } else if self.paused && !want_paused {
            self.paused = false;
            self.start_fade_in(self.seek_fade_in_frames);
            reset_end = true;
        }

        if self.looping && !self.stopped && self.at >= self.frames.len() && !self.frames.is_empty()
        {
            self.at = 0;
            reset_end = true;
        }
        reset_end
    }

    fn render_frames(&mut self, block: &mut [StereoFrame], state: &PreviewState) {
        let target_level = f32::from(state.level.load(Relaxed).min(100)) / 100.0;
        let level_step = 1.0 / (self.fade_out_frames.max(1) as f32);
        for out in block.iter_mut() {
            let diff = target_level - self.smoothed_level;
            if diff.abs() <= level_step {
                self.smoothed_level = target_level;
            } else {
                self.smoothed_level += diff.signum() * level_step;
            }
            let mut sample = [0.0_f32; 2];
            self.mix_tails(&mut sample);
            if !self.stopped
                && !self.paused
                && let Some(source) = self.frames.get(self.at)
            {
                let fade_in = if self.fade_in_remaining > 0 {
                    let u = 1.0 - self.fade_in_remaining as f32 / self.fade_in_total.max(1) as f32;
                    self.fade_in_remaining -= 1;
                    smoothstep(u)
                } else {
                    1.0
                };
                let gain = self.smoothed_level * fade_in;
                self.last_gain = gain;
                sample[0] += source[0] * gain;
                sample[1] += source[1] * gain;
                self.at += 1;
                if self.looping && self.at >= self.frames.len() {
                    self.at = 0;
                }
            } else {
                self.last_gain = 0.0;
            }
            *out = sample;
        }
    }

    fn mix_tails(&mut self, out: &mut StereoFrame) {
        for slot in &mut self.tails {
            let Some(tail) = slot.as_mut() else {
                continue;
            };
            if tail.remaining > 0
                && let Some(source) = tail.frames.get(tail.at)
            {
                let fade =
                    tail.start_gain * smoothstep(tail.remaining as f32 / tail.total.max(1) as f32);
                out[0] += source[0] * fade;
                out[1] += source[1] * fade;
                tail.at += 1;
                if tail.looping && tail.at >= tail.frames.len() {
                    tail.at = 0;
                }
                tail.remaining -= 1;
            } else {
                tail.remaining = 0;
            }
            if tail.remaining == 0
                && let Some(done) = slot.take()
            {
                Self::retire_buffer(&self.frames, &mut self.recycle_tx, done.frames);
            }
        }
    }

    fn spawn_active_tail(&mut self) -> bool {
        if self.stopped || self.paused || self.at >= self.frames.len() || self.last_gain <= 1e-6 {
            return false;
        }
        let tail = FadeTail {
            frames: self.frames.clone(),
            at: self.at,
            looping: self.looping,
            remaining: self.fade_out_frames,
            total: self.fade_out_frames,
            start_gain: self.last_gain,
        };
        if let Some(empty) = self.tails.iter_mut().find(|slot| slot.is_none()) {
            *empty = Some(tail);
        } else if let Some((idx, _)) = self
            .tails
            .iter()
            .enumerate()
            .filter_map(|(i, s)| s.as_ref().map(|t| (i, t.remaining)))
            .min_by_key(|(_, rem)| *rem)
            && let Some(evicted) = self.tails[idx].replace(tail)
        {
            Self::retire_buffer(&self.frames, &mut self.recycle_tx, evicted.frames);
        }
        true
    }

    fn retire_buffer(
        current: &Arc<Vec<StereoFrame>>,
        recycle_tx: &mut rtrb::Producer<Arc<Vec<StereoFrame>>>,
        frames: Arc<Vec<StereoFrame>>,
    ) {
        // When `current` still shares this allocation, strong_count >= 2 guarantees zero free.
        if !Arc::ptr_eq(&frames, current) {
            let _ = recycle_tx.push(frames);
        }
    }

    fn start_edge_fade_in(&mut self) {
        let non_zero_start = self
            .frames
            .first()
            .is_some_and(|f| f[0].abs().max(f[1].abs()) > EDGE_CLICK_THRESHOLD);
        self.start_fade_in(if non_zero_start {
            self.edge_fade_in_frames
        } else {
            0
        });
    }

    fn start_fade_in(&mut self, frames: usize) {
        self.fade_in_remaining = frames;
        self.fade_in_total = frames;
    }

    fn has_pending_commands(&self, state: &PreviewState) -> bool {
        state.stop_seq.load(Acquire) != self.last_stop_seq
            || state.rewind_seq.load(Acquire) != self.last_rewind_seq
            || state.seek_seq.load(Acquire) != self.last_seek_seq
            || !self.swap_rx.is_empty()
    }
}

fn smoothstep(u: f32) -> f32 {
    let u = u.clamp(0.0, 1.0);
    u * u * (3.0 - 2.0 * u)
}

pub(super) fn build_stream<T: SizedSample + FromSample<f32>>(
    device: &cpal::Device,
    setup: &StreamSetup,
    mut renderer: PreviewRenderer,
    state: Arc<PreviewState>,
) -> Result<cpal::Stream, String> {
    let channels = usize::from(setup.config.channels);
    let first = usize::from(setup.first_channel);
    let rate = f64::from(setup.config.sample_rate);
    let failed = state.clone();
    let mut playback_end: Option<cpal::StreamInstant> = None;
    let mut block = [[0.0; 2]; 256];
    let mut output_monitor = crate::audio::output::Monitor::new(
        crate::audio::safety::Source::Preview,
        setup.config.sample_rate,
    );
    let mut priority = crate::audio::priority::Priority::stream();
    device
        .build_output_stream(
            setup.config.clone(),
            move |output: &mut [T], info: &cpal::OutputCallbackInfo| {
                output_monitor.begin();
                priority.entered();
                let timing = info.timestamp();
                let looping = state.looping.load(Relaxed);
                if renderer.process_commands(&state, looping) {
                    playback_end = None;
                }
                let remaining = renderer.frames.len().saturating_sub(renderer.at);
                if !renderer.looping
                    && !renderer.stopped
                    && !renderer.paused
                    && playback_end.is_none()
                    && remaining <= output.len() / channels.max(1)
                {
                    let last_block = timing.playback.max(timing.callback);
                    let duration = Duration::from_secs_f64(remaining as f64 / rate);
                    playback_end = Some(last_block.checked_add(duration).unwrap_or(last_block));
                }
                for chunk in output.chunks_mut(block.len() * channels) {
                    let count = chunk.len() / channels;
                    renderer.render_frames(&mut block[..count], &state);
                    output_monitor.write(chunk, &block[..count], channels, first);
                }
                output_monitor.finish(output);
                state.position.store(renderer.at, Relaxed);
                let requested_gen = state.requested_gen.load(Acquire);
                let tails_done = renderer.tails.iter().all(Option::is_none);
                let done_by_stop = renderer.stopped && tails_done;
                let done_by_end = !renderer.looping
                    && renderer.at >= renderer.frames.len()
                    && tails_done
                    && playback_end.is_some_and(|end| timing.callback >= end);
                if (done_by_stop || done_by_end)
                    && renderer.generation == requested_gen
                    && !renderer.has_pending_commands(&state)
                {
                    renderer.stopped = true;
                    playback_end = None;
                    state.finished_gen.store(renderer.generation, Release);
                    state.playback.store(FINISHED, Relaxed);
                }
            },
            move |error| {
                if crate::audio::priority::recovered(error.kind()) {
                    return;
                }
                failed.failed.store(true, Relaxed);
            },
            None,
        )
        .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::super::seek_target_frame;
    use super::{COMMAND_CAPACITY, NextPreview, PreviewRenderer, PreviewState, RECYCLE_CAPACITY};
    use crate::audio::sample_warp::estimate_loop_bpm;
    use elevate::StereoFrame;
    use std::sync::{Arc, Weak, atomic::Ordering::Relaxed};

    fn test_renderer(
        frames: Arc<Vec<StereoFrame>>,
        rate: u32,
        level: u8,
    ) -> (
        PreviewRenderer,
        Arc<PreviewState>,
        rtrb::Producer<NextPreview>,
        rtrb::Consumer<Arc<Vec<StereoFrame>>>,
    ) {
        let state = PreviewState::new(false, level);
        let (swap_tx, swap_rx) = rtrb::RingBuffer::new(COMMAND_CAPACITY);
        let (recycle_tx, recycle_rx) = rtrb::RingBuffer::new(RECYCLE_CAPACITY);
        let renderer = PreviewRenderer::new(frames, rate, false, level, swap_rx, recycle_tx);
        (renderer, state, swap_tx, recycle_rx)
    }

    fn max_step_delta(samples: &[StereoFrame]) -> f32 {
        samples
            .windows(2)
            .map(|pair| {
                (pair[1][0] - pair[0][0])
                    .abs()
                    .max((pair[1][1] - pair[0][1]).abs())
            })
            .fold(0.0_f32, f32::max)
    }

    #[test]
    fn seek_target_frame_clamps_to_valid_bounds() {
        assert_eq!(seek_target_frame(0, 0.5), None);
        assert_eq!(seek_target_frame(100, f64::NAN), None);
        assert_eq!(seek_target_frame(100, -0.4), Some(0));
        assert_eq!(seek_target_frame(100, 0.5), Some(50));
        assert_eq!(seek_target_frame(100, 1.5), Some(99));
    }

    #[test]
    fn loop_bpm_estimation_detects_standard_bars_for_tempo_sync() {
        // 2.0 seconds at 48 kHz = 1 bar of 4 beats at 120 BPM.
        let estimated = estimate_loop_bpm(96_000, 48_000, 128.0);
        assert!((estimated - 120.0).abs() <= 0.5, "got {estimated}");
    }

    #[test]
    fn retrigger_crossfades_cleanly_even_on_non_zero_dc_wave() {
        let wave = Arc::new(vec![[0.8, -0.8]; 4096]);
        let (mut renderer, state, _, _) = test_renderer(wave, 48_000, 100);
        let mut block1 = [[0.0; 2]; 256];
        renderer.process_commands(&state, false);
        renderer.render_frames(&mut block1, &state);

        // Retrigger mid-waveform while output is at +0.8 / -0.8.
        let seq = state.bump_seq();
        state.rewind_seq.store(seq, Relaxed);
        let mut block2 = [[0.0; 2]; 512];
        renderer.process_commands(&state, false);
        renderer.render_frames(&mut block2, &state);

        let boundary = [*block1.last().unwrap(), block2[0]];
        assert!(
            max_step_delta(&boundary) < 0.08,
            "step click at retrigger boundary: {}",
            max_step_delta(&boundary)
        );
        assert!(
            max_step_delta(&block2) < 0.08,
            "discontinuity inside retrigger crossfade: {}",
            max_step_delta(&block2)
        );
    }

    #[test]
    fn seek_crossfades_across_polarity_inversion() {
        let mut wave = vec![[0.8, 0.8]; 2048];
        wave.extend(vec![[-0.8, -0.8]; 2048]);
        let (mut renderer, state, _, _) = test_renderer(Arc::new(wave), 48_000, 100);
        let mut block1 = [[0.0; 2]; 256];
        renderer.process_commands(&state, false);
        renderer.render_frames(&mut block1, &state);

        state.seek_frame.store(2048, Relaxed);
        let seq = state.bump_seq();
        state.seek_seq.store(seq, Relaxed);
        let mut block2 = [[0.0; 2]; 512];
        renderer.process_commands(&state, false);
        renderer.render_frames(&mut block2, &state);

        let boundary = [*block1.last().unwrap(), block2[0]];
        assert!(max_step_delta(&boundary) < 0.02);
        assert!(max_step_delta(&block2) < 0.02);
    }

    #[test]
    fn replace_retires_old_buffer_for_off_rt_drop_and_crossfades() {
        let wave_a = Arc::new(vec![[0.7, 0.7]; 4096]);
        let weak_a: Weak<Vec<StereoFrame>> = Arc::downgrade(&wave_a);
        let (mut renderer, state, mut swap_tx, mut recycle_rx) = test_renderer(wave_a, 48_000, 100);

        let mut block1 = [[0.0; 2]; 256];
        renderer.process_commands(&state, false);
        renderer.render_frames(&mut block1, &state);

        let wave_b = Arc::new(vec![[-0.7, -0.7]; 4096]);
        let seq = state.bump_seq();
        swap_tx
            .push(NextPreview {
                frames: wave_b,
                looping: false,
                level: 100,
                generation: 2,
                seq,
            })
            .unwrap();

        let mut block2 = [[0.0; 2]; 512];
        renderer.process_commands(&state, false);
        renderer.render_frames(&mut block2, &state);

        let boundary = [*block1.last().unwrap(), block2[0]];
        assert!(max_step_delta(&boundary) < 0.08);
        assert!(max_step_delta(&block2) < 0.08);
        // Old allocation must stay alive inside `recycle_rx` until dropped on the UI thread.
        assert!(weak_a.upgrade().is_some());
        while recycle_rx.pop().is_ok() {}
        assert!(weak_a.upgrade().is_none());
    }

    #[test]
    fn stop_and_pause_fade_out_smoothly_without_hard_cut() {
        let wave = Arc::new(vec![[0.6, -0.6]; 4096]);
        let (mut renderer, state, _, _) = test_renderer(wave, 48_000, 100);
        let mut block1 = [[0.0; 2]; 256];
        renderer.process_commands(&state, false);
        renderer.render_frames(&mut block1, &state);

        state.paused.store(true, Relaxed);
        let mut pause_block = [[0.0; 2]; 512];
        renderer.process_commands(&state, false);
        renderer.render_frames(&mut pause_block, &state);
        let boundary = [*block1.last().unwrap(), pause_block[0]];
        assert!(max_step_delta(&boundary) < 0.06);
        assert_eq!(*pause_block.last().unwrap(), [0.0, 0.0]);

        state.paused.store(false, Relaxed);
        let mut resume_block = [[0.0; 2]; 512];
        renderer.process_commands(&state, false);
        renderer.render_frames(&mut resume_block, &state);
        assert_eq!(resume_block[0], [0.0, 0.0]);
        assert!(max_step_delta(&resume_block) < 0.06);

        let seq = state.bump_seq();
        state.stop_seq.store(seq, Relaxed);
        let mut stop_block = [[0.0; 2]; 512];
        renderer.process_commands(&state, false);
        renderer.render_frames(&mut stop_block, &state);
        let stop_boundary = [*resume_block.last().unwrap(), stop_block[0]];
        assert!(max_step_delta(&stop_boundary) < 0.06);
        assert_eq!(*stop_block.last().unwrap(), [0.0, 0.0]);
    }
}
