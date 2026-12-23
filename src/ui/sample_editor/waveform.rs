//! Channel detail belongs to the opened editor. The arrangement keeps its compact peaks.
use super::{AudioPage, DawApp};
use crate::audio::AudioFile;
use gpui::{AppContext, Context, Task};
use std::sync::{Arc, Weak};

const BLOCK: usize = 128;
const GROUP: usize = 32;

#[derive(Default, Clone, Copy)]
pub(in crate::ui) struct Level {
    pub min: f32,
    pub max: f32,
    pub energy: f32,
}

impl Level {
    fn add(&mut self, v: f32) {
        self.min = self.min.min(v);
        self.max = self.max.max(v);
        self.energy += v * v;
    }
    fn merge(&mut self, next: Self) {
        self.min = self.min.min(next.min);
        self.max = self.max.max(next.max);
        self.energy += next.energy;
    }
}

type Stereo = [Level; 2];
fn merge(sum: &mut Stereo, next: Stereo) {
    sum[0].merge(next[0]);
    sum[1].merge(next[1]);
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct SliceRequest {
    start: usize,
    end: usize,
    count: usize,
    transients: bool,
}

#[derive(Default)]
pub(in crate::ui) struct WaveCache {
    source: Weak<AudioFile>,
    task: Option<Task<()>>,
    data: Option<Arc<Channels>>,
    slices: Option<SliceRequest>,
    slice_job: Option<Task<()>>,
    cuts: Arc<[usize]>,
}

impl WaveCache {
    pub fn chop_cuts(&self, file: &Arc<AudioFile>) -> Arc<[usize]> {
        if self.source.as_ptr() == Arc::as_ptr(file) {
            self.cuts.clone()
        } else {
            Arc::default()
        }
    }

    pub fn for_file(&self, file: &Arc<AudioFile>) -> Option<Arc<Channels>> {
        if self.source.as_ptr() == Arc::as_ptr(file) {
            self.data.clone()
        } else {
            None
        }
    }
}

pub(in crate::ui) struct Channels {
    blocks: Vec<Stereo>,
    groups: Vec<Stereo>,
    pub mono: bool,
}

impl Channels {
    fn build(frames: &[[f32; 2]]) -> Self {
        let mut mono = true;
        let blocks: Vec<_> = frames
            .chunks_exact(BLOCK)
            .map(|chunk| {
                let mut levels = Stereo::default();
                for &[l, r] in chunk {
                    mono &= l == r;
                    levels[0].add(l);
                    levels[1].add(r);
                }
                levels
            })
            .collect();
        mono &= frames[blocks.len() * BLOCK..].iter().all(|s| s[0] == s[1]);
        let groups = blocks
            .chunks_exact(GROUP)
            .map(|block| {
                let mut sum = Stereo::default();
                for &b in block {
                    merge(&mut sum, b);
                }
                sum
            })
            .collect();
        Self {
            blocks,
            groups,
            mono,
        }
    }

    // Read partial blocks from PCM. A transient outside the selected trim must
    // never appear at a selection edge, even on a several-minute recording.
    pub fn levels(&self, frames: &[[f32; 2]], mut start: usize, end: usize) -> Stereo {
        let mut result = Stereo::default();
        while start < end {
            let left = end - start;
            if left >= GROUP * BLOCK && start.is_multiple_of(GROUP * BLOCK) {
                merge(&mut result, self.groups[start / (GROUP * BLOCK)]);
                start += GROUP * BLOCK;
            } else if left >= BLOCK && start.is_multiple_of(BLOCK) {
                merge(&mut result, self.blocks[start / BLOCK]);
                start += BLOCK;
            } else {
                let [l, r] = frames[start];
                result[0].add(l);
                result[1].add(r);
                start += 1;
            }
        }
        result
    }
}

impl DawApp {
    pub(in crate::ui) fn sync_editor_waveform(&mut self, cx: &mut Context<Self>) {
        let Some(clip) = self.edited_sample() else {
            let editor = &self.timeline.sample_editor;
            if editor.id.is_some()
                || editor.waveform.data.is_some()
                || editor.waveform.task.is_some()
            {
                self.close_audio_editor();
            }
            return;
        };
        let source = Arc::downgrade(&clip.file);
        if self.shown_sample().is_none() {
            return;
        }
        if self.timeline.sample_editor.waveform.source.ptr_eq(&source) {
            self.sync_chop_preview(cx);
            return;
        }
        let file = clip.file.clone();
        let task = cx.background_spawn(async move { Arc::new(Channels::build(&file.frames)) });
        let key = source.clone();
        let pending = cx.spawn(async move |app, cx| {
            let channels = task.await;
            let _ = app.update(cx, |app, cx| {
                let cache = &mut app.timeline.sample_editor.waveform;
                if cache.source.ptr_eq(&key) {
                    cache.data = Some(channels);
                    cache.task = None;
                    cx.notify();
                }
            });
        });
        self.timeline.sample_editor.waveform = WaveCache {
            source,
            data: None,
            task: Some(pending),
            ..WaveCache::default()
        };
        self.sync_chop_preview(cx);
    }

    // Transient detection can scan minutes of audio. A pointer move or a
    // playback tick should only paint the markers already computed.
    fn sync_chop_preview(&mut self, cx: &mut Context<Self>) {
        let Some(c) = self.edited_sample() else {
            return;
        };
        let editor = &self.timeline.sample_editor;
        if editor.tab != AudioPage::Chop {
            return;
        }
        let (start, end) = editor.span(c, editor.selection);
        let count = self.pattern_editor.mpc.chop_slices;
        let transients = self.pattern_editor.mpc.chop_transients;
        let request = SliceRequest {
            start,
            end,
            count,
            transients,
        };
        if editor.waveform.slices == Some(request) {
            return;
        }
        let file = c.file.clone();
        let source = Arc::downgrade(&file);
        let dragging = editor.anchor.is_some();
        let cache = &mut self.timeline.sample_editor.waveform;
        if cache.slices.take().is_some() {
            cache.cuts = Arc::default();
            cache.slice_job = None;
        }
        if dragging || start >= end {
            return;
        }
        cache.slices = Some(request);
        let job = cx.background_spawn(async move {
            let len = file.frames.len() as f64;
            crate::audio::sample_warp::slice_ranges(
                &file.frames,
                file.sample_rate,
                start,
                end,
                count,
                transients,
            )
            .into_iter()
            .map(|(p, _)| (f64::from(p) * 0.01 * len).round() as usize)
            .collect::<Arc<[usize]>>()
        });
        cache.slice_job = Some(cx.spawn(async move |app, cx| {
            let cuts = job.await;
            let _ = app.update(cx, |app, cx| {
                let cache = &mut app.timeline.sample_editor.waveform;
                if cache.source.ptr_eq(&source) && cache.slices == Some(request) {
                    cache.cuts = cuts;
                    cache.slice_job = None;
                    cx.notify();
                }
            });
        }));
    }

    pub(in crate::ui) fn move_sample_view(&mut self, x: gpui::Pixels) {
        let Some(c) = self.shown_sample() else { return };
        let e = &self.timeline.sample_editor;
        let (lo, hi) = e.visible(c);
        let (a, b) = e.span(c, e.zoom);
        let span = b - a;
        if span == 0 || span == hi - lo {
            return;
        }
        let bar = e.overview.get();
        let unit = (f32::from(x - bar.left()) / f32::from(bar.size.width).max(1.)).clamp(0., 1.);
        let center = lo + (unit as f64 * (hi - lo) as f64).round() as usize;
        let start = center.saturating_sub(span / 2).clamp(lo, hi - span);
        self.timeline.sample_editor.zoom = Some((start, start + span));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn independent_channel_peaks_and_rms_respect_the_exact_trim() {
        let mut pcm = vec![[0.25, -0.5]; BLOCK * GROUP * 3 + 17];
        pcm[76] = [1., -1.];
        let end = pcm.len() - 1;
        pcm[end] = [-1., 1.];
        let map = Channels::build(&pcm);
        assert!(!map.mono);
        for (a, b) in [(77, end), (4096, 8192), (301, 338), (end - 1, end)] {
            let [l, r] = map.levels(&pcm, a, b);
            assert_eq!((l.max, l.min, r.max, r.min), (0.25, 0., 0., -0.5));
            assert_eq!(l.energy, (b - a) as f32 / 16.);
            assert_eq!(r.energy, (b - a) as f32 / 4.);
        }
    }
    #[test]
    fn mono_detection_includes_the_last_partial_block() {
        let mut samples = vec![[0.1; 2]; BLOCK + 1];
        assert!(Channels::build(&samples).mono);
        samples[BLOCK][1] = -0.1;
        assert!(!Channels::build(&samples).mono);
    }
}
