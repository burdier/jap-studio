//! Repeat a section across the Arrangement. Compute all windows before editing any lane.
use super::{Timeline, loop_beats};
use crate::{audio::AudioClip, ui::DawApp};
use elevate::musical::{
    clip::{ClipId, MidiClip},
    sample_edit::ClipFade,
    time::PPQ,
    track_automation::{AutomationLane, AutomationPoint, MAX_AUTOMATION_POINTS},
};
use std::collections::HashMap;

const EPS: f64 = 1e-7;
const MAX_CLIPS: usize = 4096;
pub(in crate::ui) const MAX_COPIES: u16 = 128;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub(in crate::ui) enum Pace {
    #[default]
    Even,
    Faster,
    Slower,
}
#[derive(Clone)]
pub(in crate::ui) struct Repeat {
    pub range: (i64, i64),
    pub count: u16,
    pub pace: Pace,
    pub factor: u8,
    pub typing: bool,
    pub error: Option<String>,
}

impl Repeat {
    pub fn new(range: (i64, i64)) -> Self {
        Self {
            range,
            count: 4,
            pace: Pace::Even,
            factor: 4,
            typing: false,
            error: None,
        }
    }

    // Absolute offsets in ticks. The original and the last retrigger play in full.
    pub fn edges(&self) -> Result<Vec<i64>, String> {
        let (start, end) = self.range;
        if start < 0 || end <= start || !(1..=MAX_COPIES).contains(&self.count) {
            return Err(format!("Choose 1–{MAX_COPIES} additional repeats"));
        }
        let len = end - start;
        let exponent = match self.pace {
            Pace::Even => 0.,
            Pace::Faster => -1.,
            Pace::Slower => 1.,
        };
        let mut edges = vec![end];
        for i in 1..=self.count {
            let step = if i == self.count {
                len
            } else {
                let progress = f64::from(i) / f64::from(self.count - 1);
                (len as f64 * f64::from(self.factor).powf(exponent * progress)).round() as i64
            };
            if step < 1 {
                return Err("Select a longer region or reduce the ramp".into());
            }
            edges.push(
                edges
                    .last()
                    .unwrap()
                    .checked_add(step)
                    .ok_or("Region too long")?,
            );
        }
        Ok(edges)
    }
}

#[derive(Clone, Copy)]
struct Window {
    start: f64,
    end: f64,
    dest: f64,
}
impl Window {
    // A trimmed loop can begin in the middle of a cycle. Emit that fragment
    // separately so subsequent cycles restart at their original offset.
    fn parts(
        self,
        at: f64,
        end: f64,
        cycle: f64,
        looped: bool,
        mut emit: impl FnMut(f64, f64, f64),
    ) {
        let from = self.start.max(at);
        let len = self.end.min(end) - from;
        if len <= EPS || cycle <= EPS {
            return;
        }
        let dest = self.dest + (from - self.start);
        let mut offset = from - at;
        if looped {
            offset = offset.rem_euclid(cycle);
            if cycle - offset < EPS {
                offset = 0.;
            }
            if offset > EPS && len > cycle - offset + EPS {
                let first = cycle - offset;
                emit(dest, offset, first);
                emit(dest + first, 0., len - first);
                return;
            }
        }
        emit(dest, offset, len);
    }
}

// Short edge fades at new cuts only. An existing user fade takes precedence.
fn soften(clip: &mut AudioClip, side: usize) {
    let start = (clip.trim_start * 1e6).round() as i64;
    let len = (clip.length_seconds() * 1e6).round() as i64;
    let span = 1500.min(len / 8);
    let fade = &mut clip.processing.edit.fades[side];
    if span < 50 || fade.active() {
        return;
    }
    let pos = if side == 0 { start } else { start + len - span };
    *fade = ClipFade {
        start_us: pos,
        end_us: pos + span,
        bend: 0,
    };
}

fn repeat_lane(
    lane: &mut AutomationLane,
    windows: &[Window],
    end: f64,
    extra: f64,
) -> Result<(), String> {
    if lane.is_empty() {
        return Ok(());
    }
    let start = windows[0].start;
    let points = lane.points();
    if points.last().unwrap().beat <= start || points[0].beat > end {
        lane.shift_from(end, extra);
        return Ok(());
    }
    let mut next = points.to_vec();
    for p in &mut next {
        if p.beat >= end {
            p.beat += extra;
        }
    }
    let sample = |at, dest| AutomationPoint::new(dest, lane.evaluate(at).unwrap());
    let tick = 1. / PPQ as f64;
    next.push(sample(end, end - tick));
    next.push(sample(end, end + extra));
    let first = points.partition_point(|p| p.beat < start);
    for w in windows {
        let last = points.partition_point(|p| p.beat < w.end);
        if next.len() + last - first > MAX_AUTOMATION_POINTS {
            return Err("Too many automation points. Reduce repeats".into());
        }
        next.push(sample(start, w.dest));
        for point in &points[first..last] {
            let mut p = *point;
            p.beat = w.dest + (point.beat - start);
            next.push(p);
        }
        if w.end - start > tick {
            next.push(sample(w.end - tick, w.dest + (w.end - start) - tick));
        }
    }
    *lane = AutomationLane::restore(next)?;
    Ok(())
}

impl Timeline {
    pub(in crate::ui) fn repeat_time(&mut self, settings: &Repeat) -> Result<f64, String> {
        let edges = settings.edges()?;
        let (a, b) = settings.range;
        let (start, end) = loop_beats(settings.range);
        let extra_ticks = edges.last().unwrap() - b;
        let extra = extra_ticks as f64 / PPQ as f64;
        let bps = self.tempo.beats_per_second();
        let bpm = self.tempo.bpm();
        let windows: Vec<_> = edges
            .windows(2)
            .map(|w| Window {
                start,
                end: end.min(start + (w[1] - w[0]) as f64 / PPQ as f64),
                dest: w[0] as f64 / PPQ as f64,
            })
            .collect();
        let mut audio = Vec::<AudioClip>::new();
        let mut midi = Vec::<MidiClip>::new();
        let total = self.audio_clip_count() + self.midi_clips().count();
        let tail = Window {
            start: end,
            end: f64::INFINITY,
            dest: end + extra,
        };
        let mut roots = vec![HashMap::<ClipId, ClipId>::new(); windows.len()];
        let mut found = false;
        for clip in self.audio_clips() {
            let last = clip.end_beat(bpm);
            if clip.props.locked && last > start + EPS {
                return Err("Unlock affected clips before repeating project time".into());
            }
            if last <= start + EPS || clip.start_beat >= end - EPS {
                continue;
            }
            found = true;
            for (index, w) in windows.iter().chain([&tail]).enumerate() {
                w.parts(
                    clip.start_beat,
                    last,
                    clip.cycle_seconds() * bps,
                    clip.props.looped,
                    |at, offset, len| {
                        let mut copy = clip.duplicate();
                        copy.trim_start += offset / bps;
                        copy.trim_len = Some(len / bps);
                        copy.start_beat = at;
                        copy.processing.edit.crossfade = clip.processing.edit.crossfade;
                        if let Some(map) = roots.get_mut(index) {
                            let root = *map.entry(clip.crossfade_root()).or_insert(copy.id);
                            if root != copy.id {
                                copy.processing.edit.crossfade_root = Some(root);
                            }
                            if let Some(link) = &mut copy.processing.edit.crossfade {
                                link.from = *map.entry(link.from).or_insert_with(ClipId::fresh);
                            }
                        } else {
                            copy.processing.edit.crossfade_root = Some(clip.crossfade_root());
                        }
                        if offset > EPS {
                            soften(&mut copy, 0);
                        }
                        if w.end < last - EPS {
                            soften(&mut copy, 1);
                        }
                        audio.push(copy);
                    },
                );
            }
            if total + audio.len() > MAX_CLIPS {
                return Err("Too many clips. Reduce repeats".into());
            }
        }
        for clip in self.midi_clips() {
            let last = clip.end_beat();
            if clip.props.locked && last > start + EPS {
                return Err("Unlock affected clips before repeating project time".into());
            }
            if last <= start + EPS || clip.start_beat >= end - EPS {
                continue;
            }
            found = true;
            for w in windows.iter().chain([&tail]) {
                w.parts(
                    clip.start_beat,
                    last,
                    clip.cycle_beats(),
                    clip.props.looped,
                    |at, offset, len| {
                        let mut copy = clip.duplicate();
                        copy.trim_start += offset;
                        copy.trim_len = Some(len);
                        copy.start_beat = at;
                        midi.push(copy);
                    },
                );
            }
            if total + audio.len() + midi.len() > MAX_CLIPS {
                return Err("Too many clips. Reduce repeats".into());
            }
        }
        if !found {
            return Err("Select a region containing audio or MIDI".into());
        }
        let mut automation = self.automation.clone();
        for track in automation.tracks.values_mut() {
            for lane in [&mut track.volume, &mut track.pan]
                .into_iter()
                .chain(track.extra.values_mut())
            {
                repeat_lane(lane, &windows, end, extra)?;
            }
        }
        let mut nav = self.navigation.clone();
        nav.markers.clear();
        for (&tick, label) in &self.navigation.markers {
            let shifted = if tick >= b {
                tick.checked_add(extra_ticks)
                    .ok_or("Locator out of range")?
            } else {
                tick
            };
            nav.markers.insert(shifted, label.clone());
        }
        for pair in edges.windows(2) {
            for (&tick, label) in self
                .navigation
                .markers
                .range(a..a + (pair[1] - pair[0]).min(b - a))
            {
                nav.markers.insert(pair[0] + (tick - a), label.clone());
            }
        }
        if let Some((s, e)) = nav.loop_region {
            let shift = |t: i64| t.checked_add(extra_ticks).ok_or("Loop out of range");
            nav.loop_region = Some((
                if s >= b { shift(s)? } else { s },
                if e >= b { shift(e)? } else { e },
            ));
        }
        // Commit after every lane has passed validation.
        for clip in self.audio_clips_mut() {
            if clip.start_beat >= end - EPS {
                clip.start_beat += extra;
            } else if clip.end_beat(bpm) > end + EPS {
                clip.trim_len = Some((end - clip.start_beat) / bps);
                soften(clip, 1);
            }
        }
        for clip in self.midi_clips_mut() {
            if clip.start_beat >= end - EPS {
                clip.start_beat += extra;
            } else if clip.end_beat() > end + EPS {
                clip.trim_len = Some(end - clip.start_beat);
            }
        }
        self.other_audio_clips.extend(audio);
        self.other_midi_clips.extend(midi);
        self.navigation = nav;
        self.automation = automation;
        self.time_selection = Some((b, b + extra_ticks));
        self.edit_beat = start;
        self.selected_audio.clear();
        self.selected_midi.clear();
        self.focused_audio = None;
        self.overlap.clear_selection();
        self.mark_history_dirty();
        Ok(extra)
    }
}

impl DawApp {
    pub(in crate::ui) fn apply_repeat(&mut self) {
        let Some(settings) = self.timeline.repeat.clone() else {
            return;
        };
        let result = if self.is_any_recording() {
            Err("Stop recording before editing project time".to_owned())
        } else {
            self.timeline.repeat_time(&settings)
        };
        match result {
            Err(e) => self.timeline.repeat.as_mut().unwrap().error = Some(e),
            Ok(extra) => {
                self.timeline.repeat = None;
                self.timeline.region_tool = false;
                self.finish_time_insert("Repeat project region");
                self.status_message = format!(
                    "{} repeats · All tracks · +{extra:.2} beats · Undo Ctrl+Z",
                    settings.count
                );
            }
        }
    }
}
