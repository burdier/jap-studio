//! Place an Arrangement duplicate as one group, including gaps between its clips.
use super::{
    ClipId, DawApp, Timeline, TrackAutomationSlice, copy_track_automation_range,
    paste_track_automation_range,
};
use crate::audio::AudioClip;
use crate::ui::track_layout::ends_by;
use elevate::musical::{clip::MidiClip, track::Track};
use std::{collections::HashMap, ops::Range};

pub(super) struct Copies {
    pub(super) audio: Vec<AudioClip>,
    pub(super) midi: Vec<MidiClip>,
    automation: Vec<TrackAutomationSlice>,
    start: f64,
}

fn first_gap(
    spans: impl Iterator<Item = (usize, Range<f64>)> + Clone,
    existing: impl Iterator<Item = (usize, Range<f64>)>,
    first: f64,
    last: f64,
) -> Option<f64> {
    // Only consider clips to the right on the affected tracks. Locked and
    // muted clips still occupy space, as do clips of the other media type.
    let mut occupied: HashMap<usize, Vec<Range<f64>>> = HashMap::new();
    for (track, _) in spans.clone() {
        occupied.entry(track).or_default();
    }
    for (track, r) in existing {
        if r.end > last
            && r.end > r.start
            && let Some(lane) = occupied.get_mut(&track)
        {
            lane.push(r);
        }
    }
    for lane in occupied.values_mut() {
        lane.sort_unstable_by(|a, b| a.start.total_cmp(&b.start));
        // Merge touching runs and pre-existing Z layers for the gap search only.
        lane.dedup_by(|next, prev| {
            if next.start > prev.end {
                return false;
            }
            prev.end = prev.end.max(next.end);
            true
        });
    }

    // Every collision skips to a clip edge. Recheck the whole group because
    // an advance on one track can land on a later clip on another track.
    let mut start = last;
    loop {
        let mut next = start;
        for (track, r) in spans.clone() {
            let offset = r.start - first;
            let left = start + offset;
            let lane = &occupied[&track];
            let index = lane.partition_point(|c| ends_by(c.end, left));
            if let Some(blocker) = lane.get(index)
                && !ends_by(left + (r.end - r.start), blocker.start)
            {
                next = next.max(blocker.end - offset);
            }
        }
        if next == start {
            break;
        }
        if !next.is_finite() {
            return None;
        }
        start = next;
    }

    Some(start)
}

impl Timeline {
    pub(super) fn plan_duplicate(
        &self,
        audio_ids: &[ClipId],
        midi_ids: &[ClipId],
        tracks: &[Track],
    ) -> Option<Copies> {
        let mut audio: Vec<_> =
            Self::duplicate_audio_group(self.audio_clips().filter(|c| audio_ids.contains(&c.id)))
                .into_iter()
                .map(|(_, copy)| copy)
                .collect();
        let mut midi: Vec<_> = self
            .midi_clips()
            .filter(|c| midi_ids.contains(&c.id))
            .map(MidiClip::duplicate)
            .collect();
        let bpm = self.tempo.bpm();
        let spans = audio
            .iter()
            .map(|c| (c.track, c.start_beat..c.end_beat(bpm)))
            .chain(midi.iter().map(|c| (c.track, c.start_beat..c.end_beat())));
        let first = spans.clone().map(|(_, r)| r.start).reduce(f64::min)?;
        let last = spans.clone().map(|(_, r)| r.end).reduce(f64::max)?;
        if !first.is_finite() || !last.is_finite() || last <= first {
            return None;
        }

        let existing = self
            .audio_clips()
            .map(|c| (c.track, c.start_beat..c.end_beat(bpm)))
            .chain(
                self.midi_clips()
                    .map(|c| (c.track, c.start_beat..c.end_beat())),
            );
        let start = first_gap(spans.clone(), existing, first, last)?;
        let mut automation = Vec::new();
        if self.automation_follow_clips {
            for (index, r) in spans {
                let track_id = tracks.get(index)?.id;
                let lanes = copy_track_automation_range(&self.automation, track_id, r.start, r.end);
                if !lanes.is_empty() {
                    automation.push(TrackAutomationSlice {
                        track_id,
                        relative_start: r.start - first,
                        span_beats: r.end - r.start,
                        lanes,
                    });
                }
            }
        }
        // Anchor at the exact edge, even for trimmed clips shorter than 1/16.
        for beat in audio
            .iter_mut()
            .map(|c| &mut c.start_beat)
            .chain(midi.iter_mut().map(|c| &mut c.start_beat))
        {
            *beat = start + (*beat - first);
        }
        Some(Copies {
            audio,
            midi,
            automation,
            start,
        })
    }
}

impl Copies {
    pub(super) fn paste_automation(&self, timeline: &mut Timeline) {
        for slice in &self.automation {
            paste_track_automation_range(
                &mut timeline.automation,
                slice.track_id,
                self.start + slice.relative_start,
                slice.span_beats,
                &slice.lanes,
            );
        }
    }
}

impl DawApp {
    pub(in crate::ui) fn duplicate_clip_ids(&mut self, audio_ids: &[ClipId], midi_ids: &[ClipId]) {
        if audio_ids.is_empty() && midi_ids.is_empty() {
            return;
        }
        self.timeline.keyboard_track_target = None;
        if self.selection_is_locked(audio_ids, midi_ids) {
            self.status_message = self
                .tr(if audio_ids.len() + midi_ids.len() > 1 {
                    "clip.locked_selection"
                } else {
                    "clip.locked"
                })
                .into();
            return;
        }
        let Some(copies) = self
            .timeline
            .plan_duplicate(audio_ids, midi_ids, &self.tracks)
        else {
            return;
        };
        // Copy automation before the single history commit, so one Undo removes both.
        copies.paste_automation(&mut self.timeline);
        let label = if copies.audio.is_empty() {
            "Duplicate MIDI clips"
        } else {
            "Duplicate clips"
        };
        let total = self.insert_clip_copies(copies.audio, copies.midi, label);
        if !copies.automation.is_empty() {
            self.publish_all_automation();
        }
        if self.timeline.playhead.is_none() || !self.timeline.follow_playhead {
            self.timeline.reveal_arrangement_beat(copies.start);
        }
        self.status_message = format!(
            "{total} {} duplicated",
            if total == 1 { "clip" } else { "clips" }
        );
    }
}

impl DawApp {
    pub(in crate::ui) fn insert_printed_midi_copy(
        &mut self,
        id: ClipId,
        label: &str,
    ) -> Result<(), String> {
        let copies = self
            .timeline
            .plan_duplicate(&[], &[id], &self.tracks)
            .ok_or("No space for MIDI FX copy")?;
        let mut copy = copies.midi.into_iter().next().ok_or("Missing MIDI clip")?;
        copy.print_operators()?;
        copy.props.takes = None;
        copy.detach_drum_link();
        copy.name.push_str(" · MIDI FX");
        self.insert_clip_copies(vec![], vec![copy], label);
        if self.timeline.playhead.is_none() || !self.timeline.follow_playhead {
            self.timeline.reveal_arrangement_beat(copies.start);
        }
        Ok(())
    }
}
