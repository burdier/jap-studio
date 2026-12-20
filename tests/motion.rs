//! Independent velocity fixtures and end-to-end contracts for the four fields.
use elevate::{
    musical::{
        clip::MidiClip,
        midi_export::export_clip_to_smf,
        model::InstrumentId,
        motion::{Amount, Field},
        smf::parse_smf_to_clip,
        time::{Meter, PPQ},
        track::{Track, TrackKind},
    },
    project::ProjectDoc,
};

fn import(tracks: &[(&str, &[u8])]) -> MidiClip {
    let mut smf = b"MThd\0\0\0\x06\0\x01".to_vec();
    smf.extend((tracks.len() as u16).to_be_bytes());
    smf.extend(480u16.to_be_bytes());
    for (name, events) in tracks {
        let mut track = vec![0, 0xff, 3, name.len() as u8];
        track.extend(name.as_bytes());
        track.extend(*events);
        track.extend(b"\0\xff\x2f\0");
        smf.extend(b"MTrk");
        smf.extend((track.len() as u32).to_be_bytes());
        smf.extend(track);
    }
    parse_smf_to_clip(&smf, "Keys", 0, 0., InstrumentId(4)).unwrap()
}

fn mix(c: &mut MidiClip, amounts: [u8; 4]) -> Vec<u8> {
    for (field, amount) in Field::ALL.into_iter().zip(amounts) {
        c.set_amount(field, Amount::new(amount));
    }
    c.playback_pattern()
        .notes()
        .iter()
        .map(|n| n.velocity)
        .collect()
}

// Ten right-hand attacks, including one three-note chord. Durations in eighths.
fn phrase() -> MidiClip {
    let mut events = vec![];
    for (keys, vel, eighths) in [
        (&[60][..], 54, 1),
        (&[60], 65, 1),
        (&[60, 64, 67], 65, 2),
        (&[64], 61, 4),
        (&[72], 66, 1),
        (&[76], 95, 1),
        (&[72], 91, 4),
        (&[62], 70, 2),
        (&[65], 63, 2),
        (&[67], 57, 2),
    ] {
        for &p in keys {
            events.extend([0, 0x90, p, vel]);
        }
        let dt = 240u16 * eighths;
        events.extend([0x80 | (dt >> 7) as u8, (dt & 127) as u8]);
        for (i, &p) in keys.iter().enumerate() {
            if i != 0 {
                events.push(0);
            }
            events.extend([0x80, p, 64]);
        }
    }
    import(&[("RH", &events)])
}

#[test]
fn overlapping_strikes_keep_short_gates_and_both_releases() {
    let c = import(&[(
        "Piano",
        &[
            0, 0x90, 60, 71, 5, 0x90, 60, 98, 5, 0x80, 60, 11, 2, 0x90, 60, 0,
        ],
    )]);
    let notes = c
        .notes()
        .iter()
        .map(|n| {
            (
                n.start.0,
                n.duration.0,
                n.velocity,
                n.expression.release_velocity,
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(notes, [(0, 20, 71, 11), (10, 14, 98, 64)]);
}

#[test]
fn frozen_numpy_phrase_matches_global_local_and_full_velocity_projection() {
    let mut c = phrase();
    let dry = c.pattern.clone();
    // Reference from the V2 melody coefficients and a dense two-sided smoothing matrix.
    assert_eq!(
        mix(&mut c, [100, 0, 0, 0]),
        [59, 69, 68, 68, 68, 63, 62, 89, 85, 69, 64, 60]
    );
    assert_eq!(
        mix(&mut c, [0, 0, 100, 0]),
        [62, 64, 66, 66, 66, 69, 72, 73, 75, 70, 68, 66]
    );
    let both = mix(&mut c, [100, 0, 100, 0]);
    assert_eq!(both, [67, 68, 70, 70, 70, 70, 68, 67, 69, 69, 69, 69]);
    assert_eq!(mix(&mut c, [100, 100, 100, 0]), both);
    let mut seen = Vec::new();
    c.visit_performance(PPQ..2 * PPQ, |i, n, v| seen.push((i, n.pitch, v)));
    assert_eq!(seen, [(2, 60, 70), (3, 64, 70), (4, 67, 70)]);
    assert_eq!(c.pattern, dry);
}

#[test]
fn balance_distinguishes_unisons_and_excludes_the_extra_track() {
    let strike = [0, 0x90, 60, 76, 0x83, 0x60, 0x80, 60, 64];
    let other = [0, 0x90, 90, 91, 0x83, 0x60, 0x80, 90, 64];
    let mut c = import(&[("MELODY", &strike), ("PIANO", &strike), ("BRIDGE", &other)]);
    let out = mix(&mut c, [0, 100, 0, 0]);
    assert!(out[0] > 76 && out[1] < 76);
    assert_eq!(out[0] + out[1], 152);
    assert_eq!(out[2], 91);
    assert_eq!(mix(&mut c, [100; 4]), out);
    c.muted_notes.insert(c.notes()[1].id);
    assert_eq!(mix(&mut c, [100; 4]), [76, 91]);
    c.muted_notes.clear();
    assert_eq!(mix(&mut c, [100; 4]), out);
    let track = Track::new("Piano", TrackKind::Synth);
    let doc = ProjectDoc::from_session("Unison", &[track], &[c]).unwrap();
    let copy = ProjectDoc::import(&doc.snapshot().unwrap()).unwrap();
    let mut reopened = copy.midi_clips().unwrap();
    assert_eq!(mix(&mut reopened[0], [0, 100, 0, 0]), out);
}

#[test]
fn original_and_per_field_bypasses_round_trip_without_changing_notes() {
    let a = phrase();
    let mut b = a.duplicate();
    let dry = export_clip_to_smf(&b, 120., Meter::default()).unwrap();
    mix(&mut b, [62, 37, 81, 59]);
    b.motion.local = b.motion.local.toggled();
    let wet = b.playback_pattern();
    assert_ne!(wet, b.pattern);
    b.motion.original = true;
    assert_eq!(export_clip_to_smf(&b, 120., Meter::default()).unwrap(), dry);
    let t = Track::new("Keys", TrackKind::Synth);
    let doc = ProjectDoc::from_session("Dynamics", &[t], &[a.clone(), b.clone()]).unwrap();
    let copy = ProjectDoc::import(&doc.snapshot().unwrap()).unwrap();
    let mut clips = copy.midi_clips().unwrap();
    assert_eq!(clips, [a, b]);
    assert_eq!(clips[1].playback_pattern(), clips[0].pattern);
    clips[1].motion.original = false;
    assert_eq!(clips[1].playback_pattern(), wet);
    assert_eq!(clips[1].motion.local.toggled(), Amount::new(81));
    assert_eq!(clips[1].pattern, clips[0].pattern);
}

#[test]
fn edited_velocities_invalidate_analysis_and_audition_uses_the_full_clip() {
    let mut c = phrase();
    let old = mix(&mut c, [62, 37, 81, 59]);
    let id = c.notes()[6].id;
    c.pattern.set_velocity(id, 31).unwrap();
    let new = mix(&mut c, [62, 37, 81, 59]);
    assert_ne!(old[0..6], new[0..6]);
    for (note, v) in c.notes().iter().zip(new) {
        assert_eq!(c.audition_velocity(note), v);
    }
    c.pattern.set_velocity(id, 66).unwrap();
    assert_eq!(mix(&mut c, [62, 37, 81, 59]), old);
    assert_eq!(c.pattern, phrase().pattern);
}

#[test]
fn each_dynamics_action_has_a_distinct_command() {
    for field in Field::ALL {
        assert_eq!(Field::from_command(field.command()), Some(field));
        assert!(elevate::actions::find(field.command()).is_some());
    }
}

#[test]
fn flujo_matches_browser_fields_and_keeps_source_and_classic_intact() {
    let mut c = phrase();
    let source = c.pattern.clone();
    let classic = mix(&mut c, [55, 42, 90, 65]);
    let old = c.motion;
    c.motion.flujo.enabled = true;
    let velocities = |c: &MidiClip| {
        c.playback_pattern()
            .notes()
            .iter()
            .map(|n| n.velocity)
            .collect::<Vec<_>>()
    };
    // FlujoModel.predict on phrase(), mode fields, 4/4.
    let expected = [55, 59, 53, 56, 75, 71, 71, 81, 75, 58, 62, 51];
    assert_eq!(velocities(&c), expected);
    for (n, v) in c.notes().iter().zip(expected) {
        assert_eq!(c.audition_velocity(n), v);
    }
    c.motion.flujo.direction = 0;
    for (a, b) in velocities(&c).iter().zip(expected) {
        assert_eq!(a + b, 128);
    }
    c.motion.flujo.direction = 50;
    assert_eq!(velocities(&c), [64; 12]);
    c.motion.flujo.mix = 0;
    assert_eq!(c.playback_pattern(), source);
    c.motion.flujo = old.flujo;
    assert_eq!(velocities(&c), classic);
    assert_eq!(c.pattern, source);
}

#[test]
fn flujo_takes_are_reproducible_and_bounded_through_project_and_midi_export() {
    let mut c = phrase();
    let source = c.pattern.clone();
    let dry = export_clip_to_smf(&c, 120., Meter::default()).unwrap();
    c.motion.flujo.enabled = true;
    c.motion.flujo.freedom = 85;
    c.motion.flujo.mix = 73;
    c.motion.flujo.direction = 76;
    c.set_amount(Field::Balance, Amount::new(42).toggled());
    let first = c.playback_pattern();
    c.motion.flujo.take = 1;
    let next = c.playback_pattern();
    assert_ne!(first, next);
    assert_eq!(next, c.playback_pattern());
    c.visit_flujo(0..c.notes().len(), |i, r| {
        assert_eq!(r.velocity, next.notes()[i].velocity);
        assert!(r.velocity.abs_diff(r.center) <= r.margin + 1);
        assert_eq!(c.notes()[i].duration, next.notes()[i].duration);
        assert_eq!(c.notes()[i].start, next.notes()[i].start);
    });
    let t = Track::new("Piano", TrackKind::Synth);
    let doc = ProjectDoc::from_session("Flujo", &[t], &[c.clone()]).unwrap();
    let copy = ProjectDoc::import(&doc.snapshot().unwrap()).unwrap();
    let mut reopened = copy.midi_clips().unwrap().remove(0);
    assert_eq!(reopened.motion, c.motion);
    assert_eq!(next, reopened.playback_pattern());
    assert_ne!(
        export_clip_to_smf(&reopened, 120., Meter::default()).unwrap(),
        dry
    );
    reopened.motion.original = true;
    assert_eq!(
        export_clip_to_smf(&reopened, 120., Meter::default()).unwrap(),
        dry
    );
    assert_eq!(reopened.pattern, source);
}
