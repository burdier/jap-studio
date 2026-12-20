//! Standard MIDI File (`.mid` / `.midi`) importer using `midly`.
//! No GPUI or CPAL: converts any `.mid` track/file into a `MidiClip` at `PPQ=960`.
use super::{
    automation::ControlLane,
    clip::{CapturedNote, MidiClip},
    model::{InstrumentId, Pattern},
    motion::Part,
    time::{Meter, PPQ, Tick},
};
use midly::{MidiMessage as SmfMsg, Smf, Timing, TrackEventKind};
use std::collections::{HashMap, VecDeque};

/// Parses `.mid` file bytes and builds a `MidiClip` normalized to `PPQ = 960`.
pub fn parse_smf_to_clip(
    bytes: &[u8],
    name: impl Into<String>,
    track_index: usize,
    start_beat: f64,
    instrument: InstrumentId,
) -> Result<MidiClip, String> {
    parse_smf_to_clip_with_meter(
        bytes,
        name,
        track_index,
        start_beat,
        instrument,
        Meter::default(),
    )
}

pub fn parse_smf_to_clip_with_meter(
    bytes: &[u8],
    name: impl Into<String>,
    track_index: usize,
    start_beat: f64,
    instrument: InstrumentId,
    meter: Meter,
) -> Result<MidiClip, String> {
    let smf = Smf::parse(bytes).map_err(|err| format!("Invalid MIDI file: {err}"))?;
    let file_ppq = match smf.header.timing {
        Timing::Metrical(ticks_per_beat) => i64::from(ticks_per_beat.as_int()).max(1),
        Timing::Timecode(fps, sub) => (i64::from(fps.as_int()) * i64::from(sub)).max(1),
    };

    use super::{
        notation::{ImportTiming, Reading},
        time::Tempo,
    };
    use midly::MetaMessage;
    let mut timing = ImportTiming::default();
    let mut first = [u64::MAX; 2];
    let mut tempos = std::collections::BTreeMap::new();
    // A merged SMF still needs a voice identity for simultaneous unisons.
    // Carry it with each captured note, never in a map keyed by (tick, pitch).
    let names: Vec<_> = smf
        .tracks
        .iter()
        .map(|track| {
            track
                .iter()
                .find_map(|e| match e.kind {
                    TrackEventKind::Meta(MetaMessage::TrackName(bytes)) => Some(
                        String::from_utf8_lossy(bytes)
                            .trim()
                            .trim_end_matches(':')
                            .to_lowercase(),
                    ),
                    _ => None,
                })
                .unwrap_or_default()
        })
        .collect();
    let named = |s: &str| match s {
        "melody" | "melodía" | "melodia" | "lead" | "vocal" | "vocals" => Some(Part::Melody),
        "piano" | "accompaniment" | "acompañamiento" | "accomp" | "backing" => Some(Part::Backing),
        _ => None,
    };
    let pair = [Part::Melody, Part::Backing]
        .into_iter()
        .all(|part| names.iter().any(|name| named(name) == Some(part)));
    let mut hands = [false; 2];
    let mut collected = Vec::new();
    let mut controls = Vec::new();
    for (track, label) in smf.tracks.iter().zip(names) {
        let hand = match label.as_str() {
            "upper" | "right hand" | "rh" => Some(false),
            "lower" | "left hand" | "lh" => Some(true),
            _ => None,
        };
        let part = pair.then(|| named(&label).unwrap_or(Part::Other));
        let mut cursor_raw: u64 = 0;
        let mut active: HashMap<(u8, u8), VecDeque<(Tick, u8)>> = HashMap::new();
        for event in track {
            cursor_raw = cursor_raw.saturating_add(u64::from(event.delta.as_int()));
            let tick = Tick(((cursor_raw as i128 * i128::from(PPQ)) / i128::from(file_ppq)) as i64);
            if let TrackEventKind::Meta(meta) = event.kind {
                match meta {
                    MetaMessage::Tempo(us) if matches!(smf.header.timing, Timing::Metrical(_)) => {
                        if let Ok(t) = Tempo::new(60_000_000. / f64::from(us.as_int())) {
                            tempos.insert(tick.0, t);
                            if tempos.len() > 4097 {
                                return Err("Too many tempo changes".into());
                            }
                        }
                    }
                    MetaMessage::TimeSignature(n, d, _, _) if d <= 4 && cursor_raw < first[0] => {
                        if let Ok(m) = Meter::new(n, 1 << d) {
                            timing.meter = Some(m);
                            first[0] = cursor_raw;
                        }
                    }
                    MetaMessage::KeySignature(k, m)
                        if (-7..=7).contains(&k) && cursor_raw < first[1] =>
                    {
                        timing.key = Some((k, m));
                        first[1] = cursor_raw;
                    }
                    MetaMessage::Text(t) | MetaMessage::Marker(t)
                        if t.trim_ascii().eq_ignore_ascii_case(b"swing") =>
                    {
                        timing.swing = 667
                    }
                    _ => {}
                }
            }
            if let TrackEventKind::Midi { channel, message } = event.kind {
                let ch = channel.as_int();
                match message {
                    SmfMsg::NoteOn { key, vel } if vel.as_int() != 0 => {
                        active
                            .entry((ch, key.as_int()))
                            .or_default()
                            .push_back((tick, vel.as_int()));
                    }
                    SmfMsg::NoteOn { key, vel } | SmfMsg::NoteOff { key, vel } => {
                        // Pair overlapping strikes FIFO on this track, channel and pitch.
                        // The smallest representable gate is one tick, independent of snap.
                        let pitch = key.as_int();
                        if let Some((start, velocity)) =
                            active.get_mut(&(ch, pitch)).and_then(VecDeque::pop_front)
                        {
                            collected.push((
                                CapturedNote {
                                    start,
                                    duration: Tick((tick.0 - start.0).max(1)),
                                    pitch,
                                    velocity,
                                    release_velocity: if matches!(message, SmfMsg::NoteOn { .. }) {
                                        64
                                    } else {
                                        vel.as_int()
                                    },
                                },
                                hand,
                                part,
                            ));
                        }
                    }
                    SmfMsg::Controller { controller, value } => controls.push((
                        tick,
                        ControlLane::Cc(controller.as_int()),
                        i16::from(value.as_int()),
                    )),
                    SmfMsg::PitchBend { bend } => {
                        controls.push((tick, ControlLane::PitchBend, bend.as_int()))
                    }
                    SmfMsg::ChannelAftertouch { vel } => {
                        controls.push((tick, ControlLane::Pressure, i16::from(vel.as_int())))
                    }
                    _ => {}
                }
            }
        }
    }

    if collected.is_empty() && controls.is_empty() {
        return Err("MIDI file contains no notes or controls".into());
    }

    let min_start = collected
        .iter()
        .map(|(n, _, _)| n.start.0)
        .min()
        .or_else(|| controls.iter().map(|(at, _, _)| at.0).min())
        .unwrap_or(0);
    let max_end = collected
        .iter()
        .map(|(n, _, _)| n.start.0 - min_start + n.duration.0)
        .chain(
            controls
                .iter()
                .map(|(at, _, _)| (at.0 - min_start).max(0).saturating_add(1)),
        )
        .max()
        .unwrap_or(PPQ);
    let bar_ticks = timing.meter.unwrap_or(meter).ticks_per_bar();
    let length_ticks = ((max_end + bar_ticks - 1) / bar_ticks).max(1) * bar_ticks;
    let mut pattern = Pattern::new(Tick(length_ticks)).map_err(|e| e.to_string())?;
    collected.sort_by_key(|(n, _, _)| (n.start.0, n.pitch));
    for (note, hand, part) in collected {
        let start = Tick((note.start.0 - min_start).max(0));
        let duration = Tick(note.duration.0.min(length_ticks - start.0).max(1));
        let id = pattern
            .add_note(instrument, start, duration, note.pitch, note.velocity)
            .map_err(|e| e.to_string())?;
        if let Some(lower) = hand {
            hands[usize::from(lower)] = true;
            pattern.source_marks.entry(id).or_default().lower = Some(lower);
        }
        if let Some(part) = part {
            pattern.source_marks.entry(id).or_default().part = Some(part);
        }
        pattern
            .set_note_property(
                id,
                super::note_expression::NoteProperty::ReleaseVelocity,
                i16::from(note.release_velocity),
            )
            .map_err(|e| e.to_string())?;
    }
    controls.sort_by_key(|(tick, _, _)| *tick);
    for (at, lane, value) in controls {
        let at = Tick((at.0 - min_start).max(0));
        if at < pattern.length() {
            pattern.set_control(lane, at, value)?;
        }
    }
    if !tempos.is_empty() {
        timing.tempo(
            tempos
                .range(..=min_start)
                .next_back()
                .map_or_else(Tempo::default, |(_, t)| *t),
        );
        pattern.tempo_changes = tempos
            .into_iter()
            .filter(|(at, _)| *at > min_start)
            .map(|(at, t)| (at - min_start, (t.bpm() * 1000.).round() as u32))
            .collect();
    }
    timing.finish(&pattern);
    pattern.source_layout.timing = timing;
    pattern.source_layout.fifths = timing.key.map_or(0, |k| k.0);
    let mut reading = Reading::detect(&pattern, timing.meter.unwrap_or(meter));
    if hands == [true, true] {
        reading.piano = Some(super::notation::Piano::analyze(&pattern));
    }
    if timing.meter.is_some() {
        reading.triple = false;
    }
    if let Some(p) = &mut reading.piano {
        p.fifths = pattern.source_layout.fifths.clamp(-5, 5);
        if hands.contains(&true)
            || pattern
                .notes()
                .iter()
                .any(|n| matches!(n.duration.0, 80 | 160 | 320 | 640 | 1280))
        {
            p.simplify = false;
            p.legato = false;
        }
    }
    let mut clip = MidiClip::new(name, track_index, start_beat.max(0.0), pattern);
    if reading.piano.is_some() {
        clip.score_setup.manual = Some(reading);
    }
    Ok(clip)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn conductor_metadata_and_swing_are_independent_of_note_tracks() {
        let mut smf = b"MThd\0\0\0\x06\0\x01\0\x02\x01\xe0".to_vec();
        let conductor=b"\0\xff\x51\x03\x07\xa1\x20\0\xff\x58\x04\x03\x02\x18\x08\0\xff\x59\x02\xfe\x01\0\xff\x06\x05Swing\0\xff\x2f\0";
        let notes =
            b"\0\x90\x3c\x60\x81\x70\x80\x3c\x40\0\x90\x3e\x46\x81\x70\x80\x3e\x40\0\xff\x2f\0";
        for track in [&conductor[..], &notes[..]] {
            smf.extend_from_slice(b"MTrk");
            smf.extend_from_slice(&(track.len() as u32).to_be_bytes());
            smf.extend_from_slice(track);
        }
        let c = parse_smf_to_clip(&smf, "SMF", 0, 0., InstrumentId(1)).unwrap();
        let t = c.pattern.import_timing();
        assert_eq!(t.bpm(), Some(120.));
        assert_eq!(t.meter.unwrap().label(), "3/4");
        assert_eq!(t.scale(), Some((7, true)));
        assert_eq!(t.swing, 667);
        assert_eq!(c.pattern.length().0, 3 * PPQ);
        assert_eq!(c.notes()[1].start.0, 480);
    }
}
