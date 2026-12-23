use super::{DragKind, Timeline};
use crate::audio::{AudioClip, AudioFile};
use elevate::musical::{
    clip::MidiClip,
    model::{InstrumentId, Pattern},
    time::{PPQ, Tick},
};
use std::sync::Arc;

fn timeline_with_clips() -> Timeline {
    let mut timeline = Timeline::new(32.0);
    let mut pattern = Pattern::new(Tick(8 * PPQ)).unwrap();
    pattern
        .add_note(InstrumentId(1), Tick(2 * PPQ), Tick(4 * PPQ), 60, 100)
        .unwrap();
    let mut midi = MidiClip::new("MIDI", 0, 4.0, pattern);
    midi.trim_start = 1.0;
    midi.trim_len = Some(6.0);
    timeline.insert_midi_clip(midi);
    timeline.insert_audio_clip(AudioClip {
        processing: Default::default(),
        id: elevate::musical::clip::ClipId::fresh(),
        name: "Audio".into(),
        file: Arc::new(AudioFile {
            name: "source.wav".into(),
            source_path: None,
            sample_rate: 100,
            frames: vec![[0.25, -0.25]; 400],
            peaks: vec![[0.0, 0.25]],
            max_peak: 0.25,
        }),
        source_path_override: None,
        track: 0,
        start_beat: 4.0,
        props: Default::default(),
        trim_start: 0.5,
        trim_len: Some(3.0),
    });
    timeline
}

#[test]
fn split_trimmed_audio_and_midi_preserves_source_alignment_and_total_length() {
    let mut timeline = timeline_with_clips();
    let source = timeline.clip.as_ref().unwrap().file.clone();
    let notes = timeline.midi_clip.as_ref().unwrap().notes().to_vec();
    for kind in [DragKind::Midi, DragKind::Audio] {
        assert!(timeline.split_clip(kind, 7.0));
        assert_eq!(timeline.clip_extent(kind), Some((7.0, 10.0, 4.0, true)));
    }
    let left = &timeline.other_midi_clips[0];
    let right = timeline.midi_clip.as_ref().unwrap();
    assert_eq!(left.end_beat(), right.start_beat);
    assert_eq!(left.duration_beats() + right.duration_beats(), 6.0);
    assert_eq!(left.notes(), notes);
    assert_eq!(right.notes(), notes);
    // The note crossing the split is preserved in both playback windows.
    assert_eq!(left.playback_pattern().notes()[0].duration, Tick(2 * PPQ));
    assert_eq!(right.playback_pattern().notes()[0].start, Tick(0));
    assert_eq!(right.playback_pattern().notes()[0].duration, Tick(2 * PPQ));
    let left = &timeline.other_audio_clips[0];
    let right = timeline.clip.as_ref().unwrap();
    assert_eq!(
        left.end_beat(elevate::musical::time::DEFAULT_BPM),
        right.start_beat
    );
    assert_eq!(left.length_seconds() + right.length_seconds(), 3.0);
    assert_ne!(left.id, right.id);
    assert!(Arc::ptr_eq(&left.file, &source));
    assert!(Arc::ptr_eq(&right.file, &source));
}

#[test]
fn split_retargets_the_cut_even_if_another_clip_was_active() {
    let mut t = timeline_with_clips();
    let left_audio = t.clip.as_ref().unwrap().id;
    let left_midi = t.midi_clip.as_ref().unwrap().id;
    let mut neighbour = t.clip.as_ref().unwrap().duplicate();
    neighbour.start_beat = 10.;
    let neighbour_id = neighbour.id;
    t.insert_audio_clip(neighbour);
    t.selected_audio = vec![neighbour_id];
    t.time_selection = Some((4 * PPQ, 10 * PPQ));
    t.pending_narrow_selection = Some((DragKind::Audio, neighbour_id));

    let (right, _) = t.split_clips(&[left_audio], &[], 7.).unwrap();
    assert_eq!(t.selected_audio, right);
    assert_eq!(t.focused_audio, Some(right[0]));
    assert_eq!(t.active_audio().unwrap().id, right[0]);
    assert!(t.selected_midi.is_empty());
    assert!(t.pending_narrow_selection.is_none() && t.time_selection.is_none());
    assert_eq!(t.remove_unlocked_audio_clips(&t.selected_audio.clone()), 1);
    assert!(
        t.audio_clips()
            .any(|c| c.id == neighbour_id && c.start_beat == 10.)
    );
    assert!(
        t.audio_clips()
            .any(|c| c.id == left_audio && c.end_beat(t.tempo.bpm()) == 7.)
    );
    assert_eq!(t.midi_clip.as_ref().unwrap().id, left_midi);
}

#[test]
fn split_keyboard_never_jumps_to_the_opposite_half_or_an_overlapping_clip() {
    for kind in [DragKind::Midi, DragKind::Audio] {
        let mut t = timeline_with_clips();
        assert!(t.split_clip(kind, 7.));
        let expected = (t.selected_audio.clone(), t.selected_midi.clone());
        let (audio, midi) = t.split_targets_at_cursor(0, 5.);
        assert_eq!((&audio, &midi), (&expected.0, &expected.1));
        assert!(t.split_clips(&audio, &midi, 5.).is_none());
        assert_eq!(t.selected_audio, expected.0);
        assert_eq!(t.selected_midi, expected.1);
        if matches!(kind, DragKind::Audio) {
            t.selected_audio.clear();
            assert_eq!(t.split_targets_at_cursor(0, 5.).0, expected.0);
            assert_eq!(t.split_targets_at_cursor(1, 5.), (vec![], vec![]));
        } else {
            assert!(t.focused_audio.is_none());
        }
    }
}

#[test]
fn split_mixed_selection_keeps_only_right_halves_as_editable_targets() {
    let mut t = timeline_with_clips();
    let left = t.midi_clip.as_ref().unwrap().id;
    let audio = t.clip.as_ref().unwrap().id;
    let mut other = t.midi_clip.as_ref().unwrap().duplicate();
    other.start_beat = 10.;
    let other_id = other.id;
    t.insert_midi_clip(other);
    t.selected_midi = vec![left, other_id];
    t.selected_audio = vec![audio];
    let (audio_ids, midi_ids) = t.split_targets_at_cursor(0, 7.);
    let (right_audio, right_midi) = t.split_clips(&audio_ids, &midi_ids, 7.).unwrap();
    assert_eq!(t.selected_audio, right_audio);
    assert_eq!(t.selected_midi, right_midi);
    assert_eq!(t.active_audio().unwrap().id, right_audio[0]);
    assert!(t.focused_audio.is_none());
    assert_eq!(t.midi_clip.as_ref().unwrap().id, right_midi[0]);
    assert_eq!(t.delete_selected_midi(&t.midi_edit_targets()).unwrap(), 1);
    assert!(t.midi_clips().any(|c| c.id == left && c.end_beat() == 7.));
    assert!(
        t.midi_clips()
            .any(|c| c.id == other_id && c.start_beat == 10.)
    );
}

#[test]
fn split_without_selection_stays_on_the_cursor_track() {
    let mut t = timeline_with_clips();
    t.selected_midi.clear();
    t.focused_audio = None;
    assert_eq!(t.split_targets_at_cursor(1, 7.), (vec![], vec![]));
    let (audio, midi) = t.split_targets_at_cursor(0, 7.);
    assert_eq!(audio, vec![t.clip.as_ref().unwrap().id]);
    assert_eq!(midi, vec![t.midi_clip.as_ref().unwrap().id]);
}

#[test]
fn split_audio_loop_boundaries_and_last_pass_reuse_the_original_source_phase() {
    // The fixture starts at beat 4 and cycles every 7 beats after the 0.5 s trim.
    for (beat, expected_trim) in [(11., 0.5), (18., 0.5), (20., 1.5)] {
        let mut t = timeline_with_clips();
        let clip = t.clip.as_mut().unwrap();
        clip.props.looped = true;
        clip.trim_len = Some(10.5);
        assert!(t.split_clip(DragKind::Audio, beat));
        let right = t.active_audio().unwrap();
        assert_eq!(right.trim_start, expected_trim);
        assert_eq!(right.end_beat(t.tempo.bpm()), 25.);
        assert!(Arc::ptr_eq(&right.file, &t.other_audio_clips[0].file));
    }
}

#[test]
fn split_inside_repeating_audio_never_partially_mutates_a_group() {
    let mut t = timeline_with_clips();
    let clip = t.clip.as_mut().unwrap();
    clip.props.looped = true;
    clip.trim_len = Some(10.5);
    let loop_id = clip.id;
    let mut plain = clip.duplicate();
    plain.props.looped = false;
    let other_id = plain.id;
    t.insert_audio_clip(plain);
    let midi = t.midi_clip.as_ref().unwrap().clone();
    t.selected_audio = vec![loop_id, other_id];
    let ids = t.selected_audio.clone();
    assert!(t.split_needs_audio_consolidation(&ids, 7.));
    assert!(t.split_clips(&ids, &[midi.id], 7.).is_none());
    assert_eq!(t.selected_audio, ids);
    assert_eq!(t.midi_clip.as_ref(), Some(&midi));
    assert_eq!(t.audio_clip_count(), 2);
    assert!(t.audio_clips().all(|c| c.trim_len == Some(10.5)));
    assert!(t.other_midi_clips.is_empty());
}

#[test]
fn split_in_the_middle_of_a_midi_loop_preserves_subsequent_full_cycles() {
    let mut t = timeline_with_clips();
    let clip = t.midi_clip.as_mut().unwrap();
    clip.props.looped = true;
    clip.trim_len = Some(21.);
    let source = clip.pattern.clone();
    // Original note spans beats 1–5 in each 7-beat cycle. Cut at local beat 9.
    assert!(t.split_clip(DragKind::Midi, 13.));
    let left = &t.other_midi_clips[0];
    assert_eq!(left.pattern, source);
    assert_eq!(left.duration_beats(), 9.);
    let right = t.midi_clip.as_ref().unwrap();
    assert_eq!(right.duration_beats(), 12.);
    let playback = right.playback_pattern();
    let spans: Vec<_> = playback
        .notes()
        .iter()
        .map(|n| (n.start.0, n.duration.0))
        .collect();
    assert_eq!(spans, [(0, 3 * PPQ), (6 * PPQ, 4 * PPQ)]);
}

#[test]
fn split_rejects_boundaries_invalid_positions_and_locked_clips() {
    for kind in [DragKind::Midi, DragKind::Audio] {
        let mut timeline = timeline_with_clips();
        for beat in [f64::NAN, f64::INFINITY, -1.0, 4.0, 4.01, 9.99, 10.0] {
            assert!(!timeline.split_clip(kind, beat));
        }
        // Fine sub-sixteenth splits inside the clip bounds succeed.
        assert!(timeline.can_split_clip(kind, 4.1));
        assert!(timeline.can_split_clip(kind, 9.9));
        timeline.midi_clip.as_mut().unwrap().props.locked = true;
        timeline.clip.as_mut().unwrap().props.locked = true;
        assert!(!timeline.split_clip(kind, 7.0));
        timeline.restore_clip_trim(kind);
        assert_eq!(timeline.clip_extent(kind), Some((4.0, 10.0, 1.0, true)));
        assert!(timeline.other_audio_clips.is_empty());
        assert!(timeline.other_midi_clips.is_empty());
    }
    // Fine sub-1/16th splits (e.g. 1/64 beat from clip start) now succeed cleanly.
    let mut fine = timeline_with_clips();
    assert!(fine.split_clip(DragKind::Midi, 4.0625));
}

#[test]
fn restoring_trim_preserves_alignment_and_never_moves_before_zero() {
    for kind in [DragKind::Midi, DragKind::Audio] {
        let mut timeline = timeline_with_clips();
        timeline.restore_clip_trim(kind);
        assert_eq!(timeline.clip_extent(kind), Some((3.0, 11.0, 0.0, false)));

        let mut timeline = timeline_with_clips();
        timeline.midi_clip.as_mut().unwrap().start_beat = 0.5;
        timeline.clip.as_mut().unwrap().start_beat = 0.5;
        timeline.restore_clip_trim(kind);
        assert_eq!(timeline.clip_extent(kind), Some((0.0, 7.5, 0.5, true)));
    }
}

#[test]
fn group_split_and_restore_trim_act_on_mixed_audio_and_midi_skipping_locked() {
    let mut timeline = timeline_with_clips();
    let mut second_midi = timeline.midi_clip.as_ref().unwrap().duplicate();
    second_midi.track = 1;
    let second_midi_id = second_midi.id;
    timeline.insert_midi_clip(second_midi);

    let mut locked_audio = timeline.clip.as_ref().unwrap().duplicate();
    locked_audio.props.locked = true;
    locked_audio.track = 1;
    let locked_audio_id = locked_audio.id;
    timeline.insert_audio_clip(locked_audio);

    let unlocked_audio_id = timeline.other_audio_clips[0].id;
    let first_midi_id = timeline.other_midi_clips[0].id;
    timeline.selected_audio = vec![unlocked_audio_id, locked_audio_id];
    timeline.selected_midi = vec![first_midi_id, second_midi_id];

    assert!(timeline.can_split_clips(&timeline.selected_audio, &timeline.selected_midi, 7.0));
    let (new_audio, new_midi) = timeline
        .split_clips(
            &[unlocked_audio_id, locked_audio_id],
            &[first_midi_id, second_midi_id],
            7.0,
        )
        .expect("unlocked clips split at beat 7");
    assert_eq!(new_audio.len(), 1);
    assert_eq!(new_midi.len(), 2);
    assert!(timeline.selected_audio.contains(&new_audio[0]));
    assert!(timeline.selected_audio.contains(&locked_audio_id));
    assert_eq!(timeline.selected_midi, new_midi);

    let restored = timeline.restore_clips_trim(&timeline.selected_audio.clone(), &new_midi);
    assert_eq!(restored, 3);
    assert!(!timeline.has_trimmed_clips(&timeline.selected_audio, &timeline.selected_midi));
}

#[test]
fn group_track_shift_jumps_folder_groups_and_rejects_locked_or_out_of_bounds() {
    use elevate::musical::track::{Track, TrackKind};

    let mut child = Track::new("Lead", TrackKind::Synth);
    let group = Track::new("Bus", TrackKind::Group);
    child.parent = Some(group.id);
    let tracks = vec![
        Track::new("Drums", TrackKind::Synth),
        group,
        child,
        Track::new("Vox", TrackKind::Audio),
        Track::new("TailBus", TrackKind::Group),
    ];

    let mut timeline = timeline_with_clips();
    timeline.clip.as_mut().unwrap().track = 2;
    timeline.midi_clip.as_mut().unwrap().track = 0;
    let audio_id = timeline.clip.as_ref().unwrap().id;
    let midi_id = timeline.midi_clip.as_ref().unwrap().id;

    // Shifting down by +1 jumps over Group header (track 1) -> track 0 becomes 2, track 2 becomes 3.
    assert!(timeline.can_shift_clips_track(&[audio_id], &[midi_id], &tracks, 1));
    assert_eq!(
        timeline
            .shift_clips_track(&[audio_id], &[midi_id], &tracks, 1)
            .unwrap(),
        2
    );
    assert_eq!(timeline.midi_clip.as_ref().unwrap().track, 2);
    assert_eq!(timeline.clip.as_ref().unwrap().track, 3);

    // Shifting +1 again fails atomically because Vox (track 3) is the last clip-capable track (track 4 is Group).
    assert!(!timeline.can_shift_clips_track(&[audio_id], &[midi_id], &tracks, 1));
    assert!(
        timeline
            .shift_clips_track(&[audio_id], &[midi_id], &tracks, 1)
            .is_err()
    );
    assert_eq!(timeline.midi_clip.as_ref().unwrap().track, 2);
    assert_eq!(timeline.clip.as_ref().unwrap().track, 3);

    // Locked audio blocks the entire group shift atomically.
    timeline.clip.as_mut().unwrap().props.locked = true;
    assert!(
        timeline
            .shift_clips_track(&[audio_id], &[midi_id], &tracks, -1)
            .is_err()
    );
    assert_eq!(timeline.midi_clip.as_ref().unwrap().track, 2);
}

#[test]
fn snap_resolution_toggle_bypass_and_zero_step_are_exact() {
    use super::viewport::ArrangementSnap;
    use elevate::musical::time::Meter;

    let mut timeline = timeline_with_clips();
    assert_eq!(timeline.snap, ArrangementSnap::Auto);
    assert!(timeline.active_grid_step() > 0.0);

    timeline.snap = ArrangementSnap::TripletEighth;
    assert!((timeline.active_grid_step() - (1.0 / 3.0)).abs() < 1e-9);
    assert_eq!(
        timeline.snap.marks_ticks(Meter::default()),
        (Some(320), true)
    );

    timeline.snap_bypass = true;
    assert_eq!(timeline.active_grid_step(), 0.0);
    assert_eq!(timeline.magnet_start(1.37), 1.37);
    timeline.snap_bypass = false;

    timeline.toggle_snap();
    assert_eq!(timeline.snap, ArrangementSnap::Off);
    assert_eq!(timeline.active_grid_step(), 0.0);
    timeline.toggle_snap();
    assert_eq!(timeline.snap, ArrangementSnap::TripletEighth);
}

#[test]
fn automation_follow_moves_and_relocates_curves_across_tracks_atomically() {
    use super::automation_follow::{
        ClipAutomationMove, copy_track_automation_range, delete_track_automation_range,
        paste_track_automation_range, relocate_clips_automation,
    };
    use elevate::musical::{
        track::TrackId,
        track_automation::{ArrangementAutomation, AutomationParam},
    };

    let t1 = TrackId(10);
    let t2 = TrackId(11);
    let mut automation = ArrangementAutomation::default();
    automation
        .lane_mut(t1, AutomationParam::Volume)
        .upsert(2.0, 0.2);
    automation
        .lane_mut(t1, AutomationParam::Volume)
        .upsert(4.0, 0.8);
    automation
        .lane_mut(t1, AutomationParam::Volume)
        .upsert(10.0, 0.5);
    automation
        .lane_mut(t2, AutomationParam::Pan)
        .upsert(3.0, 0.1);

    let copied = copy_track_automation_range(&automation, t1, 2.0, 4.0);
    assert_eq!(copied[&AutomationParam::Volume].len(), 2);
    assert_eq!(copied[&AutomationParam::Volume][0].beat, 0.0);
    assert_eq!(copied[&AutomationParam::Volume][1].beat, 2.0);

    relocate_clips_automation(
        &mut automation,
        &[
            ClipAutomationMove {
                src_track: t1,
                src_start: 2.0,
                src_end: 4.0,
                dest_track: t2,
                dest_start: 8.0,
            },
            ClipAutomationMove {
                src_track: t2,
                src_start: 2.0,
                src_end: 4.0,
                dest_track: t1,
                dest_start: 6.0,
            },
        ],
    );

    assert_eq!(
        automation.lane(t1, AutomationParam::Volume).unwrap().len(),
        1
    );
    assert_eq!(
        automation.lane(t2, AutomationParam::Volume).unwrap().len(),
        2
    );
    assert!(
        (automation
            .lane(t2, AutomationParam::Volume)
            .unwrap()
            .points()[0]
            .beat
            - 8.0)
            .abs()
            < 1e-9
    );
    assert!(
        (automation
            .lane(t2, AutomationParam::Volume)
            .unwrap()
            .points()[1]
            .beat
            - 10.0)
            .abs()
            < 1e-9
    );
    assert!(
        (automation.lane(t1, AutomationParam::Pan).unwrap().points()[0].beat - 7.0).abs() < 1e-9
    );

    paste_track_automation_range(&mut automation, t1, 12.0, 2.0, &copied);
    assert_eq!(
        automation.lane(t1, AutomationParam::Volume).unwrap().len(),
        3
    );
    delete_track_automation_range(&mut automation, t1, 12.0, 14.0);
    assert_eq!(
        automation.lane(t1, AutomationParam::Volume).unwrap().len(),
        1
    );
}

#[test]
fn insert_silence_shifts_clips_automation_markers_and_loop() {
    use elevate::musical::{track::TrackId, track_automation::AutomationParam};

    let mut timeline = timeline_with_clips();
    let track_id = TrackId(1);
    timeline
        .automation
        .lane_mut(track_id, AutomationParam::Volume)
        .upsert(0.0, 0.2);
    timeline
        .automation
        .lane_mut(track_id, AutomationParam::Volume)
        .upsert(4.0, 0.8);
    timeline.navigation.markers.insert(4 * PPQ, "Drop".into());
    timeline.navigation.loop_region = Some((4 * PPQ, 12 * PPQ));

    // Insert 4 bars (16 beats) at cursor 0.0 (fast intro workflow).
    timeline.insert_silence(0.0, 16.0);

    assert!((timeline.edit_beat() - 0.0).abs() < 1e-9);
    assert!((timeline.clip.as_ref().unwrap().start_beat - 20.0).abs() < 1e-9);
    assert!((timeline.midi_clip.as_ref().unwrap().start_beat - 20.0).abs() < 1e-9);
    let vol = timeline
        .automation
        .lane(track_id, AutomationParam::Volume)
        .unwrap()
        .points();
    assert!((vol[0].beat - 16.0).abs() < 1e-6);
    assert!((vol[1].beat - 20.0).abs() < 1e-6);
    assert!(timeline.navigation.markers.contains_key(&(20 * PPQ)));
    assert_eq!(timeline.navigation.loop_region, Some((20 * PPQ, 28 * PPQ)));
    assert_eq!(timeline.time_selection, Some((0, 16 * PPQ)));
}

#[test]
fn repeat_project_time_keeps_trimmed_tracks_aligned_and_moves_the_tail_once() {
    use super::repeat::Repeat;
    use elevate::musical::{track::TrackId, track_automation::AutomationParam};
    let mut t = timeline_with_clips();
    t.midi_clip.as_mut().unwrap().track = 1;
    let id = TrackId(4);
    let lane = t.automation.lane_mut(id, AutomationParam::Volume);
    lane.upsert(5., 0.2);
    lane.upsert(5.5, 0.6);
    lane.upsert(6., 0.8);
    lane.upsert(8., 0.1);
    t.navigation.loop_region = Some((5 * PPQ, 6 * PPQ));
    t.navigation.markers.insert(5 * PPQ, "A".into());
    t.navigation.markers.insert(6 * PPQ, "B".into());
    let mut later = t.clip.as_ref().unwrap().duplicate();
    later.start_beat = 14.;
    t.other_audio_clips.push(later);
    let mut r = Repeat::new((5 * PPQ, 6 * PPQ));
    r.count = 2;
    let original = t.clip.as_ref().unwrap().clone();
    assert_eq!(t.repeat_time(&r).unwrap(), 2.);
    assert_eq!(t.clip.as_ref().unwrap().id, original.id);
    assert_eq!(t.audio_clip_count(), 5);
    assert_eq!(t.midi_clips().count(), 4);
    assert!(t.audio_clips().any(|c| c.start_beat == 16.));
    for at in [6., 7., 8.] {
        let audio = t.audio_clips().find(|c| c.start_beat == at).unwrap();
        let midi = t.midi_clips().find(|c| c.start_beat == at).unwrap();
        assert_eq!(midi.track, 1);
        assert_eq!(audio.track, 0);
        assert!(Arc::ptr_eq(&audio.file, &original.file));
        assert_eq!(audio.trim_start, if at == 8. { 1.5 } else { 1. });
        assert_eq!(midi.trim_start, if at == 8. { 3. } else { 2. });
        assert_eq!(audio.end_beat(120.), midi.end_beat());
        assert_eq!(
            t.navigation.markers[&(at as i64 * PPQ)],
            if at == 8. { "B" } else { "A" }
        );
    }
    assert_eq!(t.navigation.loop_region, Some((5 * PPQ, 8 * PPQ)));
    let lane = t.automation.lane(id, AutomationParam::Volume).unwrap();
    for at in [5.5, 6.5, 7.5] {
        assert_eq!(lane.evaluate(at), Some(0.6));
    }
    assert_eq!(lane.evaluate(10.), Some(0.1));
}

#[test]
fn ramp_retriggers_shorten_or_space_fragments_without_retiming_notes() {
    use super::repeat::{Pace, Repeat};
    for (pace, starts) in [
        (Pace::Faster, [6., 6.5, 6.75, 7.75]),
        (Pace::Slower, [6., 8., 12., 13.]),
    ] {
        let mut t = timeline_with_clips();
        let notes = t.midi_clip.as_ref().unwrap().notes().to_vec();
        let mut r = Repeat::new((5 * PPQ, 6 * PPQ));
        r.count = 3;
        r.pace = pace;
        t.repeat_time(&r).unwrap();
        for (i, at) in starts.into_iter().enumerate() {
            let audio = t.audio_clips().find(|c| c.start_beat == at).unwrap();
            let midi = t.midi_clips().find(|c| c.start_beat == at).unwrap();
            assert_eq!(midi.notes(), notes);
            let duration = if i == 3 {
                4.
            } else {
                (starts[i + 1] - at).min(1.)
            };
            assert_eq!(audio.length_beats(120.), duration);
            assert_eq!(midi.duration_beats(), duration);
        }
    }
}

#[test]
fn repeat_keeps_loop_phase_across_both_edges() {
    use super::repeat::Repeat;
    let mut t = timeline_with_clips();
    let clip = t.clip.as_mut().unwrap();
    clip.props.looped = true;
    clip.trim_len = Some(10.);
    let mut r = Repeat::new((10 * PPQ, 12 * PPQ));
    r.count = 1;
    t.repeat_time(&r).unwrap();
    for (at, trim, duration) in [
        (12., 3.5, 1.),
        (13., 0.5, 1.),
        (14., 1., 6.),
        (20., 0.5, 6.),
    ] {
        let c = t.audio_clips().find(|c| c.start_beat == at).unwrap();
        assert_eq!(c.trim_start, trim);
        assert_eq!(c.length_beats(120.), duration);
    }
}

#[test]
fn rejected_repeat_is_atomic_across_tracks() {
    use super::repeat::Repeat;
    let mut t = timeline_with_clips();
    t.midi_clip.as_mut().unwrap().props.locked = true;
    let r = Repeat::new((5 * PPQ, 6 * PPQ));
    assert!(t.repeat_time(&r).is_err());
    assert_eq!(t.audio_clip_count(), 1);
    assert_eq!(t.clip.as_ref().unwrap().trim_len, Some(3.));
    assert_eq!(t.midi_clips().count(), 1);
    assert_eq!(t.time_selection, None);
    t.midi_clip.as_mut().unwrap().props.locked = false;
    assert!(t.repeat_time(&Repeat::new((11 * PPQ, 12 * PPQ))).is_err());
    assert_eq!(t.clip.as_ref().unwrap().start_beat, 4.);
}

#[test]
fn takes_swap_middle_audio_without_copying_wav_or_moving_edges() {
    let mut t = timeline_with_clips();
    let c = t.clip.as_mut().unwrap();
    c.props.takes = elevate::musical::takes::Takes::new(2., 4., 0.);
    c.trim_start = 2.;
    c.trim_len = Some(2.);
    let source = c.file.clone();
    let id = c.id;
    t.selected_audio = vec![id];
    t.selected_midi.clear();
    t.time_selection = Some((5 * PPQ, 7 * PPQ));
    let target = t.take_target(0).unwrap();
    assert!(t.choose_take(target, 0));
    assert!(t.audio_clips().all(|c| Arc::ptr_eq(&c.file, &source)));
    let mut spans: Vec<_> = t
        .audio_clips()
        .map(|c| (c.start_beat, c.trim_start, c.length_seconds()))
        .collect();
    spans.sort_by(|a, b| a.0.total_cmp(&b.0));
    assert_eq!(spans, [(4., 2., 0.5), (5., 0.5, 1.), (7., 3.5, 0.5)]);
    let target = t.take_target(0).unwrap();
    assert!(t.choose_take(target, 1));
    assert_eq!(t.clip.unwrap().trim_start, 2.5);
}
#[test]
fn takes_swap_midi_preserves_source_and_lock() {
    let mut t = timeline_with_clips();
    let c = t.midi_clip.as_mut().unwrap();
    c.props.takes = elevate::musical::takes::Takes::new(4., 8., 0.);
    c.trim_start = 4.;
    c.trim_len = Some(4.);
    let pattern = c.pattern.clone();
    let target = t.take_target(0).unwrap();
    assert!(t.choose_take(target, 0));
    let c = t.midi_clip.as_mut().unwrap();
    assert_eq!(c.trim_start, 0.);
    assert_eq!(c.pattern, pattern);
    c.props.locked = true;
    assert!(t.take_target(0).is_none());
}

#[test]
fn history_restores_the_selected_half_by_id_independent_of_storage_order() {
    let mut t = timeline_with_clips();
    let left_audio = t.active_audio().unwrap().id;
    let left_midi = t.midi_clip.as_ref().unwrap().id;
    assert!(t.split_clip(DragKind::Audio, 7.0));
    assert!(t.split_clip(DragKind::Midi, 7.0));
    let mut audio = t.audio_clips().cloned().collect::<Vec<_>>();
    let mut midi = t.midi_clips().cloned().collect::<Vec<_>>();
    t.selected_audio = vec![left_audio];
    t.selected_midi = vec![left_midi];
    let snapshot = t.clip_selection(0);
    t.selected_audio.clear();
    t.selected_midi.clear();
    t.remove_unlocked_audio_clips(&[left_audio]);
    t.other_midi_clips.retain(|c| c.id != left_midi);
    audio.reverse();
    midi.reverse();
    t.replace_project_clips(midi, audio);
    t.restore_clip_selection(snapshot);
    assert_eq!(
        t.arrangement_edit_selection(0),
        (vec![left_audio], vec![left_midi])
    );
    assert_eq!(t.active_audio().unwrap().id, left_audio);
    assert_eq!(t.midi_clip.as_ref().unwrap().id, left_midi);
}

#[test]
fn restoring_no_selection_never_arms_a_surviving_clip() {
    let mut t = timeline_with_clips();
    t.restore_clip_selection(Default::default());
    assert!(t.has_active_audio() && t.midi_clip.is_some());
    assert_eq!(t.arrangement_edit_selection(0), (vec![], vec![]));
}

#[test]
fn same_named_halves_have_distinct_edit_readouts_and_clearing_hides_them() {
    let mut t = timeline_with_clips();
    assert!(t.split_clip(DragKind::Midi, 7.));
    let right = t.edit_target_label(0).unwrap();
    t.selected_midi = vec![t.other_midi_clips[0].id];
    let left = t.edit_target_label(0).unwrap();
    assert_ne!(left, right);
    assert!(left.contains("MIDI") && right.contains("MIDI"));
    t.clear_pointer_selection();
    assert_eq!(t.edit_target_label(0), None);
}

#[test]
fn takes_whole_clip_clears_only_range_and_keeps_audio_source_and_loop() {
    let mut t = timeline_with_clips();
    let c = t.clip.as_mut().unwrap();
    c.props.takes = elevate::musical::takes::Takes::new(2., 4., 0.);
    c.trim_start = 2.;
    c.trim_len = Some(2.);
    let file = c.file.clone();
    let id = c.id;
    t.selected_audio = vec![id];
    t.selected_midi.clear();
    t.time_selection = Some((5 * PPQ, 7 * PPQ));
    t.navigation.loop_region = Some((4 * PPQ, 8 * PPQ));
    let target = t.take_target(0).unwrap();
    assert!(target.part());
    t.select_whole_take(target);
    let whole = t.take_target(0).unwrap();
    assert!(!whole.part());
    assert_eq!(t.navigation.loop_region, Some((4 * PPQ, 8 * PPQ)));
    assert!(t.choose_take(whole, 0));
    assert_eq!(t.audio_clips().count(), 1);
    assert_eq!(t.clip.as_ref().unwrap().id, id);
    assert!(Arc::ptr_eq(&t.clip.unwrap().file, &file));
}
