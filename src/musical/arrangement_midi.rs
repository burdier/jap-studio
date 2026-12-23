//! Absolute MIDI clip plan across multiple tracks; unaware of devices or UI.
use super::{
    clip::MidiClip,
    model::InstrumentId,
    scheduler::{PreparedPattern, ScheduledEvent},
    time::{FrameWindow, TimeBase},
    track::{Track, TrackId},
};
use std::collections::HashMap;
mod changes;
mod hilo;
pub use changes::NoteChange;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ArrangementEvent {
    pub track: TrackId,
    pub instrument: InstrumentId,
    pub channel: u8,
    pub event: ScheduledEvent,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct AtFrame {
    frame: u64,
    routed: ArrangementEvent,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct SustainedSpan {
    start_frame: u64,
    end_frame: u64,
    routed: ArrangementEvent,
}

/// All events sorted once outside the callback. Block queries only binary-search
/// and iterate; the shared transport provides the absolute position.
pub struct PreparedMidiArrangement {
    events: Vec<AtFrame>,
    spans: Vec<SustainedSpan>,
    max_span_frames: u64,
    end_frame: u64,
    conventional_channels: HashMap<InstrumentId, u16>,
}

impl crate::musical::clip::MidiClip {
    pub fn render_end(&self) -> f64 {
        if self.pattern.tempo_changes.is_empty()
            || self.trim_start != 0.0
            || self.trim_len.is_some()
            || self.props.looped
        {
            self.end_beat()
        } else {
            self.start_beat + self.pattern.performance_beats()
        }
    }
}

impl PreparedMidiArrangement {
    fn new(events: Vec<AtFrame>, end_frame: u64) -> Self {
        let mut conventional_channels = HashMap::new();
        for item in &events {
            let routed = item.routed;
            if routed.channel != 0 && routed.event.initial_pitch_cents.is_none() {
                *conventional_channels.entry(routed.instrument).or_default() |= 1 << routed.channel;
            }
        }
        let (spans, max_span_frames) = build_sustained_spans(&events, end_frame);
        Self {
            events,
            spans,
            max_span_frames,
            end_frame,
            conventional_channels,
        }
    }

    pub fn conventional_channels(&self, id: InstrumentId) -> u16 {
        self.conventional_channels.get(&id).copied().unwrap_or(0)
    }

    /// Merges already-compiled plans outside the callback; preserves event order.
    pub fn append(&mut self, mut other: Self) -> Result<(), String> {
        if self.events.len() + other.events.len() > 65_536 {
            return Err("MIDI plan exceeds 65536 events".into());
        }
        self.end_frame = self.end_frame.max(other.end_frame);
        self.events.append(&mut other.events);
        for (instrument, channels) in other.conventional_channels {
            *self.conventional_channels.entry(instrument).or_default() |= channels;
        }
        self.events.sort_by_key(|item| {
            (
                item.frame,
                item.routed.event.kind,
                item.routed.track,
                item.routed.event.note,
            )
        });
        let (spans, max_span_frames) = build_sustained_spans(&self.events, self.end_frame);
        self.spans = spans;
        self.max_span_frames = max_span_frames;
        Ok(())
    }
    /// Prepares a track while preserving its TrackId, regardless of its index in the
    /// Arrangement. Copying and remapping happen outside the callback.
    pub fn compile_track(
        clips: &[MidiClip],
        track: &Track,
        index: usize,
        rate: u32,
        bpm: f64,
    ) -> Result<Self, String> {
        let pure_drum = track.is_pure_drum();
        let local: Vec<_> = clips
            .iter()
            .filter(|clip| {
                clip.track == index
                    && clip.hilo_target.is_none()
                    && !(pure_drum && clip.drum_target.is_some())
            })
            .map(|clip| {
                let mut copy = clip.clone();
                copy.track = 0;
                copy
            })
            .collect();
        Self::compile(&local, std::slice::from_ref(track), rate, bpm)
    }
    pub fn compile(
        clips: &[MidiClip],
        tracks: &[Track],
        rate: u32,
        bpm: f64,
    ) -> Result<Self, String> {
        if clips.len() > 4096 || tracks.len() > 256 {
            return Err("MIDI plan exceeds 256 tracks or 4096 clips".into());
        }
        let base = TimeBase::new(rate, bpm).map_err(|e| e.to_string())?;
        let mut events = Vec::new();
        let mut end_frame = 0;
        for clip in clips {
            if clip.props.muted {
                continue;
            }
            let track = tracks
                .get(clip.track)
                .ok_or("MIDI clip on nonexistent track")?;
            if clip.drum_target.is_some() && track.is_pure_drum() {
                continue;
            }
            let Some(instrument) = track.instrument else {
                continue;
            };
            let start = beat_frame(clip.start_beat, rate, bpm)?;
            let mut performance = clip.playback_pattern();
            performance.source_layout.timing = clip.pattern.import_timing();
            if !clip.groove.as_ref().is_some_and(|g| g.active() && g.timing) {
                performance
                    .swing_playback((clip.trim_start * super::time::PPQ as f64).round() as i64);
            }
            let pattern =
                PreparedPattern::compile(&performance, base).map_err(|e| e.to_string())?;
            let end = start
                .checked_add(pattern.length_frames())
                .ok_or("MIDI clip out of range")?;
            end_frame = end_frame.max(end.saturating_add(1));
            for (local, mut event) in pattern.all_events() {
                if events.len() >= 65_536 {
                    return Err("MIDI plan exceeds 65536 events".into());
                }
                let frame = start.checked_add(local).ok_or("MIDI event out of range")?;
                event.clip = Some(clip.id);
                event.pitch = (i16::from(event.pitch) + i16::from(clip.props.pitch_semitones))
                    .clamp(0, 127) as u8;
                events.push(AtFrame {
                    frame,
                    routed: ArrangementEvent {
                        track: track.id,
                        instrument,
                        channel: clip.channel.saturating_sub(1).min(15),
                        event,
                    },
                });
            }
        }
        events.sort_by_key(|item| {
            (
                item.frame,
                item.routed.event.kind,
                item.routed.track,
                item.routed.event.note,
            )
        });
        Ok(Self::new(events, end_frame))
    }

    pub fn end_frame(&self) -> u64 {
        self.end_frame
    }

    /// Offset relative to the block, always less than its length.
    pub fn events_in(&self, window: FrameWindow) -> impl Iterator<Item = ArrangementEvent> + '_ {
        let start = self
            .events
            .partition_point(|item| item.frame < window.start());
        self.events[start..]
            .iter()
            .take_while(move |item| item.frame < window.end())
            .map(move |item| {
                let mut routed = item.routed;
                routed.event.sample_offset = (item.frame - window.start()) as u32;
                routed
            })
    }

    /// Release only notes sounding on the last rendered sample. An off exactly
    /// at the exclusive loop end has not been delivered yet.
    pub fn releases_before(&self, end: u64) -> impl Iterator<Item = ArrangementEvent> + '_ {
        let mut notes = self.chased_notes_at(end);
        notes.frame = end.saturating_sub(1);
        notes.map(|mut routed| {
            routed.event.kind = super::scheduler::EventKind::NoteOff;
            routed.event.sample_offset = 0;
            routed
        })
    }

    /// Returns `NoteOn` events for notes already sustaining before `frame` that end after `frame`.
    /// Uses bounded binary search with zero heap allocations for RT playback chasing.
    pub fn chased_notes_at(&self, frame: u64) -> ChasedNotes<'_> {
        if frame == 0 || self.spans.is_empty() {
            return ChasedNotes {
                spans: &[],
                frame,
                index: 0,
            };
        }
        let earliest = frame.saturating_sub(self.max_span_frames);
        let lo = self.spans.partition_point(|s| s.start_frame < earliest);
        let hi = self.spans.partition_point(|s| s.start_frame < frame);
        ChasedNotes {
            spans: &self.spans[lo..hi],
            frame,
            index: 0,
        }
    }
}

pub struct ChasedNotes<'a> {
    spans: &'a [SustainedSpan],
    frame: u64,
    index: usize,
}

impl Iterator for ChasedNotes<'_> {
    type Item = ArrangementEvent;

    fn next(&mut self) -> Option<Self::Item> {
        while let Some(span) = self.spans.get(self.index) {
            self.index += 1;
            if span.end_frame > self.frame {
                return Some(span.routed);
            }
        }
        None
    }
}

fn build_sustained_spans(events: &[AtFrame], end_frame: u64) -> (Vec<SustainedSpan>, u64) {
    use super::scheduler::EventKind;
    let mut pending: Vec<(u64, ArrangementEvent)> = Vec::new();
    let mut spans = Vec::new();
    let mut max_span = 0u64;
    for &item in events {
        match item.routed.event.kind {
            EventKind::NoteOn { .. } => {
                let mut routed = item.routed;
                routed.event.sample_offset = 0;
                pending.push((item.frame, routed));
            }
            EventKind::NoteOff => {
                let idx = pending
                    .iter()
                    .position(|(_, active)| {
                        active.track == item.routed.track
                            && active.instrument == item.routed.instrument
                            && active.channel == item.routed.channel
                            && active.event.note == item.routed.event.note
                    })
                    .or_else(|| {
                        pending.iter().position(|(_, active)| {
                            active.track == item.routed.track
                                && active.instrument == item.routed.instrument
                                && active.channel == item.routed.channel
                                && active.event.pitch == item.routed.event.pitch
                        })
                    });
                if let Some(pos) = idx {
                    let (start_frame, routed) = pending.remove(pos);
                    if item.frame > start_frame {
                        max_span = max_span.max(item.frame - start_frame);
                        spans.push(SustainedSpan {
                            start_frame,
                            end_frame: item.frame,
                            routed,
                        });
                    }
                }
            }
            _ => {}
        }
    }
    for (start_frame, routed) in pending {
        let stop = end_frame.max(start_frame.saturating_add(1));
        max_span = max_span.max(stop - start_frame);
        spans.push(SustainedSpan {
            start_frame,
            end_frame: stop,
            routed,
        });
    }
    spans.sort_by_key(|s| (s.start_frame, s.routed.track, s.routed.event.note));
    (spans, max_span)
}

fn beat_frame(beat: f64, rate: u32, bpm: f64) -> Result<u64, String> {
    let frame = beat * f64::from(rate) * 60.0 / bpm;
    if !beat.is_finite() || beat < 0.0 || !frame.is_finite() || frame >= u64::MAX as f64 {
        return Err("MIDI position out of range".into());
    }
    Ok(frame.round() as u64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::musical::{
        model::Pattern,
        scheduler::EventKind,
        time::{PPQ, Tick},
        track::DEMO_TRACKS,
    };

    #[test]
    fn two_tracks_share_absolute_frames_across_block_partitions() {
        let mut tracks = DEMO_TRACKS;
        tracks[0].instrument = Some(InstrumentId(41));
        tracks[1].instrument = Some(InstrumentId(42));
        let mut a = Pattern::new(Tick(2 * PPQ)).unwrap();
        a.add_note(InstrumentId(41), Tick(PPQ), Tick(PPQ / 2), 60, 100)
            .unwrap();
        let mut b = Pattern::new(Tick(2 * PPQ)).unwrap();
        b.add_note(InstrumentId(42), Tick(PPQ / 2), Tick(PPQ / 2), 67, 90)
            .unwrap();
        let clips = [MidiClip::new("A", 0, 0.0, a), MidiClip::new("B", 1, 0.5, b)];
        let plan = PreparedMidiArrangement::compile(&clips, &tracks, 48_000, 120.0).unwrap();
        let whole: Vec<_> = plan
            .events_in(FrameWindow::new(0, 48_000).unwrap())
            .map(|r| {
                (
                    r.track,
                    r.instrument,
                    r.event.sample_offset as u64,
                    r.event.kind,
                )
            })
            .collect();
        let mut split = Vec::new();
        for at in (0..48_000).step_by(137) {
            let len = (48_000 - at).min(137);
            split.extend(
                plan.events_in(FrameWindow::new(at, len as u32).unwrap())
                    .map(|r| {
                        (
                            r.track,
                            r.instrument,
                            at + r.event.sample_offset as u64,
                            r.event.kind,
                        )
                    }),
            );
        }
        assert_eq!(whole.len(), 4);
        assert_eq!(whole.iter().filter(|(_, _, at, kind)|
            *at == 24_000 && matches!(kind, EventKind::NoteOn { .. })).count(), 2);
        assert_eq!(whole, split);
        assert_eq!(plan.end_frame(), 60_001);
    }

    #[test]
    fn chased_notes_trigger_mid_note_without_retriggering_at_start_or_after_end() {
        let mut tracks = DEMO_TRACKS;
        tracks[0].instrument = Some(InstrumentId(41));
        let mut pattern = Pattern::new(Tick(4 * PPQ)).unwrap();
        pattern
            .add_note(InstrumentId(41), Tick(PPQ), Tick(2 * PPQ), 60, 110)
            .unwrap();
        let clips = [MidiClip::new("Pad", 0, 0.0, pattern)];
        // 120 BPM @ 48kHz => 1 beat = 24_000 frames; note spans [24_000, 72_000)
        let plan = PreparedMidiArrangement::compile(&clips, &tracks, 48_000, 120.0).unwrap();
        assert_eq!(plan.chased_notes_at(0).count(), 0);
        assert_eq!(plan.chased_notes_at(24_000).count(), 0);
        let chased: Vec<_> = plan.chased_notes_at(36_000).collect();
        assert_eq!(chased.len(), 1);
        assert_eq!(chased[0].event.pitch, 60);
        assert_eq!(chased[0].event.kind, EventKind::NoteOn { velocity: 110 });
        assert_eq!(plan.chased_notes_at(72_000).count(), 0);
        assert_eq!(plan.releases_before(24_000).count(), 0);
        for end in [24_001, 36_000, 72_000] {
            let off: Vec<_> = plan.releases_before(end).collect();
            assert_eq!(off.len(), 1);
            assert_eq!(off[0].event.kind, EventKind::NoteOff);
            assert_eq!(off[0].event.note, chased[0].event.note);
        }
        assert_eq!(plan.releases_before(72_001).count(), 0);
    }

    #[test]
    fn drum_target_clip_on_instrument_track_routes_to_track_instrument() {
        use crate::musical::drums::{DrumClipTarget, DrumKitId, DrumPatternId};
        let mut tracks = DEMO_TRACKS;
        tracks[4].instrument = Some(InstrumentId(41)); // TrackKind::Synth
        let mut pattern = Pattern::new(Tick(2 * PPQ)).unwrap();
        pattern
            .add_note(InstrumentId(1), Tick(0), Tick(PPQ / 2), 48, 100)
            .unwrap();
        let target = Some(DrumClipTarget {
            kit: DrumKitId(1),
            piece: InstrumentId(1),
            pattern: DrumPatternId(1),
            linked: true,
        });
        let mut drum_track_clip = MidiClip::new("Kick", 0, 0.0, pattern.clone());
        drum_track_clip.drum_target = target;
        let mut synth_track_clip = MidiClip::new("Moved to Synth", 4, 0.0, pattern);
        synth_track_clip.drum_target = target;

        assert!(drum_track_clip.routes_to_drums(&tracks));
        assert!(!synth_track_clip.routes_to_drums(&tracks));

        let plan = PreparedMidiArrangement::compile(
            &[drum_track_clip, synth_track_clip.clone()],
            &tracks,
            48_000,
            120.0,
        )
        .unwrap();
        let events: Vec<_> = plan
            .events_in(FrameWindow::new(0, 48_000).unwrap())
            .collect();
        assert_eq!(events.len(), 2);
        assert!(events.iter().all(|e| e.instrument == InstrumentId(41)));

        let track_plan = PreparedMidiArrangement::compile_track(
            &[synth_track_clip.clone()],
            &tracks[4],
            4,
            48_000,
            120.0,
        )
        .unwrap();
        assert_eq!(
            track_plan
                .events_in(FrameWindow::new(0, 48_000).unwrap())
                .count(),
            2
        );
        assert!(synth_track_clip.clear_non_drum_target(&tracks));
        assert_eq!(synth_track_clip.drum_target, None);
    }
}
