use super::*;
use crate::musical::{
    arrangement_midi::PreparedMidiArrangement,
    midi_export::export_clip_to_smf,
    model::InstrumentId,
    scheduler::EventKind,
    time::FrameWindow,
    track::{Track, TrackKind},
};

fn clip(data: &[(i64, u8, u8)]) -> MidiClip {
    let mut p = Pattern::new(Tick(4 * PPQ)).unwrap();
    for &(t, pitch, v) in data {
        p.add_note(InstrumentId(1), Tick(t), Tick(120), pitch, v)
            .unwrap();
    }
    MidiClip::new("Bajo | salón", 0, 0., p)
}
fn source() -> MidiClip {
    clip(&[(0, 40, 100), (640, 41, 60), (960, 42, 100), (1600, 43, 60)])
}
fn capture(c: &MidiClip) -> Groove {
    Groove::new(Arc::new(
        Template::capture(c, Meter::default(), Grid::Auto, 1).unwrap(),
    ))
}
#[test]
fn gradual_swing_keeps_the_two_originals_and_chord_voicing() {
    let src = source();
    let mut dst = clip(&[
        (0, 60, 80),
        (480, 65, 90),
        (480, 69, 70),
        (960, 62, 40),
        (1920, 72, 67),
    ]);
    let original = dst.clone();
    dst.groove = Some(capture(&src));
    let g = dst.groove.as_ref().unwrap();
    assert_eq!(g.template.swing(), Some(67));
    assert_eq!(g.template.division(), 8);
    for (v, off, accent) in [(100, 160, 20), (0, 0, 0), (50, 80, 10), (100, 160, 20)] {
        dst.groove.as_mut().unwrap().amount = v;
        let result = dst.playback_pattern();
        let notes = result.notes();
        assert_eq!(notes[0].velocity, 80 + accent);
        assert_eq!(notes[1].start.0, 480 + off);
        assert_eq!(notes[2].start.0, 480 + off);
        assert_eq!(
            (notes[1].velocity, notes[2].velocity),
            (90 - accent, 70 - accent)
        );
        assert_eq!(notes[4], original.notes()[4]);
        assert_eq!(dst.pattern, original.pattern);
    }
    dst.groove.as_mut().unwrap().bypass = true;
    assert_eq!(dst.playback_pattern(), original.pattern);
    assert_eq!(src.pattern, source().pattern);
}
#[test]
fn arrangement_and_smf_use_the_same_groove() {
    let mut dst = clip(&[(0, 60, 80), (480, 62, 80)]);
    dst.groove = Some(capture(&source()));
    let mut track = Track::new("test", TrackKind::Synth);
    track.instrument = Some(InstrumentId(1));
    let plan = PreparedMidiArrangement::compile(&[dst.clone()], &[track], 48000, 120.).unwrap();
    let on: Vec<_> = plan
        .events_in(FrameWindow::new(0, 48000).unwrap())
        .filter_map(|r| match r.event.kind {
            EventKind::NoteOn { velocity } => Some((r.event.sample_offset, velocity)),
            _ => None,
        })
        .collect();
    assert_eq!(on, [(0, 100), (16000, 60)]);
    let bytes = export_clip_to_smf(&dst, 120., Meter::default()).unwrap();
    let smf = midly::Smf::parse(&bytes).unwrap();
    let mut tick = 0;
    let mut notes = vec![];
    for e in &smf.tracks[1] {
        tick += e.delta.as_int();
        if let midly::TrackEventKind::Midi {
            message: midly::MidiMessage::NoteOn { vel, .. },
            ..
        } = e.kind
        {
            notes.push((tick, vel.as_int()));
        }
    }
    assert_eq!(notes, [(0, 100), (640, 60)]);
}
#[test]
fn sixteenths_trim_loop_muting_and_masks() {
    let mut src = clip(&[
        (0, 60, 70),
        (280, 61, 50),
        (470, 60, 100),
        (730, 61, 80),
        (960, 62, 10),
    ]);
    src.muted_notes.insert(src.notes()[4].id);
    let mut dst = clip(&[(0, 60, 60), (960, 61, 90), (1200, 62, 65), (1440, 63, 115)]);
    dst.trim_start = 1.;
    dst.props.looped = true;
    dst.trim_len = Some(6.);
    dst.groove = Some(capture(&src));
    assert_eq!(dst.groove.as_ref().unwrap().template.division(), 16);
    let p = dst.playback_pattern();
    assert_eq!(p.notes().len(), 6);
    assert_eq!(p.notes()[1].start.0, 280);
    assert_eq!(p.notes()[4].start.0, 3 * PPQ + 280);
    assert_eq!(p.notes()[2].start.0, 470);
    assert_eq!(p.notes()[2].velocity, 127);
    dst.groove.as_mut().unwrap().timing = false;
    assert_eq!(dst.playback_pattern().notes()[1].start.0, 240);
    dst.groove.as_mut().unwrap().velocity = false;
    dst.groove.as_mut().unwrap().timing = true;
    assert_eq!(dst.playback_pattern().notes()[1].velocity, 65);
}
#[test]
fn groove_does_not_stack_swing_or_collapse_rolls_or_swallow_retriggers() {
    let mut dst = clip(&[
        (0, 60, 80),
        (640, 61, 80),
        (650, 61, 85),
        (960, 61, 80),
        (1440, 60, 80),
        (1920, 60, 80),
    ]);
    dst.pattern.notes[4].duration = Tick(480);
    dst.groove = Some(capture(&source()));
    let result = dst.playback_pattern();
    let n = result.notes();
    assert_eq!((n[1].start.0, n[2].start.0), (640, 650));
    assert_eq!(n[4].start.0 + n[4].duration.0, n[5].start.0);
    assert!(n.iter().all(|n| n.duration.0 > 0));
}
#[test]
fn bounded_storage_and_empty_sources() {
    let g = capture(&source());
    assert_eq!(Groove::decode(&g.encode()), Some(g));
    for invalid in [
        "",
        "101|3|1|8|0,5|x",
        "90|8|1|8|0,0|abc",
        "50|0|1|8|-|x",
        "100|3|1|16|120,0|X",
    ] {
        assert!(Groove::decode(invalid).is_none());
    }
    assert!(Template::capture(&clip(&[]), Meter::default(), Grid::Auto, 1).is_none());
}
