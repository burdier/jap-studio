//! MIDI clips and notes persisted by ID; track references use TrackId.
mod operators;
mod score;
use super::{
    ProjectTrack,
    track::{read_bool, read_i64, read_string},
};
use crate::musical::{
    arp::ArpSpec,
    clip::{ClipId, ClipProps, MidiClip},
    drums::{DrumClipTarget, DrumKitId, DrumPatternId},
    flujo::Flujo,
    model::{InstrumentId, Pattern},
    motion::{Amount, Motion},
    track::{TrackId, TrackKind},
};
use loro::{LoroDoc, LoroMap, LoroMovableList, ToJson};
use std::collections::HashSet;

const CLIP_ORDER: &str = "midi_order";

pub(super) fn write_clips(
    doc: &LoroDoc,
    tracks: &[ProjectTrack],
    clips: &[MidiClip],
) -> Result<(), String> {
    let mut ids = HashSet::new();
    for clip in clips {
        if !ids.insert(clip.id.value()) {
            return Err("Duplicate MIDI clip ID".into());
        }
        let track = tracks
            .get(clip.track)
            .ok_or("MIDI track lane does not exist")?;
        if track.kind == TrackKind::Group && track.hilo.is_none() {
            return Err("A group without a Thread does not allow MIDI clips".into());
        }
        validate_clip(clip)?;
        if let Some(target) = clip.hilo_target
            && !tracks
                .iter()
                .any(|candidate| candidate.id == target && candidate.hilo.is_some())
        {
            return Err("Target MIDI Thread does not exist".into());
        }
    }
    let order = doc.get_movable_list(CLIP_ORDER);
    reconcile_order(
        &order,
        &clips.iter().map(|clip| clip.id.value()).collect::<Vec<_>>(),
    )?;
    for clip in clips {
        let map = doc.get_map(clip_key(clip.id.value()));
        map.insert("track", i64::from(tracks[clip.track].id.0))
            .map_err(err)?;
        map.insert(
            "hilo_target",
            clip.hilo_target.map_or(-1, |id| i64::from(id.0)),
        )
        .map_err(err)?;
        write_drum_target(&map, clip.drum_target)?;
        operators::write(&map, &clip.operators)?;
        score::write(&map, clip.score_setup)?;
        if let Some(groove) = &clip.groove {
            map.insert("groove", groove.encode()).map_err(err)?;
        } else if map.get("groove").is_some() {
            map.delete("groove").map_err(err)?;
        }
        for ((key, value), (_, default)) in clip
            .motion
            .flujo
            .settings()
            .into_iter()
            .zip(Flujo::default().settings())
        {
            if value != default || map.get(key).is_some() {
                map.insert(key, value).map_err(err)?;
            }
        }
        if clip.motion.original || map.get("motion_original").is_some() {
            map.insert("motion_original", clip.motion.original)
                .map_err(err)?;
        }
        for (key, amount) in [
            ("chord_accent", clip.chord_accent),
            ("motion_global", clip.motion.global),
            ("motion_balance", clip.motion.balance),
            ("motion_local", clip.motion.local),
        ] {
            if amount.encoded() != 0 || map.get(key).is_some() {
                map.insert(key, amount.encoded()).map_err(err)?;
            }
        }
        map.insert("name", clip.name.as_str()).map_err(err)?;
        map.insert("channel", i64::from(clip.channel))
            .map_err(err)?;
        map.insert("start", clip.start_beat).map_err(err)?;
        map.insert("trim_start", clip.trim_start).map_err(err)?;
        map.insert("trim_len", clip.trim_len.unwrap_or(-1.0))
            .map_err(err)?;
        map.insert("muted", clip.props.muted).map_err(err)?;
        map.insert("locked", clip.props.locked).map_err(err)?;
        map.insert("looped", clip.props.looped).map_err(err)?;
        write_takes(&map, clip.props.takes)?;
        map.insert("gain_db", f64::from(clip.props.gain_db))
            .map_err(err)?;
        map.insert("pitch", i64::from(clip.props.pitch_semitones))
            .map_err(err)?;
        map.insert("color", clip.props.color_index.map_or(-1, i64::from))
            .map_err(err)?;
        map.insert(
            "arp",
            clip.arp.as_ref().map_or_else(String::new, ArpSpec::encode),
        )
        .map_err(err)?;
        super::pattern::write(
            doc,
            "midi",
            clip.id.value(),
            &map,
            &clip.pattern,
            &clip.muted_notes,
        )?;
    }
    Ok(())
}

fn read_amount(map: &LoroMap, key: &str) -> Result<Amount, String> {
    if map.get(key).is_none() {
        return Ok(Amount::default());
    }
    Amount::decode(read_i64(map, key)?)
}

pub(super) fn read_clips(doc: &LoroDoc, tracks: &[ProjectTrack]) -> Result<Vec<MidiClip>, String> {
    let order = doc.get_movable_list(CLIP_ORDER);
    let mut clips = Vec::with_capacity(order.len());
    let mut ids = HashSet::new();
    for index in 0..order.len() {
        let id = order_id(&order, index).ok_or("Invalid MIDI clip ID")?;
        if !ids.insert(id) {
            return Err("Duplicate MIDI clip ID".into());
        }
        let map = doc.get_map(clip_key(id));
        let track_id = u32::try_from(read_i64(&map, "track")?)
            .map(TrackId)
            .map_err(|_| "Invalid MIDI TrackId")?;
        let track = tracks
            .iter()
            .position(|track| {
                track.id == track_id && (track.kind != TrackKind::Group || track.hilo.is_some())
            })
            .ok_or("MIDI clip track does not exist")?;
        let (pattern, muted_notes) = super::pattern::read(doc, "midi", id, &map)?;
        let trim_len = read_f64(&map, "trim_len")?;
        let color = read_i64(&map, "color")?;
        let clip = MidiClip {
            id: ClipId::restore(id)?,
            name: read_string(&map, "name")?,
            track,
            hilo_target: if map.get("hilo_target").is_none() || read_i64(&map, "hilo_target")? == -1
            {
                None
            } else {
                let target = u32::try_from(read_i64(&map, "hilo_target")?)
                    .map(TrackId)
                    .map_err(|_| "Invalid Thread TrackId")?;
                if !tracks
                    .iter()
                    .any(|candidate| candidate.id == target && candidate.hilo.is_some())
                {
                    return Err("Target MIDI Thread does not exist".into());
                }
                Some(target)
            },
            drum_target: read_drum_target(&map)?,
            operators: operators::read(&map)?,
            score_setup: score::read(&map)?,
            groove: if map.get("groove").is_some() {
                Some(
                    crate::musical::groove::Groove::decode(&read_string(&map, "groove")?)
                        .ok_or("Invalid clip groove")?,
                )
            } else {
                None
            },
            chord_accent: read_amount(&map, "chord_accent")?,
            motion: Motion {
                flujo: {
                    let mut values = [0; 10];
                    for (i, (key, default)) in Flujo::default().settings().into_iter().enumerate() {
                        values[i] = if map.get(key).is_some() {
                            read_i64(&map, key)?
                        } else {
                            default
                        };
                    }
                    Flujo::decode(values)?
                },
                original: map.get("motion_original").is_some()
                    && read_bool(&map, "motion_original")?,
                global: read_amount(&map, "motion_global")?,
                balance: read_amount(&map, "motion_balance")?,
                local: read_amount(&map, "motion_local")?,
            },
            start_beat: read_f64(&map, "start")?,
            pattern,
            channel: if map.get("channel").is_none() {
                1
            } else {
                u8::try_from(read_i64(&map, "channel")?).map_err(|_| "Invalid MIDI channel")?
            },
            props: ClipProps {
                muted: read_bool(&map, "muted")?,
                locked: read_bool(&map, "locked")?,
                looped: read_bool(&map, "looped")?,
                takes: read_takes(&map)?,
                gain_db: read_f64(&map, "gain_db")? as f32,
                pitch_semitones: i8::try_from(read_i64(&map, "pitch")?)
                    .map_err(|_| "Invalid MIDI pitch")?,
                color_index: match color {
                    -1 => None,
                    value => Some(u8::try_from(value).map_err(|_| "Invalid MIDI color")?),
                },
            },
            muted_notes,
            trim_start: read_f64(&map, "trim_start")?,
            trim_len: if trim_len == -1.0 {
                None
            } else {
                Some(trim_len)
            },
            arp: if map.get("arp").is_none() {
                None
            } else {
                let encoded = read_string(&map, "arp")?;
                if encoded.is_empty() {
                    None
                } else {
                    Some(ArpSpec::decode(&encoded)?)
                }
            },
        };
        validate_clip(&clip)?;
        clips.push(clip);
    }
    Ok(clips)
}

fn write_drum_target(map: &LoroMap, target: Option<DrumClipTarget>) -> Result<(), String> {
    if target.is_none() && map.get("drum_kit").is_none() {
        return Ok(());
    }
    map.insert(
        "drum_kit",
        target.map_or(-1, |target| i64::from(target.kit.0)),
    )
    .map_err(err)?;
    if let Some(target) = target {
        map.insert("drum_piece", i64::from(target.piece.0))
            .map_err(err)?;
        map.insert("drum_pattern", i64::from(target.pattern.0))
            .map_err(err)?;
        map.insert("drum_linked", target.linked).map_err(err)?;
    }
    Ok(())
}

fn read_drum_target(map: &LoroMap) -> Result<Option<DrumClipTarget>, String> {
    if map.get("drum_kit").is_none() || read_i64(map, "drum_kit")? == -1 {
        return Ok(None);
    }
    let id = |key| u32::try_from(read_i64(map, key)?).map_err(|_| "Invalid drum ID".to_string());
    Ok(Some(DrumClipTarget {
        kit: DrumKitId(id("drum_kit")?),
        piece: InstrumentId(id("drum_piece")?),
        pattern: DrumPatternId(id("drum_pattern")?),
        linked: read_bool(map, "drum_linked")?,
    }))
}

fn validate_clip(clip: &MidiClip) -> Result<(), String> {
    if !(1..=16).contains(&clip.channel)
        || clip.id.value() == 0
        || clip.id.value() >= i64::MAX as u64
        || !clip.start_beat.is_finite()
        || clip.start_beat < 0.0
        || !clip.trim_start.is_finite()
        || clip.trim_start < 0.0
        || clip
            .trim_len
            .is_some_and(|len| !len.is_finite() || len < 0.0)
        || !clip.props.gain_db.is_finite()
        || clip.pattern.next_id() > i64::MAX as u64
    {
        return Err("Invalid MIDI clip properties".into());
    }
    if let Some(target) = clip.drum_target
        && (clip.hilo_target.is_some()
            || target.kit.0 == 0
            || target.piece.0 == 0
            || target.pattern.0 == 0
            || clip
                .notes()
                .iter()
                .any(|note| note.instrument != target.piece)
            || (target.linked && !clip.muted_notes.is_empty()))
    {
        return Err("Invalid drum clip target".into());
    }
    Pattern::restore_with_next_id(
        clip.pattern.length(),
        clip.pattern.notes().to_vec(),
        clip.pattern.next_id(),
    )
    .map_err(|error| error.to_string())?;
    if !clip
        .muted_notes
        .iter()
        .all(|id| clip.notes().iter().any(|note| note.id == *id))
    {
        return Err("Muted note does not exist".into());
    }
    Ok(())
}

pub(super) fn reconcile_order(order: &LoroMovableList, desired: &[u64]) -> Result<(), String> {
    let keep: HashSet<_> = desired.iter().copied().collect();
    if keep.len() != desired.len() {
        return Err("Duplicate IDs".into());
    }
    for index in (0..order.len()).rev() {
        if !order_id(order, index).is_some_and(|id| keep.contains(&id)) {
            order.delete(index, 1).map_err(err)?;
        }
    }
    for &id in desired {
        if id == 0 || id >= i64::MAX as u64 {
            return Err("ID out of range".into());
        }
        if !(0..order.len()).any(|index| order_id(order, index) == Some(id)) {
            order.insert(order.len(), id as i64).map_err(err)?;
        }
    }
    for (target, &id) in desired.iter().enumerate() {
        let source = (target..order.len())
            .find(|&index| order_id(order, index) == Some(id))
            .ok_or("Incomplete order")?;
        if source != target {
            order.mov(source, target).map_err(err)?;
        }
    }
    Ok(())
}

pub(super) fn write_takes(
    map: &LoroMap,
    takes: Option<crate::musical::takes::Takes>,
) -> Result<(), String> {
    if let Some(t) = takes {
        for (key, value) in [
            ("take_period", t.period),
            ("take_length", t.length),
            ("take_phase", t.phase),
        ] {
            map.insert(key, value).map_err(err)?;
        }
    } else if map.get("take_period").is_some() {
        for key in ["take_period", "take_length", "take_phase"] {
            map.delete(key).map_err(err)?;
        }
    }
    Ok(())
}

pub(super) fn read_takes(map: &LoroMap) -> Result<Option<crate::musical::takes::Takes>, String> {
    if map.get("take_period").is_none() {
        return Ok(None);
    }
    crate::musical::takes::Takes::new(
        read_f64(map, "take_period")?,
        read_f64(map, "take_length")?,
        read_f64(map, "take_phase")?,
    )
    .map(Some)
    .ok_or_else(|| "Invalid loop take range".into())
}

pub(super) fn read_f64(map: &LoroMap, key: &str) -> Result<f64, String> {
    map.get(key)
        .and_then(|value| value.get_deep_value().to_json_value().as_f64())
        .filter(|value| value.is_finite())
        .ok_or_else(|| format!("Invalid MIDI {key}"))
}
pub(super) fn order_id(order: &LoroMovableList, index: usize) -> Option<u64> {
    order
        .get(index)
        .and_then(|value| value.get_deep_value().to_json_value().as_u64())
}
fn clip_key(id: u64) -> String {
    format!("midi:{id}")
}
fn err(error: loro::LoroError) -> String {
    error.to_string()
}

#[test]
fn groove_survives_project_round_trip_and_removal() {
    use crate::musical::{
        groove::{Grid, Groove, Template},
        time::{Meter, PPQ, Tick},
        track::TrackId,
    };
    let doc = LoroDoc::new();
    let tracks = [ProjectTrack {
        id: TrackId(1),
        name: "Test".into(),
        kind: TrackKind::Synth,
        parent: None,
        instrument: Some(1),
        hilo: None,
        weave_rule: None,
        muted: false,
        solo: false,
        sends: Vec::new(),
    }];
    let mut pat = Pattern::new(Tick(PPQ)).unwrap();
    pat.add_note(InstrumentId(1), Tick(0), Tick(120), 60, 97)
        .unwrap();
    pat.add_note(InstrumentId(1), Tick(600), Tick(120), 62, 64)
        .unwrap();
    let mut c = MidiClip::new("Tambora", 0, 0., pat);
    let mut g = Groove::new(
        Template::capture(&c, Meter::default(), Grid::Eighth, 1)
            .unwrap()
            .into(),
    );
    g.amount = 36;
    for setting in [None, Some(g), None] {
        c.groove = setting;
        write_clips(&doc, &tracks, std::slice::from_ref(&c)).unwrap();
        let loaded = read_clips(&doc, &tracks).unwrap();
        assert_eq!(loaded[0].groove, c.groove);
        assert_eq!(loaded[0].pattern, c.pattern);
    }
}
