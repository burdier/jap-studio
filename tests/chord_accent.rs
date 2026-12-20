//! End-to-end playback, persistence and MIDI contracts for the chord fader.
use elevate::{
    musical::{
        arp::{ArpRate, ArpSpec},
        arrangement_midi::PreparedMidiArrangement,
        chord_accent::ChordAccent,
        clip::MidiClip,
        midi_export::export_clip_to_smf,
        model::{InstrumentId, Pattern},
        scheduler::EventKind,
        time::{FrameWindow, Meter, PPQ, Tick},
        track::{Track, TrackKind},
    },
    project::ProjectDoc,
};

fn clip(pitches: &[u8], velocities: &[u8]) -> MidiClip {
    let mut pattern = Pattern::new(Tick(PPQ * 4)).unwrap();
    for (&pitch, &velocity) in pitches.iter().zip(velocities) {
        pattern
            .add_note(InstrumentId(4), Tick(0), Tick(PPQ * 4), pitch, velocity)
            .unwrap();
    }
    MidiClip::new("Piano", 0, 0., pattern)
}

fn velocities(c: &MidiClip) -> Vec<u8> {
    c.playback_pattern()
        .notes()
        .iter()
        .map(|n| n.velocity)
        .collect()
}

#[test]
fn frozen_reference_accent_preserves_ids_timing_and_source_order() {
    // Reference predictions from forma_flexible with the source chord sum.
    for (keys, levels, expected) in [
        (
            vec![59, 44, 63, 56],
            vec![39, 97, 69, 60],
            vec![68, 76, 63, 58],
        ),
        (vec![43, 55, 59], vec![102, 78, 87], vec![95, 82, 90]),
        (vec![48, 60, 63], vec![100, 73, 72], vec![89, 76, 80]),
        (vec![60, 64, 67], vec![76; 3], vec![74, 81, 73]),
        (
            vec![36, 52, 55, 60, 64, 67],
            vec![80; 6],
            vec![90, 76, 77, 77, 82, 78],
        ),
    ] {
        let mut c = clip(&keys, &levels);
        let source = c.pattern.clone();
        assert_eq!(c.playback_pattern(), source);
        c.chord_accent = ChordAccent::new(100);
        assert_eq!(velocities(&c), expected);
        for (n, v) in c.notes().iter().zip(&expected) {
            assert_eq!(c.audition_velocity(n), *v);
        }
        let mut projected = c.playback_pattern();
        for n in source.notes() {
            projected.set_velocity(n.id, n.velocity).unwrap();
        }
        assert_eq!(projected, source);
        assert_eq!(c.pattern, source);
        c.chord_accent = c.chord_accent.toggled();
        assert_eq!(c.playback_pattern(), source);
        c.chord_accent = c.chord_accent.toggled();
        assert_eq!(velocities(&c), expected);
    }
}

#[test]
fn all_fader_positions_are_non_cumulative_and_preserve_exact_sums() {
    for v in [
        [1, 1, 1],
        [127; 3],
        [2, 1, 1],
        [1, 126, 127],
        [127, 127, 126],
        [19, 72, 118],
        [85; 3],
    ] {
        let mut c = clip(&[36, 52, 60], &v);
        let source = c.pattern.clone();
        for amount in (0..=100).rev() {
            c.chord_accent = ChordAccent::new(amount);
            let out = velocities(&c);
            assert!(out.iter().all(|x| (1..=127).contains(x)));
            let sum = |ns: &[u8]| ns.iter().map(|x| u16::from(*x)).sum::<u16>();
            assert_eq!(sum(&v), sum(&out));
            assert_eq!(c.pattern, source);
        }
        assert_eq!(c.playback_pattern(), source);
    }
    let mut c = clip(&[44, 56, 59, 63], &[97, 60, 39, 69]);
    c.chord_accent = ChordAccent::new(50);
    for ((dry, wet), half) in [97., 60., 39., 69.]
        .into_iter()
        .zip([76., 58., 68., 63.])
        .zip(velocities(&c))
    {
        assert!((f64::from(half) - (dry + wet) / 2.).abs() <= 1.);
    }
}

#[test]
fn mute_unisons_and_trim_do_not_manufacture_chords() {
    for pitches in [&[60][..], &[60, 64], &[60, 60, 64, 67]] {
        let mut c = clip(pitches, &[60, 91, 88, 67]);
        c.chord_accent = ChordAccent::new(100);
        assert_eq!(c.playback_pattern(), c.pattern);
    }
    let mut c = clip(&[60, 64, 67, 72], &[76, 76, 76, 126]);
    c.chord_accent = ChordAccent::new(100);
    c.muted_notes.insert(c.notes()[3].id);
    assert_eq!(velocities(&c), [74, 81, 73]);
    c.muted_notes.insert(c.notes()[0].id);
    assert_eq!(velocities(&c), [76, 76]);
    let mut c = clip(&[48, 55], &[65, 92]);
    c.pattern
        .add_note(InstrumentId(4), Tick(PPQ / 2), Tick(2 * PPQ), 68, 110)
        .unwrap();
    c.trim_start = 1.;
    c.chord_accent = ChordAccent::new(100);
    assert_eq!(velocities(&c), [65, 92, 110]);
}

#[test]
fn loops_and_arpeggiator_reuse_the_same_source_attack() {
    let mut c = clip(&[60, 64, 67], &[76; 3]);
    c.chord_accent = ChordAccent::new(100);
    c.props.looped = true;
    c.trim_len = Some(8.);
    assert_eq!(velocities(&c), [74, 81, 73, 74, 81, 73]);
    c.props.looped = false;
    c.trim_len = None;
    let mut arp = ArpSpec::default();
    arp.rate = ArpRate::Quarter;
    c.arp = Some(arp);
    assert_eq!(velocities(&c), [74, 81, 73, 74]);
    assert!(c.notes().iter().all(|n| n.velocity == 76));
}

#[test]
fn arrangement_updates_future_attacks_without_restriking_held_keys() {
    let mut c = clip(&[60, 64, 67], &[76; 3]);
    let mut t = Track::new("Keys", TrackKind::Synth);
    t.instrument = Some(InstrumentId(4));
    let plan = |c: &MidiClip| {
        PreparedMidiArrangement::compile_track(std::slice::from_ref(c), &t, 0, 48000, 120.).unwrap()
    };
    let dry = plan(&c);
    c.chord_accent = ChordAccent::new(100);
    let wet = plan(&c);
    assert_eq!(dry.end_frame(), wet.end_frame());
    let starts = |p: &PreparedMidiArrangement| {
        p.events_in(FrameWindow::new(0, 128).unwrap())
            .filter_map(|e| match e.event.kind {
                EventKind::NoteOn { velocity } => Some((e.event.pitch, velocity)),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    let mut on = starts(&wet);
    on.sort_unstable();
    assert_eq!(on, [(60, 74), (64, 81), (67, 73)]);
    assert!(PreparedMidiArrangement::note_changes(Some(&dry), Some(&wet)).is_empty());
    let mut changed = c.clone();
    changed.props.pitch_semitones = 1;
    let new = plan(&changed);
    let edits = PreparedMidiArrangement::note_changes(Some(&wet), Some(&new));
    assert_eq!(edits.iter().filter_map(|e| e.event(1234, true)).count(), 3);
    assert_eq!(edits.iter().filter_map(|e| e.event(1234, false)).count(), 3);
    let export = export_clip_to_smf(&c, 120., Meter::default()).unwrap();
    let mut exported: Vec<_> = midly::Smf::parse(&export)
        .unwrap()
        .tracks
        .iter()
        .flatten()
        .filter_map(|e| match e.kind {
            midly::TrackEventKind::Midi {
                message: midly::MidiMessage::NoteOn { key, vel },
                ..
            } => Some((key.as_int(), vel.as_int())),
            _ => None,
        })
        .collect();
    exported.sort_unstable();
    assert_eq!(exported, on);
    assert_eq!(c.pattern, clip(&[60, 64, 67], &[76; 3]).pattern);
}

#[test]
fn older_clips_default_to_dry_and_loro_history_keeps_bypass_per_clip() {
    let a = clip(&[44, 56, 59, 63], &[97, 60, 39, 69]);
    let mut b = a.duplicate();
    let t = Track::new("Keys", TrackKind::Synth);
    let doc = ProjectDoc::from_session("Accents", &[t], &[a.clone(), b.clone()]).unwrap();
    doc.commit_change("Before", 10000);
    assert_eq!(
        doc.midi_clips().unwrap()[0].chord_accent,
        ChordAccent::default()
    );
    b.chord_accent = ChordAccent::new(64);
    doc.reconcile_midi_clips(&[b.clone(), a.clone()]).unwrap();
    doc.commit_change("Set chord accent", 10001);
    let wet = b.clone();
    b.chord_accent = b.chord_accent.toggled();
    doc.reconcile_midi_clips(&[b.clone(), a.clone()]).unwrap();
    doc.commit_change("Bypass", 10002);
    let opened = ProjectDoc::import(&doc.snapshot().unwrap()).unwrap();
    assert_eq!(opened.midi_clips().unwrap(), [b.clone(), a.clone()]);
    let history = opened.history_commits(10);
    let previous = opened
        .checkout_commit(&history[history.len() - 2].frontiers)
        .unwrap();
    assert_eq!(previous.midi_clips().unwrap(), [wet, a.clone()]);
    b.chord_accent = ChordAccent::default();
    doc.reconcile_midi_clips(&[b.clone(), a.clone()]).unwrap();
    assert_eq!(doc.midi_clips().unwrap(), [b, a]);
}
