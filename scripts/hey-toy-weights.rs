//! Offline POP909 trainer, independent of the DAW and its audio engine.
//! From the repo root, with the project's compiled midly dependency in $DEPS:
//! rustc --edition 2024 scripts/hey-toy-weights.rs -L dependency="$DEPS" --extern midly="$(ls "$DEPS"/libmidly-*.rlib | head -1)" -o /tmp/train-toy
//! /tmp/train-toy /path/to/flat-midi-dir > src/musical/toy/weights.rs
//! rustfmt --edition 2024 src/musical/toy/weights.rs
use midly::{MetaMessage, MidiMessage, Smf, Timing, TrackEventKind};
use std::{error::Error, fs, path::Path};

#[derive(Default)]
struct Slot {
    lead: bool,
    count: usize,
    velocity: usize,
}

#[derive(Default)]
struct Stats {
    windows: usize,
    attacks: usize,
    notes: usize,
    trials: [[usize; 16]; 2],
    hit: [[usize; 16]; 2],
    chords: [usize; 16],
    accent: [f64; 16],
    transitions: [[usize; 3]; 3],
    sum: [[usize; 3]; 3],
}

fn group(count: usize) -> usize {
    match count {
        0..=3 => 0,
        4..=6 => 1,
        _ => 2,
    }
}

// POP909 recordings have pickup offsets. Fit a phase separately per song,
// with extra weight for bass attacks on downbeats, then snap to 16 divisions.
fn phase(piano: &[(i64, u8, u8)], span: i64) -> i64 {
    (0..span)
        .step_by((span / 192).max(1) as usize)
        .max_by_key(|&offset| {
            piano
                .iter()
                .map(|&(t, p, _)| {
                    let d = (t - offset).rem_euclid(span);
                    let q = (d * 16 + span / 2) / span;
                    let error = (d * 16 - q * span).abs();
                    let priority = match q % 16 {
                        0 => {
                            if p < 50 {
                                15
                            } else {
                                7
                            }
                        }
                        8 => 5,
                        4 | 12 => 4,
                        2 | 6 | 10 | 14 => 2,
                        _ => 1,
                    };
                    priority * (span - 2 * error)
                })
                .sum::<i64>()
        })
        .unwrap_or(0)
}

impl Stats {
    fn train(&mut self, path: &Path) -> Result<(), Box<dyn Error>> {
        let bytes = fs::read(path)?;
        let smf = Smf::parse(&bytes)?;
        let Timing::Metrical(ppq) = smf.header.timing else {
            return Err("expected PPQ".into());
        };
        let mut tempo = None;
        let mut piano = Vec::new();
        let mut lead = Vec::new();
        for track in &smf.tracks {
            let mut name = &b""[..];
            let mut time = 0i64;
            for event in track {
                time += i64::from(event.delta.as_int());
                match event.kind {
                    TrackEventKind::Meta(MetaMessage::TrackName(n)) => name = n,
                    TrackEventKind::Meta(MetaMessage::Tempo(us)) if tempo.is_none() => {
                        tempo = Some(us.as_int())
                    }
                    TrackEventKind::Midi {
                        message: MidiMessage::NoteOn { key, vel },
                        ..
                    } if vel.as_int() > 0 => match name {
                        b"PIANO" => piano.push((time, key.as_int(), vel.as_int())),
                        b"MELODY" => lead.push(time),
                        _ => {}
                    },
                    _ => {}
                }
            }
        }
        if piano.is_empty() || lead.is_empty() {
            return Err(format!("missing PIANO or MELODY in {}", path.display()).into());
        }
        let span = i64::from(ppq.as_int())
            * if tempo.unwrap_or(500_000) > 60_000_000 / 87 {
                2
            } else {
                4
            };
        let origin = phase(&piano, span) - span;
        let quantize = |t: i64| (((t - origin) * 16 + span / 2) / span) as usize;
        let mut bars = Vec::<[Slot; 16]>::new();
        for &(t, _, v) in &piano {
            let q = quantize(t);
            if bars.len() <= q / 16 {
                bars.resize_with(q / 16 + 1, Default::default);
            }
            let s = &mut bars[q / 16][q % 16];
            s.count += 1;
            s.velocity += usize::from(v);
        }
        for t in lead {
            let q = quantize(t);
            if let Some(row) = bars.get_mut(q / 16) {
                row[q % 16].lead = true
            }
        }
        self.notes += piano.len();
        let mean = piano.iter().map(|&(_, _, v)| f64::from(v)).sum::<f64>() / piano.len() as f64;
        let (mut prev2, mut prev) = (0, 0);
        for row in bars {
            let density = row.iter().filter(|s| s.count > 0).count();
            if density > 0 {
                self.windows += 1;
                self.attacks += density;
                if prev2 > 0 && prev > 0 {
                    self.transitions[group(prev2)][group(prev)] += 1;
                    self.sum[group(prev2)][group(prev)] += density;
                }
                for (i, s) in row.iter().enumerate() {
                    let m = usize::from(s.lead);
                    self.trials[m][i] += 1;
                    if s.count > 0 {
                        self.hit[m][i] += 1;
                        self.chords[i] += usize::from(s.count > 1);
                        self.accent[i] += s.velocity as f64 / s.count as f64 - mean;
                    }
                }
            }
            (prev2, prev) = (prev, density);
        }
        Ok(())
    }
    fn emit(&self) {
        let mut hit = [[0u8; 16]; 2];
        let mut chord = [0u8; 16];
        let mut accent = [0i8; 16];
        let mut next = [[0u8; 3]; 3];
        for i in 0..16 {
            let n = self.hit[0][i] + self.hit[1][i];
            let pooled = (n + 1) as f64 / (self.windows + 2) as f64;
            for (m, row) in hit.iter_mut().enumerate() {
                // Shrink rare melody-on cells toward their slot's pooled hit rate.
                row[i] = (100. * (self.hit[m][i] as f64 + 8. * pooled)
                    / (self.trials[m][i] + 8) as f64)
                    .round()
                    .clamp(1., 99.) as u8;
            }
            chord[i] = (100. * (self.chords[i] + 1) as f64 / (n + 2) as f64).round() as u8;
            accent[i] = (self.accent[i] / (n + 4) as f64).round().clamp(-127., 127.) as i8;
        }
        for (a, row) in next.iter_mut().enumerate() {
            for (b, item) in row.iter_mut().enumerate() {
                let mean = self.attacks as f64 / self.windows as f64;
                *item = (10. * (self.sum[a][b] as f64 + 4. * mean)
                    / (self.transitions[a][b] + 4) as f64)
                    .round() as u8;
            }
        }
        eprintln!(
            "{} piano notes, {} quantized attacks, {} nonempty windows, transition counts {:?}",
            self.notes, self.attacks, self.windows, self.transitions
        );
        println!(
            "//! Generated by scripts/hey-toy-weights.rs from POP909 001–012 (Music X Lab, 2020)."
        );
        println!(
            "//! {} active windows. Rows of HIT indicate absent/present melody attacks.",
            self.windows
        );
        println!("pub(super) const HIT: [[u8; 16]; 2] = {hit:?};");
        println!("pub(super) const CHORD: [u8; 16] = {chord:?};");
        println!("pub(super) const ACCENT: [i8; 16] = {accent:?};");
        println!(
            "// Tenths of attacks, indexed by the penultimate and last window (1–3, 4–6, 7+)."
        );
        println!("pub(super) const NEXT: [[u8; 3]; 3] = {next:?};");
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let dir = std::env::args_os().nth(1).ok_or("provide MIDI directory")?;
    let mut stats = Stats::default();
    for id in 1..=12 {
        stats.train(&Path::new(&dir).join(format!("{id:03}.mid")))?
    }
    stats.emit();
    Ok(())
}
