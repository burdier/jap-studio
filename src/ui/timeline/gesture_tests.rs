use super::{Timeline, TimelineArea};
use gpui::{Bounds, PinchEvent, ScrollDelta, ScrollEvent, TouchPhase, point, px, size};

#[test]
fn pinch_and_diagonal_scroll_preserve_edit_cursor_and_time_anchor() {
    let mut timeline = Timeline::new(32.0);
    timeline.lanes_bounds.set(Bounds::new(
        point(px(200.0), px(100.0)),
        size(px(800.0), px(400.0)),
    ));
    timeline.viewport.first_beat = 10.0;
    timeline.edit_beat = 12.0;
    let anchor = timeline.viewport.beat_at(200.0);
    let mut pinch = PinchEvent {
        position: point(px(400.0), px(150.0)),
        delta: 0.25,
        ..Default::default()
    };
    timeline.pinch(&pinch, TimelineArea::Lanes);
    assert_eq!(timeline.viewport.pixels_per_beat, 40.0);
    assert_eq!(timeline.viewport.beat_at(200.0), anchor);
    let before = timeline.viewport.first_beat;
    let scroll = ScrollEvent {
        position: pinch.position,
        delta: ScrollDelta::Pixels(point(px(-20.0), px(-30.0))),
        ..Default::default()
    };
    assert_eq!(timeline.scroll(&scroll, TimelineArea::Lanes), -30.0);
    assert_eq!(timeline.viewport.first_beat, before + 0.5);
    pinch.phase = TouchPhase::Cancelled;
    timeline.pinch(&pinch, TimelineArea::Lanes);
    assert_eq!(timeline.viewport.pixels_per_beat, 40.0);
    assert_eq!(timeline.edit_beat, 12.0);
}

fn arrangement() -> Timeline {
    let mut t = Timeline::new(32.);
    t.ruler_bounds.set(Bounds::new(
        point(px(200.), px(20.)),
        size(px(800.), px(26.)),
    ));
    t.lanes_bounds.set(Bounds::new(
        point(px(200.), px(46.)),
        size(px(800.), px(200.)),
    ));
    t
}

#[test]
fn reverse_box_drag_keeps_time_span_instead_of_expanding_to_clip_bounds() {
    use elevate::musical::{
        clip::MidiClip,
        model::Pattern,
        time::{PPQ, Tick},
    };
    let mut t = arrangement();
    t.viewport.first_beat = 2.;
    t.insert_midi_clip(MidiClip::new(
        "Piano",
        0,
        0.,
        Pattern::new(Tick(8 * PPQ)).unwrap(),
    ));
    t.navigation.loop_region = Some((0, 2 * PPQ));
    t.begin_midi_box(point(px(440.), px(60.)), false);
    t.update_midi_box(point(px(272.), px(84.)), 64.);
    let span = Some((4 * PPQ + PPQ / 2, 9 * PPQ + PPQ / 2));
    assert_eq!(t.visible_time_selection(), span);
    assert_eq!(t.settled_selection(), None);
    t.end_clip_drag();
    assert_eq!(t.selected_midi.len(), 1);
    assert_eq!(t.edit_beat(), 4.5);
    assert_eq!(t.active_region_ticks(), span);
    assert_eq!(t.settled_selection(), span);
    assert_eq!(t.navigation.loop_region, Some((0, 2 * PPQ)));
}

#[test]
fn ruler_click_seeks_and_small_ranges_survive_zoom_and_grid_snapping() {
    use elevate::musical::time::PPQ;
    let mut t = arrangement();
    t.snap = super::viewport::ArrangementSnap::Bar;
    let p = |x| point(px(x), px(30.));
    t.begin_ruler_selection(p(216.), false);
    t.move_region_drag(p(217.));
    assert_eq!(t.pending_ruler_seek(), Some(0.5));
    assert_eq!(t.finish_region_drag(), Some(None));
    t.begin_ruler_selection(p(232.), false);
    t.move_region_drag(p(216.));
    let expected = Some((PPQ / 2, PPQ));
    assert_eq!(t.visible_time_selection(), expected);
    assert_eq!(t.finish_region_drag(), Some(expected));
    t.set_scale(128.);
    assert_eq!(t.settled_selection(), expected);
    t.snap = super::viewport::ArrangementSnap::Sixteenth;
    t.begin_region_drag(p(200.), false);
    t.move_region_drag(p(234.));
    assert_eq!(t.finish_region_drag(), Some(Some((0, PPQ / 4))));
}

#[test]
fn additive_or_vertical_clip_selection_does_not_create_a_time_region() {
    let mut t = arrangement();
    for (additive, x) in [(true, 380.), (false, 241.)] {
        t.begin_midi_box(point(px(240.), px(50.)), additive);
        t.update_midi_box(point(px(x), px(148.)), 64.);
        assert_eq!(t.visible_time_selection(), None);
        t.end_clip_drag();
        assert_eq!(t.time_selection, None);
    }
}

#[test]
fn clip_header_lock_works_and_the_old_loop_position_is_free_for_dragging() {
    use elevate::musical::{
        clip::MidiClip,
        model::Pattern,
        time::{PPQ, Tick},
    };
    let mut t = arrangement();
    t.insert_midi_clip(MidiClip::new(
        "Bass",
        0,
        0.,
        Pattern::new(Tick(8 * PPQ)).unwrap(),
    ));
    let p = |x| point(px(x), px(53.));
    assert!(matches!(
        t.hit_clip_bar(p(257.), 64.),
        Some(super::ClipBarHit::Lock(_))
    ));
    assert!(t.hit_clip_bar(p(280.), 64.).is_none());
}

fn split_for_pointer(
    kind: super::DragKind,
) -> (
    Timeline,
    elevate::musical::clip::ClipId,
    elevate::musical::clip::ClipId,
) {
    use super::DragKind;
    use crate::audio::{AudioClip, AudioFile};
    use elevate::musical::{
        clip::{ClipId, MidiClip},
        model::Pattern,
        time::{PPQ, Tick},
    };
    let mut t = arrangement();
    let left = match kind {
        DragKind::Audio => {
            let id = ClipId::fresh();
            t.insert_audio_clip(AudioClip {
                id,
                name: "Source".into(),
                track: 0,
                start_beat: 0.,
                props: Default::default(),
                trim_start: 0.,
                trim_len: None,
                source_path_override: None,
                processing: Default::default(),
                file: std::sync::Arc::new(AudioFile {
                    name: "Source.wav".into(),
                    source_path: None,
                    sample_rate: 100,
                    frames: vec![[0.1, 0.1]; 400],
                    peaks: vec![[0., 0.1]],
                    max_peak: 0.1,
                }),
            });
            id
        }
        DragKind::Midi => {
            let clip = MidiClip::new("Source", 0, 0., Pattern::new(Tick(8 * PPQ)).unwrap());
            let id = clip.id;
            t.insert_midi_clip(clip);
            id
        }
    };
    assert!(t.split_clip(kind, 4.0));
    let right = match kind {
        DragKind::Audio => t.active_audio().unwrap().id,
        DragKind::Midi => t.midi_clip.as_ref().unwrap().id,
    };
    assert_ne!(left, right);
    (t, left, right)
}

#[test]
fn click_on_either_side_of_split_picks_that_half_even_when_both_were_selected() {
    use super::{DragKind, DragStart};
    for kind in [DragKind::Audio, DragKind::Midi] {
        for x in [327., 328.] {
            let (mut t, left, right) = split_for_pointer(kind);
            // The lane starts at x=200, 32 px/beat. Exactly x=328 is the right half.
            let p = point(px(x), px(80.));
            assert_eq!(
                t.toggle_pointer_clip(point(px(230.), px(80.)), 64.),
                Some(0)
            );
            assert_eq!(t.selected_audio.len() + t.selected_midi.len(), 2);
            assert!(match kind {
                DragKind::Audio => t.activate_audio_clip_at(p, 64.),
                DragKind::Midi => t.activate_midi_clip_at(p, 64.),
            });
            t.press_active_clip(kind, false);
            assert_eq!(t.begin_clip_drag(p, 64.), DragStart::Started);
            // A pixel of hand jitter near the seam must not resize the group.
            t.move_clip(point(px(x + 1.), px(80.)), 64., 1);
            assert!(!t.clip_moved());
            let (target, id) = t.pending_narrow_selection.take().unwrap();
            t.end_clip_drag();
            t.finish_clip_click(target, id);
            let expected = if x < 328. { left } else { right };
            match kind {
                DragKind::Audio => {
                    assert_eq!(t.focused_audio, Some(expected));
                    assert_eq!(t.selected_audio, [expected]);
                    assert!(t.selected_midi.is_empty());
                    assert_eq!(t.active_audio().unwrap().length_beats(t.tempo.bpm()), 4.);
                }
                DragKind::Midi => {
                    assert_eq!(t.selected_midi, [expected]);
                    assert!(t.selected_audio.is_empty());
                    assert_eq!(t.midi_clip.as_ref().unwrap().duration_beats(), 4.);
                }
            }
        }
    }
}

#[test]
fn box_at_split_only_targets_the_half_inside_the_selection() {
    use super::DragKind;
    for kind in [DragKind::Audio, DragKind::Midi] {
        let (mut t, left, right) = split_for_pointer(kind);
        // Start in the empty second lane and drag upwards to the first.
        for (from, to, expected) in [(250., 328., left), (410., 328., right), (328., 328., right)] {
            t.begin_midi_box(point(px(from), px(130.)), false);
            t.update_midi_box(point(px(to), px(80.)), 64.);
            t.end_clip_drag();
            let (audio, midi) = t.arrangement_edit_selection(0);
            match kind {
                DragKind::Audio => assert_eq!(audio, [expected]),
                DragKind::Midi => assert_eq!(midi, [expected]),
            }
        }
    }
}

#[test]
fn escape_restores_the_entire_move_before_mouse_up() {
    use super::{DragKind, DragStart};
    use elevate::musical::{
        clip::MidiClip,
        model::Pattern,
        time::{PPQ, Tick},
        track::{Track, TrackKind},
    };
    let tracks = [0, 1, 2].map(|_| Track::new("Lane", TrackKind::Audio));
    for (mixed, y) in [(false, 80.), (true, 80.), (true, 144.)] {
        let (mut t, _, right) = split_for_pointer(DragKind::Audio);
        if mixed {
            t.insert_midi_clip(MidiClip::new(
                "Keys",
                1,
                4.,
                Pattern::new(Tick(4 * PPQ)).unwrap(),
            ));
        }
        let p = point(px(370.), px(y));
        t.press_clip_at(p, 64., 1).unwrap();
        assert_eq!(t.begin_clip_drag(p, 64.), DragStart::Started);
        t.take_history_dirty();
        t.move_clip_in_tracks(point(px(434.), px(y + 64.)), 64., &tracks);
        let audio = t.active_audio().unwrap();
        assert_eq!((audio.id, audio.track, audio.start_beat), (right, 1, 6.));
        if mixed {
            let midi = t.midi_clip.as_ref().unwrap();
            assert_eq!((midi.track, midi.start_beat), (2, 6.));
        }
        assert!(t.cancel_midi_gesture());
        assert!(!t.clip_moved());
        assert!(t.sample_editor.pending.is_none());
        assert!(t.pending_narrow_selection.is_none());
        assert!(!t.end_clip_drag());
        assert!(!t.take_history_dirty());
        let audio = t.active_audio().unwrap();
        assert_eq!((audio.id, audio.track, audio.start_beat), (right, 0, 4.));
        assert_eq!(t.selected_audio, [right]);
        if mixed {
            let midi = t.midi_clip.as_ref().unwrap();
            assert_eq!((midi.track, midi.start_beat), (1, 4.));
            assert_eq!(t.selected_midi, [midi.id]);
        }
    }
}

#[test]
fn escape_restores_mix_of_audio_fades_and_midi_trims_then_audio_slip() {
    use super::DragKind;
    use elevate::musical::{
        clip::MidiClip,
        model::Pattern,
        sample_edit::ClipFade,
        time::{PPQ, Tick},
    };
    let (mut t, _, right) = split_for_pointer(DragKind::Audio);
    let fades = [
        ClipFade {
            start_us: 2_000_000,
            end_us: 2_750_000,
            bend: 8,
        },
        ClipFade {
            start_us: 3_250_000,
            end_us: 4_000_000,
            bend: -5,
        },
    ];
    let audio = t.active_audio_mut().unwrap();
    audio.trim_len = None;
    audio.processing.edit.fades = fades;
    let keys = MidiClip::new("Keys", 1, 4., Pattern::new(Tick(4 * PPQ)).unwrap());
    t.insert_midi_clip(keys.clone());
    let p = |x| point(px(x), px(144.));
    t.press_clip_at(p(455.), 64., 1).unwrap();
    assert!(t.begin_trim(p(455.), 64.));
    t.apply_trim(p(359.)).unwrap();
    assert_ne!(t.active_audio().unwrap().processing.edit.fades, fades);
    assert!(t.midi_clip.as_ref().unwrap().duration_beats() < 2.);
    // A short preview should not permanently shorten either fade.
    t.apply_trim(p(455.)).unwrap();
    assert_eq!(t.active_audio().unwrap().processing.edit.fades, fades);
    t.apply_trim(p(359.)).unwrap();
    assert!(t.cancel_midi_gesture());
    assert!(!t.clip_moved());
    assert!(!t.end_clip_drag());
    assert_eq!(t.midi_clip.as_ref(), Some(&keys));
    let c = t.active_audio().unwrap();
    assert_eq!((c.id, c.trim_start, c.trim_len), (right, 2., None));
    assert_eq!(c.processing.edit.fades, fades);

    t.begin_slip(point(px(380.), px(80.)), 64.).unwrap();
    t.apply_slip(point(px(412.), px(80.))).unwrap();
    assert!(t.active_audio().unwrap().trim_start < 2.);
    assert!(t.cancel_midi_gesture());
    assert!(!t.clip_moved());
    assert!(!t.end_clip_drag());
    let c = t.active_audio().unwrap();
    assert_eq!((c.id, c.trim_start, c.trim_len), (right, 2., None));
    assert_eq!(c.processing.edit.fades, fades);
}

#[test]
fn toggle_after_split_never_leaves_the_deselected_half_focused() {
    use super::DragKind;
    let left_at = point(px(249.), px(80.));
    let right_at = point(px(370.), px(80.));
    for kind in [DragKind::Audio, DragKind::Midi] {
        let (mut t, left, _) = split_for_pointer(kind);
        t.toggle_pointer_clip(left_at, 64.).unwrap();
        t.toggle_pointer_clip(right_at, 64.).unwrap();
        match kind {
            DragKind::Audio => {
                assert_eq!(t.selected_audio, [left]);
                assert_eq!(t.active_audio().unwrap().id, left);
                assert_eq!(t.focused_audio, Some(left));
            }
            DragKind::Midi => {
                assert_eq!(t.selected_midi, [left]);
                assert_eq!(t.midi_edit_targets(), [left]);
            }
        }
        t.toggle_pointer_clip(left_at, 64.).unwrap();
        assert!(t.selected_midi.is_empty() && t.selected_audio.is_empty());
        assert!(t.focused_audio.is_none());
    }
}

#[test]
fn audio_handle_and_shift_drag_select_the_actual_half_and_cancel_stale_clicks() {
    use super::DragKind;
    let (mut t, left, right) = split_for_pointer(DragKind::Audio);
    t.target_audio_handle(left, false);
    assert_eq!(t.selected_audio, [left]);
    assert_eq!(t.focused_audio, Some(left));
    assert_eq!(t.begin_slip(point(px(380.), px(80.)), 64.), Some(0));
    t.end_clip_drag();
    t.finish_clip_click(DragKind::Audio, left);
    assert_eq!(t.selected_audio, [right]);
    assert_eq!(t.focused_audio, Some(right));
}

#[test]
fn audio_selection_keeps_editor_closed_until_double_click_on_the_same_clip() {
    use super::DragKind;
    let (mut t, left, right) = split_for_pointer(DragKind::Audio);
    let p = point(px(250.), px(80.));
    for clicks in [1, 2] {
        assert!(t.press_clip_at(p, 64., clicks) == Some(DragKind::Audio));
        t.begin_clip_drag(p, 64.);
        assert!(!t.clip_moved());
        let editor = t.sample_editor.pending.take();
        t.end_clip_drag();
        assert_eq!(t.selected_audio, [left]);
        if clicks == 1 {
            assert!(editor.is_none());
        } else {
            let (kind, target) = editor.unwrap();
            assert_eq!(target, left);
            assert!(t.editor_target_matches(kind, target));
            t.target_audio_handle(right, false);
            assert!(!t.editor_target_matches(kind, target));
        }
    }
}

#[test]
fn cancel_invalidates_double_click_and_midi_still_opens_with_one_click() {
    use super::DragKind;
    let (mut audio, _, _) = split_for_pointer(DragKind::Audio);
    audio.press_clip_at(point(px(327.), px(80.)), 64., 1);
    audio.press_clip_at(point(px(328.), px(80.)), 64., 2);
    assert!(audio.sample_editor.pending.is_none());
    let p = point(px(380.), px(80.));
    audio.press_clip_at(p, 64., 1);
    audio.press_clip_at(p, 64., 2);
    assert!(audio.sample_editor.pending.is_some());
    audio.clear_pointer_selection();
    assert!(audio.sample_editor.pending.is_none());
    let (mut midi, _, right) = split_for_pointer(DragKind::Midi);
    midi.press_clip_at(p, 64., 1);
    let (kind, target) = midi.sample_editor.pending.take().unwrap();
    assert_eq!(target, right);
    assert!(midi.editor_target_matches(kind, target));
}
