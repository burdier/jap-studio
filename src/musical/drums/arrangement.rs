//! Drum clip links, per-piece projection, MIDI-to-kit mapping, and absolute Arrangement plan.
use super::{DrumKitId, DrumPattern, DrumPatternId, DrumPiece, DrumSession};
use crate::musical::{
    clip::CapturedNote,
    clip::MidiClip,
    model::{InstrumentId, NoteId, Pattern},
    note_expression::NoteExpression,
    pitch_curve::PitchCurve,
    time::{PPQ, Tick},
};
use std::collections::{BTreeSet, HashMap, HashSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DrumClipTarget {
    pub kit: DrumKitId,
    pub piece: InstrumentId,
    pub pattern: DrumPatternId,
    pub linked: bool,
}

impl DrumClipTarget {
    pub fn resolve(self, session: &DrumSession) -> Result<Option<&DrumPattern>, String> {
        if self.kit != session.kit.id
            || !session
                .kit
                .pieces
                .iter()
                .any(|piece| piece.id == self.piece)
        {
            return Err("Drum clip missing kit or piece".into());
        }
        self.linked
            .then(|| {
                session
                    .pattern(self.pattern)
                    .ok_or_else(|| "Drum clip missing source pattern".into())
            })
            .transpose()
    }
}

/// Projected notes keep their identity; their duration spans the entire pattern.
pub fn piece_pattern(pattern: &Pattern, piece: InstrumentId) -> Result<Pattern, String> {
    let notes = pattern
        .notes()
        .iter()
        .filter(|note| note.instrument == piece)
        .cloned()
        .collect();
    pattern
        .with_notes(notes, pattern.next_id())
        .map_err(|error| error.to_string())
}

pub fn arrangement_pattern<'a>(
    clips: impl IntoIterator<Item = &'a MidiClip>,
    mut audible: impl FnMut(&MidiClip) -> bool,
) -> Result<Option<Pattern>, String> {
    let mut events = Vec::new();
    let mut end = 0_i64;
    for clip in clips {
        let Some(target) = clip.drum_target else {
            continue;
        };
        if clip.duration_beats() <= 0.0 {
            continue;
        }
        let origin = ticks(clip.start_beat)?;
        let duration = ticks(clip.duration_beats())?;
        if duration == 0 {
            continue;
        }
        let clip_end = origin
            .checked_add(duration)
            .ok_or("MIDI position out of range")?;
        end = end.max(clip_end);
        if clip.props.muted || !audible(clip) {
            continue;
        }
        let window = clip.playback_pattern();
        for note in window.notes() {
            let mut event = note.clone();
            event.id.0 = events.len() as u64 + 1;
            event.start.0 = origin
                .checked_add(note.start.0)
                .ok_or("Note out of range")?;
            event.duration.0 = event.duration.0.min(clip_end - event.start.0);
            if event.duration.0 <= 0 {
                continue;
            }
            if events.len() >= 32_768 {
                return Err("Drum plan exceeds 65536 events".into());
            }
            event.instrument = target.piece;
            event.pitch = (i16::from(event.pitch) + i16::from(clip.props.pitch_semitones))
                .clamp(0, 127) as u8;
            events.push(event);
        }
    }
    if end == 0 {
        return Ok(None);
    }
    Pattern::restore(Tick(end), events)
        .map(Some)
        .map_err(|error| error.to_string())
}

fn ticks(beat: f64) -> Result<i64, String> {
    let value = (beat * PPQ as f64).round();
    if !value.is_finite() || value < 0.0 || value >= i64::MAX as f64 {
        return Err("MIDI position out of range".into());
    }
    Ok(value as i64)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MappedDrumNote {
    pub piece: InstrumentId,
    pub pitch: u8,
    pub start: Tick,
    pub duration: Tick,
    pub velocity: u8,
    pub release_velocity: u8,
}

fn gm_role_keywords(pitch: u8) -> Option<&'static [&'static str]> {
    match pitch {
        35 | 36 => Some(&["kick", "bd", "bassdrum", "bass drum", "bombo"]),
        38 | 40 => Some(&["snare", "sd", "caja", "redoblante"]),
        37 | 39 => Some(&["clap", "cp", "rim", "stick", "palma"]),
        42 | 44 => Some(&[
            "closed",
            "chh",
            "ch",
            "hh",
            "hihat",
            "hi-hat",
            "hat",
            "charleston",
        ]),
        46 => Some(&["open", "ohh", "oh", "hihat", "hi-hat", "hat"]),
        41 | 43 | 45 | 47 | 48 | 50 => Some(&["tom"]),
        49 | 52 | 55 | 57 => Some(&["crash", "splash", "china", "cym"]),
        51 | 53 | 59 => Some(&["ride", "bell", "cym"]),
        54 | 56 | 60..=69 => Some(&["perc", "shaker", "cowbell", "conga", "bongo", "tamb"]),
        _ => None,
    }
}

fn find_piece_by_keywords(pieces: &[DrumPiece], keywords: &[&str]) -> Option<usize> {
    for &kw in keywords {
        if let Some(idx) = pieces
            .iter()
            .position(|piece| piece.name.to_ascii_lowercase().contains(kw))
        {
            return Some(idx);
        }
    }
    None
}

/// Maps captured or imported MIDI notes onto a drum kit's pieces.
/// When `target_piece` is given, all notes route to that piece (preserving their pitch).
/// When `prefer_mpc_linear` is true, notes map by chromatic pad offsets (`C1=36..`) first;
/// otherwise external MIDI notes match GM piece names first and distribute distinct pitches across pads.
pub fn map_midi_notes_to_drum_pieces(
    pieces: &[DrumPiece],
    notes: &[CapturedNote],
    target_piece: Option<InstrumentId>,
    prefer_mpc_linear: bool,
) -> Vec<MappedDrumNote> {
    if pieces.is_empty() || notes.is_empty() {
        return Vec::new();
    }
    if let Some(target_id) = target_piece
        && pieces.iter().any(|piece| piece.id == target_id)
    {
        return notes
            .iter()
            .map(|note| MappedDrumNote {
                piece: target_id,
                pitch: note.pitch,
                start: note.start,
                duration: Tick(note.duration.0.max(1)),
                velocity: note.velocity.clamp(1, 127),
                release_velocity: note.release_velocity,
            })
            .collect();
    }

    if prefer_mpc_linear {
        let base_notes_distinct = pieces
            .iter()
            .map(DrumPiece::base_note)
            .collect::<HashSet<_>>()
            .len()
            > 1;
        return notes
            .iter()
            .map(|note| {
                let lane = usize::from(note.pitch.saturating_sub(36));
                let piece = if note.pitch >= 36 && lane < pieces.len() {
                    &pieces[lane]
                } else if base_notes_distinct
                    && let Some(matched) =
                        pieces.iter().find(|piece| piece.base_note() == note.pitch)
                {
                    matched
                } else {
                    let octave_lane = [48u8, 60, 72, 24]
                        .into_iter()
                        .find(|&base| {
                            (base..base.saturating_add(16)).contains(&note.pitch)
                                && usize::from(note.pitch - base) < pieces.len()
                        })
                        .map(|base| usize::from(note.pitch - base));
                    &pieces[octave_lane.unwrap_or_else(|| usize::from(note.pitch) % pieces.len())]
                };
                MappedDrumNote {
                    piece: piece.id,
                    pitch: piece.base_note(),
                    start: note.start,
                    duration: Tick(note.duration.0.max(1)),
                    velocity: note.velocity.clamp(1, 127),
                    release_velocity: note.release_velocity,
                }
            })
            .collect();
    }

    let unique: BTreeSet<u8> = notes.iter().map(|note| note.pitch).collect();
    let base_notes_distinct = pieces
        .iter()
        .map(DrumPiece::base_note)
        .collect::<HashSet<_>>()
        .len()
        > 1;
    let max_linear = 36u8.saturating_add(pieces.len().min(64) as u8);
    let all_fit_mpc_pads = unique.iter().all(|&p| p >= 36 && p < max_linear);

    let mut pitch_to_lane: HashMap<u8, usize> = HashMap::with_capacity(unique.len());
    let mut used_lanes: HashSet<usize> = HashSet::new();
    let mut unassigned = Vec::new();

    for &pitch in &unique {
        let matched = if base_notes_distinct {
            pieces.iter().position(|piece| piece.base_note() == pitch)
        } else {
            None
        }
        .or_else(|| gm_role_keywords(pitch).and_then(|kws| find_piece_by_keywords(pieces, kws)))
        .or_else(|| all_fit_mpc_pads.then(|| usize::from(pitch - 36)));

        if let Some(lane) = matched {
            pitch_to_lane.insert(pitch, lane);
            used_lanes.insert(lane);
        } else {
            unassigned.push(pitch);
        }
    }

    let free_lanes: Vec<usize> = (0..pieces.len())
        .filter(|lane| !used_lanes.contains(lane))
        .collect();
    for (rank, pitch) in unassigned.into_iter().enumerate() {
        let lane = if !free_lanes.is_empty() {
            free_lanes[rank % free_lanes.len()]
        } else {
            rank % pieces.len()
        };
        pitch_to_lane.insert(pitch, lane);
    }

    notes
        .iter()
        .map(|note| {
            let lane = pitch_to_lane.get(&note.pitch).copied().unwrap_or(0);
            let piece = &pieces[lane];
            MappedDrumNote {
                piece: piece.id,
                pitch: piece.base_note(),
                start: note.start,
                duration: Tick(note.duration.0.max(1)),
                velocity: note.velocity.clamp(1, 127),
                release_velocity: note.release_velocity,
            }
        })
        .collect()
}

/// Inserts mapped drum notes into a `Pattern`, expanding its bar length to fit if necessary.
/// Optionally clears `replace_piece` first (for lane-targeted `.mid` drops), and skips exact
/// duplicate `(piece, start, pitch)` hits so multi-pass layering stays clean.
pub fn apply_mapped_drum_notes(
    pattern: &mut Pattern,
    mapped: &[MappedDrumNote],
    bar_ticks: i64,
    replace_piece: Option<InstrumentId>,
) -> Result<usize, String> {
    if mapped.is_empty() {
        return Ok(0);
    }
    let step_fallback = (bar_ticks / 16).max(1);
    let max_end = mapped
        .iter()
        .map(|note| {
            note.start
                .0
                .saturating_add(note.duration.0.max(step_fallback))
        })
        .max()
        .unwrap_or(bar_ticks.max(1));
    let bar = bar_ticks.max(1);
    let needed = ((max_end + bar - 1) / bar).max(1) * bar;
    if needed > pattern.length().0 {
        pattern
            .resize(Tick(needed))
            .map_err(|err| err.to_string())?;
    }
    let length = pattern.length().0.max(1);
    let mut notes = if let Some(target_id) = replace_piece {
        pattern
            .notes()
            .iter()
            .filter(|note| note.instrument != target_id)
            .cloned()
            .collect()
    } else {
        pattern.notes().to_vec()
    };
    let mut existing: HashSet<(InstrumentId, i64, u8)> = notes
        .iter()
        .map(|note| (note.instrument, note.start.0, note.pitch))
        .collect();
    let mut next_id = pattern.next_id();
    let mut added = 0usize;
    for note in mapped {
        let start = note.start.0.clamp(0, length - 1);
        let dur = note.duration.0.min(length - start).max(1);
        let key = (note.piece, start, note.pitch);
        if !existing.insert(key) {
            continue;
        }
        let expression = NoteExpression {
            release_velocity: note.release_velocity,
            ..NoteExpression::default()
        };
        notes.push(crate::musical::model::NoteEvent {
            id: NoteId(next_id),
            instrument: note.piece,
            start: Tick(start),
            duration: Tick(dur),
            pitch: note.pitch,
            velocity: note.velocity.clamp(1, 127),
            expression,
            pitch_curve: PitchCurve::default(),
        });
        next_id += 1;
        added += 1;
    }
    if added > 0 || replace_piece.is_some() {
        *pattern = pattern
            .with_notes(notes, next_id)
            .map_err(|err| err.to_string())?;
    }
    Ok(added)
}

#[cfg(test)]
mod tests {
    use super::super::kit::{DrumLayer, DrumMix, OffsetMode};
    use super::*;
    use crate::devices::sampler::SamplerParams;

    fn test_piece(id: u32, name: &str) -> DrumPiece {
        let mut sampler = SamplerParams::default();
        sampler.apply_drum_preset();
        DrumPiece {
            id: InstrumentId(id),
            name: name.to_owned(),
            layers: vec![DrumLayer {
                source: format!("{name}.wav"),
                velocity_min: 1,
                velocity_max: 127,
                start_offset: 0,
                offset_mode: OffsetMode::Fixed,
            }],
            sampler,
            choke_group: None,
            mix: DrumMix::default(),
            timing_offset: 0,
            timing_mode: OffsetMode::Fixed,
        }
    }

    fn captured(start: i64, pitch: u8, velocity: u8) -> CapturedNote {
        CapturedNote {
            start: Tick(start),
            duration: Tick(240),
            pitch,
            velocity,
            release_velocity: 64,
        }
    }

    #[test]
    fn maps_gm_drum_midi_to_named_kit_pieces() {
        let pieces = vec![
            test_piece(10, "Open Hat 808"),
            test_piece(11, "Punch Kick"),
            test_piece(12, "Crisp Snare"),
            test_piece(13, "Closed Hat"),
        ];
        let notes = vec![
            captured(0, 36, 110),
            captured(960, 38, 100),
            captured(480, 42, 90),
            captured(1440, 46, 95),
        ];
        let mapped = map_midi_notes_to_drum_pieces(&pieces, &notes, None, false);
        assert_eq!(mapped[0].piece, InstrumentId(11)); // 36 -> Kick
        assert_eq!(mapped[1].piece, InstrumentId(12)); // 38 -> Snare
        assert_eq!(mapped[2].piece, InstrumentId(13)); // 42 -> Closed Hat
        assert_eq!(mapped[3].piece, InstrumentId(10)); // 46 -> Open Hat
    }

    #[test]
    fn maps_unmatched_pitches_across_generic_kit_without_collapsing_to_first_pad() {
        let pieces = vec![
            test_piece(1, "Slice 1"),
            test_piece(2, "Slice 2"),
            test_piece(3, "Slice 3"),
        ];
        let notes = vec![
            captured(0, 36, 100),
            captured(480, 42, 90),
            captured(960, 49, 85),
        ];
        let mapped = map_midi_notes_to_drum_pieces(&pieces, &notes, None, false);
        assert_eq!(mapped[0].piece, InstrumentId(1));
        assert_eq!(mapped[1].piece, InstrumentId(2));
        assert_eq!(mapped[2].piece, InstrumentId(3));
    }

    #[test]
    fn apply_mapped_drum_notes_expands_bars_and_preserves_other_pieces() {
        let mut pat = Pattern::new(Tick(4 * PPQ)).unwrap();
        let kick_note = MappedDrumNote {
            piece: InstrumentId(1),
            pitch: 36,
            start: Tick(0),
            duration: Tick(240),
            velocity: 110,
            release_velocity: 64,
        };
        apply_mapped_drum_notes(&mut pat, &[kick_note], 4 * PPQ, None).unwrap();
        let snare_note = MappedDrumNote {
            piece: InstrumentId(2),
            pitch: 36,
            start: Tick(5 * PPQ),
            duration: Tick(240),
            velocity: 100,
            release_velocity: 64,
        };
        let added = apply_mapped_drum_notes(&mut pat, &[snare_note], 4 * PPQ, None).unwrap();
        assert_eq!(added, 1);
        assert_eq!(pat.length(), Tick(8 * PPQ));
        assert_eq!(pat.notes().len(), 2);
    }
}
