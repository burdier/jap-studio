//! Store a complete reading in one Loro register so concurrent edits cannot mix hands and meter.
use super::{LoroMap, err, read_string};
use crate::musical::{
    notation::{Performance, Piano, Reading, ScoreSetup, SystemBars},
    time::PPQ,
};

const KEY: &str = "score_layout";
const INVALID: &str = "Invalid MIDI clip score layout";

pub(super) fn write(map: &LoroMap, setup: ScoreSetup) -> Result<(), String> {
    if setup == ScoreSetup::default() && map.get(KEY).is_none() {
        return Ok(());
    }
    let layout = match setup.manual {
        None => "auto".to_owned(),
        Some(Reading {
            piano: Some(p),
            triple,
            ..
        }) => {
            format!(
                "piano {} {} {} {} {} {}",
                p.split, p.fifths, p.simplify, p.legato, p.pulse, triple
            )
        }
        Some(Reading {
            performance: Some(p),
            bass,
            ..
        }) => format!("part {} {} {}", bass, p.pulse(), p.division()),
        Some(r) => if r.bass { "bass" } else { "treble" }.to_owned(),
    };
    map.insert(KEY, format!("{} {layout}", setup.bars as u8))
        .map_err(err)?;
    Ok(())
}

pub(super) fn read(map: &LoroMap) -> Result<ScoreSetup, String> {
    if map.get(KEY).is_none() {
        return Ok(ScoreSetup::default());
    }
    let encoded = read_string(map, KEY)?;
    let mut words = encoded.split_ascii_whitespace();
    let bars = match words.next() {
        Some("1") => SystemBars::One,
        Some("2") => SystemBars::Two,
        Some("4") => SystemBars::Four,
        _ => return Err(INVALID.into()),
    };
    let manual = match words.next() {
        Some("auto") => None,
        Some(clef @ ("treble" | "bass")) => Some(Reading {
            bass: clef == "bass",
            ..Reading::default()
        }),
        Some("part") => {
            let bass = words.next().and_then(|v| v.parse().ok()).ok_or(INVALID)?;
            let pulse = words.next().and_then(|v| v.parse().ok()).ok_or(INVALID)?;
            let division = words.next().and_then(|v| v.parse().ok()).ok_or(INVALID)?;
            Some(Reading {
                bass,
                performance: Some(Performance::new(pulse, division).ok_or(INVALID)?),
                ..Default::default()
            })
        }
        Some("piano") => {
            fn field<T: std::str::FromStr>(v: Option<&str>) -> Result<T, String> {
                v.and_then(|s| s.parse().ok())
                    .ok_or_else(|| INVALID.to_owned())
            }
            let piano = Piano {
                split: field(words.next())?,
                fifths: field(words.next())?,
                simplify: field(words.next())?,
                legato: field(words.next())?,
                pulse: field(words.next())?,
            };
            if !(24..=96).contains(&piano.split)
                || !(-5..=5).contains(&piano.fifths)
                || !(PPQ * 9 / 10..=PPQ * 11 / 10).contains(&piano.pulse)
            {
                return Err(INVALID.into());
            }
            Some(Reading {
                piano: Some(piano),
                triple: field(words.next())?,
                bass: false,
                performance: None,
            })
        }
        _ => return Err(INVALID.into()),
    };
    if words.next().is_some() {
        return Err(INVALID.into());
    }
    Ok(ScoreSetup { bars, manual })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        musical::{
            clip::MidiClip,
            model::Pattern,
            time::Tick,
            track::{Track, TrackKind},
        },
        project::ProjectDoc,
    };

    #[test]
    fn distinct_readings_follow_clip_ids_and_reset_without_changing_notes() {
        let track = Track::new("Keys", TrackKind::Synth);
        let mut a = MidiClip::new("A", 0, 0., Pattern::new(Tick(PPQ)).unwrap());
        let mut b = a.duplicate();
        let doc = ProjectDoc::from_session("score", &[track], &[a.clone(), b.clone()]).unwrap();
        assert_eq!(
            doc.midi_clips().unwrap()[0].score_setup,
            ScoreSetup::default()
        );
        a.score_setup = ScoreSetup {
            bars: SystemBars::Four,
            manual: Some(Reading {
                piano: Some(Piano {
                    split: 62,
                    fifths: -3,
                    pulse: 1031,
                    simplify: false,
                    legato: true,
                }),
                triple: true,
                bass: false,
                performance: None,
            }),
        };
        b.score_setup.manual = Some(Reading {
            performance: Performance::new(1234, 16),
            bass: true,
            ..Reading::default()
        });
        for clips in [[b.clone(), a.clone()], [a.duplicate(), b.clone()]] {
            doc.reconcile_midi_clips(&clips).unwrap();
            let reopened = ProjectDoc::import(&doc.snapshot().unwrap()).unwrap();
            assert_eq!(reopened.midi_clips().unwrap(), clips);
        }
        b.score_setup = ScoreSetup::default();
        doc.reconcile_midi_clips(&[b.clone()]).unwrap();
        assert_eq!(doc.midi_clips().unwrap(), [b]);
    }
}
