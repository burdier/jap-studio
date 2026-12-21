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
