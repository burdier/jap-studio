use super::*;
use crate::musical::notation::{Score, Sign};

#[test]
fn ensemble_has_independent_instruments_with_a_shared_origin() {
    let score = parse(include_str!("../../../examples/trio.ly"), "Trio").unwrap();
    assert_eq!(score.meter.unwrap().label(), "3/4");
    assert_eq!(score.tempo.unwrap().bpm(), 96.);
    let parts = &score.parts;
    assert_eq!(
        parts.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(),
        ["Flauta", "Violín", "Piano"]
    );
    assert_eq!(
        parts
            .iter()
            .map(|p| p.pattern.notes().len())
            .collect::<Vec<_>>(),
        [10, 9, 28]
    );
    for (i, part) in parts.iter().enumerate() {
        assert!(
            parts[..i]
                .iter()
                .all(|other| other.instrument != part.instrument)
        );
        assert!(
            part.pattern
                .notes()
                .iter()
                .all(|n| n.instrument == part.instrument)
        );
        assert_eq!(part.pattern.length().0, 12 * PPQ);
        assert_eq!(part.reading.piano.is_some(), i == 2);
    }
    let melody = parts[0].pattern.notes();
    assert_eq!(melody[0].start, Tick(PPQ));
    assert_eq!(melody[4].duration, Tick(PPQ * 4));
    assert_eq!(parts[2].pattern.notes()[0].start, Tick(0));
}

#[test]
fn notation_round_trip_preserves_marks_skips_and_independent_voices() {
    let source = r#"
        \new PianoStaff <<
         \new Staff { \key ees \major \time 3/4 <<
            \new Voice { aes'8-1\p\<( ees''8~ ees''2~ ees''2. c''4\mf) g''2\trill }
            \new Voice { \voiceTwo s1*2880/3840 aes''8 s1*5280/3840 }
         >> }
         \new Staff { \clef bass \time 3/4 aes,4\sustainOn <aes c' ees'>4\arpeggio r4
            r2. c4\sustainOff r2 }
        >>"#;
    let score = parse(source, "Hands").unwrap();
    let p = &score.parts[0];
    let pattern = &p.pattern;
    assert_eq!(pattern.notes().len(), 10);
    let first = pattern.score_mark(NoteId(1));
    assert_eq!(first.slur_to, Some(NoteId(3)));
    assert_eq!(first.swell, Some((NoteId(3), true)));
    assert!(first.signs.contains(Sign::One));
    assert!(pattern.score_mark(NoteId(4)).signs.contains(Sign::Trill));
    assert_eq!(pattern.score_mark(NoteId(6)).pedal_to, Some(NoteId(10)));
    let ly = Score::project(pattern, score.meter.unwrap(), false, None, p.reading.piano)
        .lilypond(false)
        .unwrap();
    let copy = parse(&ly, "Restored").unwrap();
    let notes = |part: &Part| {
        part.pattern
            .notes()
            .iter()
            .map(|n| (n.start, n.pitch, n.duration))
            .collect::<Vec<_>>()
    };
    assert_eq!(notes(&copy.parts[0]), notes(p));
}

#[test]
fn single_staff_inherits_rhythm_and_keeps_flats() {
    let score = parse(
        r#"\language "english" \relative c' { bf8. c d4~ d8 r8 <e g b>4 }"#,
        "Solo",
    )
    .unwrap();
    let notes = score.parts[0].pattern.notes();
    assert_eq!(score.parts.len(), 1);
    assert_eq!(score.parts[0].name, "Solo");
    assert_eq!(
        notes.iter().map(|n| n.pitch).collect::<Vec<_>>(),
        [58, 60, 62, 64, 67, 71]
    );
    assert!(notes[0].expression.prefer_flat);
    assert_eq!(notes[1].duration, Tick(720));
    assert_eq!(notes[2].duration, Tick(1440));
    assert_eq!(notes[3].start, Tick(3360));
}

#[test]
fn simultaneous_voices_rests_and_tuplets_do_not_move_the_next_downbeat() {
    let score = parse(
        r#"\new Staff { << { \repeat unfold 2 { \tuplet 3/2 { c'8 d' e' } } } \\ { g2. } >> f'4 }"#,
        "Solo",
    )
    .unwrap();
    let p = &score.parts[0].pattern;
    assert_eq!(p.notes().len(), 8);
    assert_eq!(p.notes().last().unwrap().start, Tick(3 * PPQ));
    assert_eq!(p.length(), Tick(4 * PPQ));
    assert_eq!(p.notes()[0].duration, Tick(PPQ / 3));
}

#[test]
fn bad_input_never_returns_partial_music_or_executes_source() {
    for bad in [
        r#"\include "extra.ly""#,
        "#(display 123)",
        r"\transpose c d { c'4 }",
        r"\repeat unfold 999999 {c4}",
        r"\time 3/0",
        "c4*99999999",
        "<c e",
        "{ r4",
        "%{ comment",
        "c999",
        "x4",
    ] {
        let error = parse(&format!("{{ c'4 }}\n{bad}"), "Bad").unwrap_err();
        assert!(error.contains("Line 2"), "{error}");
    }
    assert!(parse(&format!("{}c4{}", "{".repeat(100), "}".repeat(100)), "Bad").is_err());
    assert!(parse("music = { c'4 } % unplayed definition", "None").is_err());
}
