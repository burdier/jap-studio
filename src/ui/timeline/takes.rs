//! A comp edit points part of a clip at another pass of the same recording.
use super::Timeline;
use elevate::musical::{clip::ClipId, takes::Takes, time::PPQ};
#[derive(Clone, Copy)]
pub(in crate::ui) struct TakeTarget {
    pub id: ClipId,
    pub stack: Takes,
    pub trim: f64,
    pub range: (f64, f64),
    pub duration: f64,
    audio: bool,
}
impl TakeTarget {
    pub fn part(self) -> bool {
        self.range.0 > 1e-8 || self.range.1 < self.duration - 1e-8
    }
    pub fn window(self, index: usize) -> Option<(f64, f64, f64)> {
        self.stack
            .window(self.trim, self.range.0, self.range.1, index)
    }
}
impl Timeline {
    pub(in crate::ui) fn take_target(&self, row: usize) -> Option<TakeTarget> {
        let region = self
            .visible_time_selection()
            .map(|(a, b)| (a as f64 / PPQ as f64, b as f64 / PPQ as f64));
        let audio = self.audio_clips().map(|c| {
            (
                c.id,
                c.props,
                c.track,
                c.start_beat,
                c.trim_start,
                c.length_seconds(),
                c.file.duration(),
                true,
            )
        });
        let midi = self.midi_clips().map(|c| {
            (
                c.id,
                c.props,
                c.track,
                c.start_beat,
                c.trim_start,
                c.duration_beats(),
                c.pattern_beats(),
                false,
            )
        });
        let mut targets = audio.chain(midi).filter_map(
            |(id, props, track, start, trim, duration, source_len, audio)| {
                let stack = props.takes?;
                let rate = if audio { self.tempo.bpm() / 60. } else { 1. };
                let selected = if audio {
                    self.selected_audio.contains(&id)
                } else {
                    self.selected_midi.contains(&id)
                };
                if !selected
                    && (track != row
                        || region.is_none()
                        || !self.selected_audio.is_empty()
                        || !self.selected_midi.is_empty())
                {
                    return None;
                }
                let current = stack.index(trim);
                if props.locked
                    || props.looped
                    || current >= stack.count()
                    || stack.length > source_len + 1e-7
                    || trim + duration > stack.start(current + 1) + 1e-7
                {
                    return None;
                }
                let range = region.map_or((0., duration), |(a, b)| {
                    (
                        ((a - start) / rate).max(0.),
                        ((b - start) / rate).min(duration),
                    )
                });
                if range.1 - range.0 < 1e-8 {
                    return None;
                }
                Some(TakeTarget {
                    id,
                    stack,
                    trim,
                    range,
                    duration,
                    audio,
                })
            },
        );
        let first = targets.next()?;
        targets.next().is_none().then_some(first)
    }

    pub(in crate::ui) fn select_whole_take(&mut self, target: TakeTarget) {
        self.time_selection = None;
        self.selected_audio.clear();
        self.selected_midi.clear();
        if target.audio {
            self.activate_audio_clip_by_id(target.id, true);
            self.selected_audio = vec![target.id];
        } else {
            self.focused_audio = None;
            self.focus_midi_clip(target.id);
            self.selected_midi = vec![target.id];
        }
    }

    pub(in crate::ui) fn choose_take(&mut self, target: TakeTarget, index: usize) -> bool {
        let Some((a, b, src)) = target.window(index) else {
            return false;
        };
        let id = target.id;
        let rate = if target.audio {
            self.tempo.bpm() / 60.
        } else {
            1.
        };
        // Retain the chosen clip identity. Adjacent pieces reference the same source.
        macro_rules! splice {
            ($clip:expr,$rest:ident) => {{
                let Some(clip) = $clip else { return false };
                if clip.props.locked
                    || clip.props.takes != Some(target.stack)
                    || clip.trim_start != target.trim
                {
                    return false;
                }
                let mut sides = Vec::new();
                if a > 1e-8 {
                    let mut left = clip.duplicate();
                    left.trim_len = Some(a);
                    sides.push(left);
                }
                if target.duration - b > 1e-8 {
                    let mut right = clip.duplicate();
                    right.start_beat += b * rate;
                    right.trim_start += b;
                    right.trim_len = Some(target.duration - b);
                    sides.push(right);
                }
                clip.start_beat += a * rate;
                clip.trim_start = src;
                clip.trim_len = Some(b - a);
                self.$rest.extend(sides);
            }};
        }
        if target.audio {
            self.activate_audio_clip_by_id(id, true);
            splice!(self.clip.as_mut().filter(|c| c.id == id), other_audio_clips);
            self.selected_audio = vec![id];
            self.selected_midi.clear();
        } else {
            self.focus_midi_clip(id);
            splice!(
                self.midi_clip.as_mut().filter(|c| c.id == id),
                other_midi_clips
            );
            self.focused_audio = None;
            self.selected_midi = vec![id];
            self.selected_audio.clear();
        }
        self.mark_history_dirty();
        true
    }
}
