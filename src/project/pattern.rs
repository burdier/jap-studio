//! Notes and automation for Arrangement and drum patterns.
mod source;
use super::{
    midi::{order_id, reconcile_order},
    track::{read_bool, read_i64},
};
use crate::musical::{
    model::{InstrumentId, NoteEvent, NoteId, Pattern},
    notation::{ScoreMark, Signs, Tie},
    note_expression::Articulation,
    pitch_curve::{MAX_PITCH_POINTS, PitchCurve, PitchPoint},
    time::Tick,
};
use loro::{LoroDoc, LoroMap, LoroValue, ValueOrContainer};
use std::collections::HashSet;

pub(super) fn write(
    doc: &LoroDoc,
    prefix: &str,
    id: u64,
    map: &LoroMap,
    pattern: &Pattern,
    muted_notes: &HashSet<NoteId>,
) -> Result<(), String> {
    if let Some(text) = pattern.original_ly.as_deref() {
        if super::track::read_string(map, "original_ly")
            .ok()
            .as_deref()
            != Some(text)
        {
            map.insert("original_ly", text).map_err(err)?;
        }
    } else if map.get("original_ly").is_some() {
        map.delete("original_ly").map_err(err)?;
    }
    source::write_layout(map, pattern.source_layout)?;
    source::write_changes(map, pattern)?;
    map.insert("pattern_len", pattern.length().0).map_err(err)?;
    map.insert(
        "next_note_id",
        i64::try_from(pattern.next_id()).map_err(|_| "Note ID out of range")?,
    )
    .map_err(err)?;
    super::midi_controls::write(doc, prefix, id, map, pattern)?;
    let notes = pattern.notes();
    let note_order = doc.get_movable_list(format!("{prefix}-notes:{id}"));
    reconcile_order(
        &note_order,
        &notes.iter().map(|note| note.id.0).collect::<Vec<_>>(),
    )?;
    for note in notes {
        let map = doc.get_map(format!("{prefix}-note:{id}:{}", note.id.0));
        map.insert("instrument", i64::from(note.instrument.0))
            .map_err(err)?;
        map.insert("start", note.start.0).map_err(err)?;
        map.insert("duration", note.duration.0).map_err(err)?;
        map.insert("pitch", i64::from(note.pitch)).map_err(err)?;
        map.insert(
            "release_velocity",
            i64::from(note.expression.release_velocity),
        )
        .map_err(err)?;
        map.insert("probability", i64::from(note.expression.probability))
            .map_err(err)?;
        map.insert("pan", i64::from(note.expression.pan))
            .map_err(err)?;
        if note.expression.slide != 64 || map.get("mpe_slide").is_some() {
            map.insert("mpe_slide", i64::from(note.expression.slide))
                .map_err(err)?;
        }
        if note.expression.pressure != 0 || map.get("mpe_pressure").is_some() {
            map.insert("mpe_pressure", i64::from(note.expression.pressure))
                .map_err(err)?;
        }
        if note.expression.articulation != Articulation::Normal || map.get("articulation").is_some()
        {
            let value: i64 = match note.expression.articulation {
                Articulation::Normal => 0,
                Articulation::Staccato => 1,
                Articulation::Accent => 2,
            };
            map.insert("articulation", value).map_err(err)?;
        }
        if note.expression.show_dynamic || map.get("show_dynamic").is_some() {
            map.insert("show_dynamic", note.expression.show_dynamic)
                .map_err(err)?;
        }
        if note.expression.prefer_flat || map.get("prefer_flat").is_some() {
            map.insert("prefer_flat", note.expression.prefer_flat)
                .map_err(err)?;
        }
        source::write_note(&map, pattern.source_marks.get(&note.id))?;
        let score = pattern.score_mark(note.id);
        if score != ScoreMark::default() || map.get("score_ticks").is_some() {
            let tie = match score.tie {
                Tie::Auto => 0,
                Tie::Separate => -1,
                Tie::Split => -2,
                Tie::To(id) => i64::try_from(id.0).map_err(|_| "Invalid tie target")?,
            };
            let slur = score
                .slur_to
                .map_or(Ok(0), |id| i64::try_from(id.0))
                .map_err(|_| "Invalid slur target")?;
            map.insert("score_ticks", i64::from(score.ticks))
                .map_err(err)?;
            map.insert("score_tie", tie).map_err(err)?;
            map.insert("score_slur", slur).map_err(err)?;
            let swell = match score.swell {
                Some((to, up)) => {
                    i64::try_from(to.0).map_err(|_| "Invalid hairpin target")?
                        * if up { 1 } else { -1 }
                }
                None => 0,
            };
            let pedal = score
                .pedal_to
                .map_or(Ok(0), |to| i64::try_from(to.0))
                .map_err(|_| "Invalid pedal target")?;
            for (key, value) in [
                ("score_signs", score.signs.bits()),
                ("score_swell", swell),
                ("score_pedal", pedal),
            ] {
                if value != 0 || map.get(key).is_some() {
                    map.insert(key, value).map_err(err)?;
                }
            }
        }
        let points = note.pitch_curve.points();
        if !points.is_empty() || map.get("pitch_curve").is_some() {
            let values: Vec<_> = points
                .iter()
                .flat_map(|point| {
                    [
                        LoroValue::I64(i64::from(point.at)),
                        LoroValue::I64(i64::from(point.cents)),
                    ]
                })
                .collect();
            map.insert("pitch_curve", LoroValue::List(values.into()))
                .map_err(err)?;
        }
        map.insert("velocity", i64::from(note.velocity))
            .map_err(err)?;
        map.insert("muted", muted_notes.contains(&note.id))
            .map_err(err)?;
    }

    Ok(())
}

pub(super) fn read(
    doc: &LoroDoc,
    prefix: &str,
    id: u64,
    map: &LoroMap,
) -> Result<(Pattern, HashSet<NoteId>), String> {
    let note_order = doc.get_movable_list(format!("{prefix}-notes:{id}"));
    let mut notes = Vec::with_capacity(note_order.len());
    let mut note_ids = HashSet::new();
    let mut marks = Vec::new();
    let mut source_marks = std::collections::BTreeMap::new();
    let mut muted_notes = HashSet::new();
    for index in 0..note_order.len() {
        let note_id = order_id(&note_order, index).ok_or("Invalid note ID")?;
        if !note_ids.insert(note_id) {
            return Err("Duplicate note ID".into());
        }
        let note = doc.get_map(format!("{prefix}-note:{id}:{note_id}"));
        if read_bool(&note, "muted")? {
            muted_notes.insert(NoteId(note_id));
        }
        if let Some(mark) = source::read_note(&note)? {
            source_marks.insert(NoteId(note_id), mark);
        }
        if note.get("score_ticks").is_some() {
            marks.push((NoteId(note_id), read_score_mark(&note)?));
        }
        notes.push(NoteEvent {
            id: NoteId(note_id),
            pitch_curve: read_pitch_curve(&note)?,
            instrument: InstrumentId(
                u32::try_from(read_i64(&note, "instrument")?)
                    .map_err(|_| "Invalid MIDI instrument")?,
            ),
            start: Tick(read_i64(&note, "start")?),
            duration: Tick(read_i64(&note, "duration")?),
            pitch: u8::try_from(read_i64(&note, "pitch")?).map_err(|_| "Invalid MIDI pitch")?,
            expression: crate::musical::note_expression::NoteExpression {
                articulation: if note.get("articulation").is_none() {
                    Articulation::Normal
                } else {
                    match read_i64(&note, "articulation")? {
                        0 => Articulation::Normal,
                        1 => Articulation::Staccato,
                        2 => Articulation::Accent,
                        _ => return Err("Invalid note articulation".into()),
                    }
                },
                prefer_flat: note.get("prefer_flat").is_some() && read_bool(&note, "prefer_flat")?,
                show_dynamic: note.get("show_dynamic").is_some()
                    && read_bool(&note, "show_dynamic")?,
                pan: if note.get("pan").is_none() {
                    0
                } else {
                    i8::try_from(read_i64(&note, "pan")?).map_err(|_| "Invalid note pan")?
                },
                release_velocity: if note.get("release_velocity").is_none() {
                    64
                } else {
                    u8::try_from(read_i64(&note, "release_velocity")?)
                        .map_err(|_| "Invalid release velocity")?
                },
                probability: if note.get("probability").is_none() {
                    100
                } else {
                    u8::try_from(read_i64(&note, "probability")?)
                        .map_err(|_| "Invalid probability")?
                },
                slide: if note.get("mpe_slide").is_none() {
                    64
                } else {
                    u8::try_from(read_i64(&note, "mpe_slide")?).map_err(|_| "Invalid MPE Slide")?
                },
                pressure: if note.get("mpe_pressure").is_none() {
                    0
                } else {
                    u8::try_from(read_i64(&note, "mpe_pressure")?)
                        .map_err(|_| "Invalid MPE Pressure")?
                },
            },
            velocity: u8::try_from(read_i64(&note, "velocity")?)
                .map_err(|_| "Invalid MIDI velocity")?,
        });
    }
    let next_note_id =
        u64::try_from(read_i64(map, "next_note_id")?).map_err(|_| "Invalid next note ID")?;
    // A concurrent merge can select the smaller of two valid allocator counters.
    if next_note_id == 0 {
        return Err("Invalid next note ID".into());
    }
    let next_note_id = notes
        .iter()
        .fold(next_note_id, |next, n| next.max(n.id.0.saturating_add(1)));
    let mut pattern =
        Pattern::restore_with_next_id(Tick(read_i64(map, "pattern_len")?), notes, next_note_id)
            .map_err(|error| error.to_string())?;
    pattern.source_marks = source_marks;
    if map.get("original_ly").is_some() {
        let text = super::track::read_string(map, "original_ly")?;
        if text.len() > crate::musical::lilypond::MAX_BYTES {
            return Err("Oversized score source".into());
        }
        pattern.original_ly = Some(text.into());
    }
    pattern.source_layout = source::read_layout(map)?;
    source::read_changes(map, &mut pattern)?;
    for (id, mark) in marks {
        pattern.set_score_mark(id, mark);
    }
    pattern.retain_score_marks();
    super::midi_controls::read(doc, prefix, id, map, &mut pattern)?;
    Ok((pattern, muted_notes))
}

fn read_score_mark(note: &LoroMap) -> Result<ScoreMark, String> {
    let ticks =
        u16::try_from(read_i64(note, "score_ticks")?).map_err(|_| "Invalid written duration")?;
    if i64::from(ticks) % (crate::musical::time::PPQ / 32) != 0 {
        return Err("Invalid written duration".into());
    }
    let tie = match read_i64(note, "score_tie")? {
        0 => Tie::Auto,
        -1 => Tie::Separate,
        -2 => Tie::Split,
        id if id > 0 => Tie::To(NoteId(id as u64)),
        _ => return Err("Invalid tie".into()),
    };
    let slur_to = match read_i64(note, "score_slur")? {
        0 => None,
        id if id > 0 => Some(NoteId(id as u64)),
        _ => return Err("Invalid slur".into()),
    };
    let optional = |key| {
        if note.get(key).is_some() {
            read_i64(note, key)
        } else {
            Ok(0)
        }
    };
    let signs = Signs::restore(optional("score_signs")?)?;
    let line = optional("score_swell")?;
    let swell = (line != 0).then_some((NoteId(line.unsigned_abs()), line > 0));
    let pedal = u64::try_from(optional("score_pedal")?).map_err(|_| "Invalid pedal target")?;
    let pedal_to = (pedal != 0).then_some(NoteId(pedal));
    Ok(ScoreMark {
        signs,
        swell,
        pedal_to,
        ticks,
        tie,
        slur_to,
    })
}

fn read_pitch_curve(map: &LoroMap) -> Result<PitchCurve, String> {
    let Some(value) = map.get("pitch_curve") else {
        return Ok(PitchCurve::default());
    };
    let ValueOrContainer::Value(LoroValue::List(values)) = value else {
        return Err("Invalid per-note pitch curve".into());
    };
    if values.len() > MAX_PITCH_POINTS * 2 || values.len() % 2 != 0 {
        return Err("Invalid pitch point count".into());
    }
    let mut points = Vec::with_capacity(values.len() / 2);
    for pair in values.chunks_exact(2) {
        let [LoroValue::I64(at), LoroValue::I64(cents)] = pair else {
            return Err("Invalid pitch point".into());
        };
        points.push(PitchPoint {
            at: u16::try_from(*at).map_err(|_| "Pitch position out of range")?,
            cents: i16::try_from(*cents).map_err(|_| "Pitch offset out of range")?,
        });
    }
    PitchCurve::new(points).map_err(|error| error.to_string())
}

fn err(error: loro::LoroError) -> String {
    error.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn imported_notation_survives_project_restore_and_note_rebuilds() {
        let source = r#"\new Staff <<
            \new Voice = "solo" { \clef "treble_8" \time 3/8 \partial 8 c'8 \time 2/4 \breathe d'4. }
            \new Lyrics \lyricsto "solo" { "Do" "Re" } >>"#;
        let data = crate::musical::lilypond::parse(source, "Song").unwrap();
        let mut p = data.parts.into_iter().next().unwrap().pattern;
        let doc = LoroDoc::new();
        let map = doc.get_map("test");
        for i in 0..2 {
            write(&doc, "midi", 1, &map, &p, &HashSet::new()).unwrap();
            let (mut restored, _) = read(&doc, "midi", 1, &map).unwrap();
            assert_eq!(restored, p);
            assert_eq!(restored.original_ly.as_deref(), Some(source));
            assert_eq!(restored.meter_changes[0].0, 480);
            assert_eq!(restored.meter_changes[0].1.label(), "2/4");
            if i == 0 {
                assert_eq!(restored.score_lyric(NoteId(2)), Some("Re"));
                restored.remove_note(NoteId(1)).unwrap();
                p = restored
                    .with_notes(restored.notes().to_vec(), restored.next_id())
                    .unwrap();
                assert_eq!(p.score_lyric(NoteId(1)), None);
            }
        }
    }

    #[test]
    fn score_marks_round_trip_and_clear_on_existing_notes() {
        let doc = LoroDoc::new();
        let map = doc.get_map("test");
        let mut pattern = Pattern::new(Tick(960)).unwrap();
        pattern
            .add_note(InstrumentId(1), Tick(0), Tick(480), 60, 80)
            .unwrap();
        pattern
            .add_note(InstrumentId(1), Tick(480), Tick(240), 60, 80)
            .unwrap();
        pattern
            .add_note(InstrumentId(1), Tick(720), Tick(240), 62, 80)
            .unwrap();
        for mark in [
            Articulation::Normal,
            Articulation::Accent,
            Articulation::Normal,
        ] {
            let mut notes = pattern.notes().to_vec();
            let written = if mark == Articulation::Normal {
                ScoreMark::default()
            } else {
                ScoreMark {
                    ticks: 480,
                    tie: Tie::To(NoteId(2)),
                    slur_to: Some(NoteId(3)),
                    signs: Signs::restore(1).unwrap(),
                    swell: Some((NoteId(3), false)),
                    pedal_to: Some(NoteId(2)),
                }
            };
            pattern.set_score_mark(notes[0].id, written);
            notes[0].expression.articulation = mark;
            notes[0].expression.prefer_flat = mark != Articulation::Normal;
            notes[0].expression.show_dynamic = mark != Articulation::Normal;
            pattern = pattern.with_notes(notes, pattern.next_id()).unwrap();
            write(&doc, "midi", 1, &map, &pattern, &HashSet::new()).unwrap();
            let (restored, _) = read(&doc, "midi", 1, &map).unwrap();
            assert_eq!(restored, pattern);
        }
    }
}
