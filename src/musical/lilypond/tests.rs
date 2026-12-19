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
        r"\unknownMusic { c'4 }",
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

#[test]
fn named_vocal_parts_keep_their_lyrics_transposition_and_midi_tempo() {
    let data = parse(
        r#"
        \midi { \tempo 4 = 110 \context { \Voice \remove "Dynamic_performer" } }
        global = { \tempo Moderato \time 4/4 s1*2 }
        tune = \relative c' { \once \override Slur #'positions = #'(5 . 5)
            \shape #'((0 . 0) (0 . 1)) Slur e2( f) \breathe g1 }
        words = \lyricmode { \set ignoreMelismata = ##t Mi fa sol }
        \score { <<
          \new Staff << \new Voice \global
            \new Voice = "singer" { \dynamicUp \tune }
            \new Lyrics \lyricsto "singer" \words >>
          \new Staff << \new Voice \global
            \new Voice = "singer" { \clef bass \transpose c c, \tune } >>
        >> \layout {} \midi {} }
    "#,
        "Song",
    )
    .unwrap();
    assert_eq!(data.parts.len(), 2);
    assert_eq!(data.tempo.unwrap().bpm(), 110.);
    let high = &data.parts[0].pattern;
    let low = &data.parts[1].pattern;
    assert_eq!(high.score_lyric(NoteId(2)), Some("fa"));
    assert_eq!(low.score_lyric(NoteId(2)), None);
    for (a, b) in high.notes().iter().zip(low.notes()) {
        assert_eq!(
            (a.pitch - 12, a.start, a.duration),
            (b.pitch, b.start, b.duration)
        );
    }
    let text = Score::new(high, Meter::default(), false, None)
        .lilypond(false)
        .unwrap();
    assert!(text.contains("\\breathe"));
    let copy = parse(&text, "Song").unwrap();
    assert_eq!(copy.parts[0].pattern.score_lyric(NoteId(3)), Some("sol"));
}

#[test]
fn guitar_voices_share_a_pickup_and_written_voltas() {
    let data = parse(
        r##"
       top = \relative c' { \voiceOne \partial 8 cis16 d
           \repeat volta 2 { e4 \slashedGrace {gis8} fis8 }
           \alternative {{a4.}{gis4.}} }
       low = \relative c { \voiceTwo \partial 8 r8 a4. c'8\rest <cis a>8 q | e4. }
       \score { \new Staff \with { midiInstrument = #"acoustic guitar (nylon)" } <<
            \key a \major \time 3/8 \clef "treble_8"
            \context Voice = "top" \top
            \context Voice = "low" \low
       >> \midi { \tempo 4 = 90 } }
    "##,
        "Solo",
    )
    .unwrap();
    assert_eq!(data.parts.len(), 1);
    let p = &data.parts[0];
    assert_eq!(p.name, "acoustic guitar (nylon)");
    assert_eq!(p.pattern.length(), Tick(4800));
    let grace = p
        .pattern
        .notes()
        .iter()
        .find(|n| n.pitch == 68 && n.duration.0 < 200)
        .unwrap();
    assert_eq!((grace.start, grace.duration), (Tick(1330), Tick(108)));
    assert_eq!(
        p.pattern
            .notes()
            .iter()
            .filter(|n| n.start == Tick(2880))
            .count(),
        2
    );
    let ly = Score::new(&p.pattern, data.meter.unwrap(), false, None)
        .lilypond(false)
        .unwrap();
    for marker in ["\\partial", "\\key a \\major", "treble_8", "\\slashedGrace"] {
        assert!(ly.contains(marker));
    }
}

#[test]
fn swung_piano_triplets_are_not_stretched_or_rewritten_as_ties() {
    let data = parse(
        r#"\new PianoStaff <<
      \new Staff { \tempo "Swing" 4 = 106 \time 4/4 \key c \major
        \tuplet 3/2 { e''8 d'' c'' } b'2.~ | b'2 b'4 a'8 c''8 }
      \new Staff { \clef bass <d, d>4 <a d' f'>2 <a d' f'>4 | <d, d>1 }
    >>"#,
        "Piano",
    )
    .unwrap();
    let part = &data.parts[0];
    let before = part.pattern.clone();
    let meta = part.pattern.import_timing();
    assert_eq!(meta.bpm(), Some(106.));
    assert_eq!(meta.scale(), Some((0, false)));
    assert_eq!(meta.swing, 667);
    let score = Score::project(
        &part.pattern,
        data.meter.unwrap(),
        false,
        None,
        part.reading.piano,
    );
    let ly = score.lilypond(false).unwrap();
    assert!(
        ly.contains(r"\tuplet 3/2 { e''8 d''8 c''8 } b'2.~ b'2"),
        "{ly}"
    );
    assert!(score.lilypond(true).unwrap().contains(r"\tuplet 3/2"));
    let mut live = part.pattern.clone();
    live.swing_playback(0);
    assert!(live.notes().iter().any(|n| n.start.0 == 7 * PPQ + 640));
    assert!(
        live.notes()
            .iter()
            .any(|n| n.start.0 == 320 && n.duration.0 == 320)
    );
    assert_eq!(part.pattern, before);
}
#[test]
fn tempo_changes_follow_music_without_overwriting_the_grid() {
    let data = parse(
        r"\new Staff { \key g \minor \tempo 4 = 120 g'4 \tempo 4 = 60 a'4 }",
        "Map",
    )
    .unwrap();
    let p = &data.parts[0].pattern;
    assert_eq!(p.import_timing().scale(), Some((7, true)));
    assert_eq!(p.notes()[1].start.0, PPQ);
    assert_eq!(p.performance_beats(), 3.);
}

#[test]
fn bound_voice_names_take_precedence_over_stem_commands() {
    let score = parse(
        r"voiceOne = { c'2 d' } voiceTwo = { g1 }
    \score { << \new Staff \voiceOne \new Staff \voiceTwo >> }",
        "Ricercare",
    )
    .unwrap();
    assert_eq!(score.parts.len(), 2);
    assert_eq!(score.parts[0].pattern.notes()[1].pitch, 62);
    assert_eq!(score.parts[1].pattern.notes()[0].pitch, 55);
}

#[test]
fn combined_parts_keep_a_shared_origin_and_ignore_layout_numbers() {
    let score = parse(
        r"\new Staff { \override TextScript.padding = #2.5
        \partcombine { c'4^\markup { Allegro } d' } { g2 } e'2 }",
        "Parts",
    )
    .unwrap();
    let events = crate::musical::fidelity::events(&score.parts[0].pattern);
    assert_eq!(
        events,
        [
            (0, 60, 960),
            (0, 55, 1920),
            (960, 62, 960),
            (1920, 64, 1920)
        ]
    );
}

#[test]
fn simultaneous_voices_inherit_durations_and_continue_leading_ties() {
    let score = parse(
        r"\new Staff { r16 << { c'8 d'~ } \\ { r e } >> << { d'16 e' } \\ { g8 } >> }",
        "Prelude",
    )
    .unwrap();
    let p = &score.parts[0].pattern;
    assert_eq!(p.length().0, 1680);
    assert!(
        p.notes()
            .iter()
            .any(|n| n.pitch == 62 && n.start.0 == 720 && n.duration.0 == 720)
    );
    assert!(
        p.notes()
            .iter()
            .any(|n| n.pitch == 52 && n.start.0 == 720 && n.duration.0 == 480)
    );
}
#[test]
fn lower_tie_does_not_consume_the_upper_unison() {
    let score = parse(
        r"\new Staff { << { r4 } \\ { g4~ } >> << { g8 r } \\ { g4 } >> }",
        "Parts",
    )
    .unwrap();
    assert_eq!(
        crate::musical::fidelity::events(&score.parts[0].pattern),
        [(0, 55, 1920), (960, 55, 480)]
    );
}
#[test]
fn a_triplet_can_start_with_a_rest_before_two_chords() {
    let score = parse(
        r"\new Staff { c'4 \times 2/3 { r8 <c' e'> <d' f'> } g'2 }",
        "Waltz",
    )
    .unwrap();
    let p = &score.parts[0].pattern;
    for interactive in [true, false] {
        let ly = Score::new(p, Meter::default(), false, None)
            .lilypond(interactive)
            .unwrap();
        assert!(ly.contains(r"\tuplet 3/2 { r8 "), "{ly}");
    }
}

#[test]
fn performance_uses_written_endings_once_per_pass() {
    let data = parse(
        r#"
        tune_a = \relative c' { \repeat volta 2 { c4 d } \alternative { { e } { f } } }
        \score { \tune_a \layout {} }
        \score { \unfoldRepeats \tune_a \midi {} }"#,
        "Volta",
    )
    .unwrap();
    let p = &data.parts[0].pattern;
    assert_eq!(
        p.notes().iter().map(|n| n.pitch).collect::<Vec<_>>(),
        [60, 62, 64, 60, 62, 65]
    );
    assert_eq!(p.length().0, 6 * PPQ);
}
#[test]
fn partial_ties_and_staff_transposition_do_not_affect_a_second_part() {
    let data = parse(
        r#"<< \new Staff { \transposition c <c'~ e'>4 <c' f'>4 }
        \new ChordNames \chordmode { c2:m } >>"#,
        "Guitar",
    )
    .unwrap();
    assert_eq!(
        crate::musical::fidelity::events(&data.parts[0].pattern),
        [(0, 48, 1920), (0, 52, 960), (960, 53, 960)]
    );
    assert_eq!(
        crate::musical::fidelity::events(&data.parts[1].pattern),
        [(0, 60, 1920), (0, 63, 1920), (0, 67, 1920)]
    );
}
#[test]
fn opening_grace_delays_both_hands_without_writing_an_extra_rest() {
    let data = parse(
        r"\new PianoStaff << \new Staff { \grace { b8 } c'4 } \new Staff { c4 } >>",
        "Grace",
    )
    .unwrap();
    let part = &data.parts[0];
    assert_eq!(
        crate::musical::fidelity::events(&part.pattern),
        [(0, 59, 108), (108, 60, 960), (108, 48, 960)]
    );
    let ly = Score::project(
        &part.pattern,
        Meter::default(),
        false,
        None,
        part.reading.piano,
    )
    .lilypond(false)
    .unwrap();
    assert!(ly.contains(r"\slashedGrace { b8 } c'4"), "{ly}");
}
#[test]
fn meter_changes_keep_their_written_boundary_across_sustained_notes() {
    let data = parse(
        r"\new Staff << { \time 3/4 s2. \time 2/4 s2 } { c'1~ c'4 } >>",
        "Meter",
    )
    .unwrap();
    let p = &data.parts[0].pattern;
    assert_eq!(p.notes()[0].duration.0, 5 * PPQ);
    let ly = Score::new(p, data.meter.unwrap(), false, None)
        .lilypond(false)
        .unwrap();
    assert!(ly.contains(r"s1*2880/3840 \time 2/4"), "{ly}");
    assert!(parse(r"<< { \time 3/4 c'4 } { \time 4/4 e'4 } >>", "Conflict").is_err());
}

#[test]
fn parallel_bars_keep_ties_across_selected_passages() {
    let data = parse(
        r"\parallelMusic #'(top bottom) { c'4~ | g2 | c'4 | a2 | }
        \score { << \new Staff \top \new Staff \bottom >> \midi { \transposition c } }",
        "Duo",
    )
    .unwrap();
    assert_eq!(
        crate::musical::fidelity::events(&data.parts[0].pattern),
        [(0, 48, 1920)]
    );
    assert_eq!(
        crate::musical::fidelity::events(&data.parts[1].pattern),
        [(0, 43, 1920), (1920, 45, 1920)]
    );
    assert!(parse(r"\parallelMusic #'(top bottom) { c4 | } \top", "Incomplete").is_err());
}

#[test]
fn score_wrappers_resolve_the_previous_definition_and_filter_tags() {
    let data = parse(
        r"alto = { \tag #'print { d'4 } \tag #'play { e'4 } }
        alto = { \keepWithTag #'play \alto }
        \new Staff { r4\sf \alto }",
        "Alto",
    )
    .unwrap();
    let p = &data.parts[0].pattern;
    assert_eq!(crate::musical::fidelity::events(p), [(960, 64, 960)]);
    assert!(p.score_mark(NoteId(1)).signs.contains(Sign::Sfz));
}

#[test]
fn legacy_tempo_and_binding_language_follow_the_edition() {
    let data = parse(
        r##"
        piano = { c'8 d' }
        violin = \relative c'' { \language "italiano" mi4 fa }
        \score { << \new Staff \violin \new Staff \piano >>
          \midi { \context { \Score tempoWholesPerMinute = #(ly:make-moment 180 8) } } }
    "##,
        "Duo",
    )
    .unwrap();
    assert_eq!(data.tempo.unwrap().bpm(), 90.);
    assert_eq!(data.parts[0].pattern.notes()[0].pitch, 76);
    assert_eq!(data.parts[1].pattern.notes()[0].pitch, 60);
}

#[test]
fn offbeat_triplets_keep_their_ratio_and_original_events() {
    let data = parse(r"{ r8 \tuplet 3/2 { c'8 d' e' } f'8 }", "Ballade").unwrap();
    let p = &data.parts[0].pattern;
    let ly = Score::new(p, Meter::default(), false, None)
        .lilypond(false)
        .unwrap();
    assert!(ly.contains(r"\tuplet 3/2 { c'8 d'8 e'8 }"), "{ly}");
    assert_eq!(p.notes()[1].start.0, 800);
}

#[test]
fn safe_engraving_helpers_leave_their_music_in_place() {
    let score = parse(
        r#"
       beamPos = #(define-music-function (parser location pos) (pair?)
          #{ \once \override Beam.positions = #pos #})
       barLine = #(define-music-function (parser location label music) (string? ly:music?)
          #{ \override TextSpanner.style = #'line $music #})
       \new Staff { \beamPos #'(1 . 2) \barLine "III" { c'8 d' } e'4 }
    "#,
        "Helpers",
    )
    .unwrap();
    let notes = score.parts[0].pattern.notes();
    assert_eq!(
        notes
            .iter()
            .map(|n| (n.pitch, n.start.0))
            .collect::<Vec<_>>(),
        [(60, 0), (62, 480), (64, 960)]
    );
    assert!(parse(r#"danger = #(define-music-function (x) (number?) #{ \override Beam.positions = #x c4 #}) { \danger #3 d }"#,"Timed").is_err());
    assert!(parse(r#"#(display "ignored?") { c4 }"#, "Unknown").is_err());
}

#[test]
fn relative_pitch_follows_the_written_sequence_across_parallel_lanes() {
    let score = parse(
        r#"\language "deutsch"
        \parallelMusic top,bottom \relative c' { g4 | d4 | a4 | e4 | }
        << \new Staff \top \new Staff \bottom >>"#,
        "Lanes",
    )
    .unwrap();
    let pitches = |i: usize| {
        score.parts[i]
            .pattern
            .notes()
            .iter()
            .map(|n| n.pitch)
            .collect::<Vec<_>>()
    };
    assert_eq!(pitches(0), [55, 45]);
    assert_eq!(pitches(1), [50, 40]);
}

#[test]
fn independent_staff_meters_and_harmonics_are_preserved() {
    let data = parse(
        r"<< \new Staff { \time 3/4 \harmonicByFret #12 c4 e2 }
                       \new Staff { \time 4/4 \harmonicByFret #7 g1 } >>",
        "Parts",
    )
    .unwrap();
    assert_eq!(
        data.parts[0].pattern.import_timing().meter.unwrap().label(),
        "3/4"
    );
    assert_eq!(
        data.parts[1].pattern.import_timing().meter.unwrap().label(),
        "4/4"
    );
    assert_eq!(data.parts[0].pattern.notes()[0].pitch, 60);
    assert_eq!(data.parts[1].pattern.notes()[0].pitch, 74);
}

#[test]
fn sounding_gates_preserve_the_written_chord_and_tempo_changes() {
    let data = parse(
        r"\new Staff { \tempo 4 = 40 <c' e'>4-. \tempo 4 = 120 d'4-. e'4\portato f'4-! }",
        "Gate",
    )
    .unwrap();
    let p = &data.parts[0].pattern;
    let before = p.clone();
    assert_eq!(
        p.notes().iter().map(|n| n.duration.0).collect::<Vec<_>>(),
        [320, 320, 480, 720, 240]
    );
    let ly = Score::new(p, Meter::default(), false, None)
        .lilypond(false)
        .unwrap();
    assert!(
        ly.contains(r"<c' e' >4\staccato")
            && ly.contains(r"d'4\staccato")
            && ly.contains(r"s1*960/3840 \tempo 4 = 120"),
        "{ly}"
    );
    assert_eq!(*p, before);
}

#[test]
fn tuplets_with_a_sustained_tail_mixed_figures_and_quintuplets() {
    let data=parse(r"{ \tuplet 3/2 { c'8 d' e'~ } e'4 \tuplet 5/4 { c'16 d' e' f' g' } \tuplet 3/2 { a'4 b'8 } }","Ratios").unwrap();
    let p = &data.parts[0].pattern;
    let before = p.clone();
    for interactive in [false, true] {
        let ly = Score::new(p, Meter::default(), false, None)
            .lilypond(interactive)
            .unwrap();
        assert_eq!(ly.matches(r"\tuplet 3/2").count(), 2, "{ly}");
        assert!(
            ly.contains(r"\tuplet 5/4") && ly.contains("e'8~ }") && ly.contains("a'4"),
            "{ly}"
        );
    }
    assert_eq!(*p, before);
}

#[test]
fn grouped_graces_do_not_insert_rests_or_replace_the_main_duration() {
    let data = parse(
        r"{ c'4 \grace { d'16 e' } f'4 \skip 4*3 g' }",
        "Grace and skip",
    )
    .unwrap();
    let p = &data.parts[0].pattern;
    let ly = Score::new(p, Meter::default(), false, None)
        .lilypond(false)
        .unwrap();
    assert!(ly.contains(r"c'4 \slashedGrace { d'16 e'16 } f'4"), "{ly}");
    assert_eq!(p.notes().last().unwrap().duration.0, PPQ);
    assert_eq!(p.notes().last().unwrap().start.0, 5 * PPQ);
}
