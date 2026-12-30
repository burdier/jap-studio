//! Read self-contained LilyPond notation as data, with one pattern per instrument.
use super::{
    model::{InstrumentId, NoteEvent, NoteId, Pattern},
    notation::{Piano, Reading, ScoreMark},
    time::{Meter, PPQ, Tempo, Tick},
};
use std::collections::HashMap;
mod contexts;
mod events;
mod expressions;
mod harmony;
mod helpers;
mod music;
mod scripts;
mod settings;
mod structure;
#[cfg(test)]
mod tests;
mod tokens;
mod vocal;
use tokens::{Token, tokenize, unquote};

pub const MAX_BYTES: usize = 4 * 1024 * 1024;

#[derive(Debug)]
pub struct Imported {
    pub parts: Vec<Part>,
    pub meter: Option<Meter>,
    pub tempo: Option<Tempo>,
}

#[derive(Debug)]
pub struct Part {
    pub name: String,
    pub instrument: InstrumentId,
    pub pattern: Pattern,
    pub reading: Reading,
}

#[derive(Default)]
struct Staff {
    name: String,
    piano: bool,
    bass: bool,
    opening: Option<Meter>,
    fifths: Option<i8>,
    layout: super::notation::SourceLayout,
    hands: usize,
    sounding_shift: Option<i32>,
    context_id: String,
    voices: HashMap<String, std::ops::Range<usize>>,
    source: std::collections::BTreeMap<NoteId, super::notation::SourceMark>,
    notes: Vec<NoteEvent>,
    marks: HashMap<NoteId, ScoreMark>,
}

#[derive(Default)]
struct Output {
    swing: bool,
    lead: i64,
    midi_shift: i32,
    meters: std::collections::BTreeMap<i64, Meter>,
    changes: std::collections::BTreeMap<i64, u32>,
    staves: Vec<Staff>,
    meter: Option<Meter>,
    tempo: Option<Tempo>,
    length: i64,
}

#[derive(Clone)]
struct Voice {
    staff: Option<usize>,
    pos: f64,
    duration: f64,
    scale: f64,
    relative: Option<i32>,
    octave: i32,
    transpose: i32,
    harmonic: (i32, i32),
    lower: Option<bool>,
    upward: bool,
    unfold: bool,
    keep: Option<(String, bool)>,
    chords: bool,
    voice: u8,
    breath: bool,
    previous: Vec<(u8, bool)>,
    last_attack: Vec<usize>,
    velocity: u8,
    pending_dynamic: Option<super::notation::Sign>,
    tied: Vec<usize>,
    parallel_ties: HashMap<usize, Vec<usize>>,
    slur: Option<NoteId>,
    hairpin: Option<(NoteId, bool)>,
    pedal: Option<NoteId>,
}

impl Default for Voice {
    fn default() -> Self {
        Self {
            staff: None,
            pos: 0.,
            duration: PPQ as f64,
            scale: 1.,
            relative: None,
            octave: 4,
            transpose: 0,
            harmonic: (0, 0),
            lower: None,
            upward: false,
            unfold: false,
            keep: None,
            chords: false,
            voice: 0,
            breath: false,
            previous: Vec::new(),
            last_attack: Vec::new(),
            velocity: 80,
            pending_dynamic: None,
            tied: Vec::new(),
            parallel_ties: HashMap::new(),
            slur: None,
            hairpin: None,
            pedal: None,
        }
    }
}

struct Reader<'a> {
    tokens: Vec<Token<'a>>,
    index: usize,
    variables: HashMap<&'a str, usize>,
    remaining: usize,
    notes: usize,
    old_relative: bool,
    binding_context: HashMap<usize, (f64, &'a str)>,
    bindings: HashMap<usize, (usize, usize)>,
    language: &'a str,
    output: Output,
}

pub fn parse(source: &str, title: &str) -> Result<Imported, String> {
    if source.len() > MAX_BYTES {
        return Err("LilyPond file exceeds 4 MiB".into());
    }
    let mut reader = Reader {
        tokens: tokenize(source)?,
        index: 0,
        variables: HashMap::new(),
        remaining: 16_000_000,
        notes: 0,
        old_relative: false,
        binding_context: HashMap::new(),
        bindings: HashMap::new(),
        language: "nederlands",
        output: Output::default(),
    };
    if let Err(message) = reader.document() {
        let line = reader
            .tokens
            .get(reader.index.saturating_sub(1))
            .map_or(1, |t| t.line);
        return Err(format!("Line {line}: {message}"));
    }
    let mut score = reader.output.finish(title)?;
    // Keep the source as inert data. Bound repetition in projects with hundreds of tracks.
    let original: std::sync::Arc<str> = source.into();
    let share = score.parts.len().saturating_mul(source.len()) <= 2 * MAX_BYTES;
    for (i, part) in score.parts.iter_mut().enumerate() {
        if share || i == 0 {
            part.pattern.original_ly = Some(original.clone());
        }
    }
    Ok(score)
}

impl Output {
    fn finish(mut self, title: &str) -> Result<Imported, String> {
        self.staves.retain(|staff| !staff.notes.is_empty());
        if self.staves.is_empty() {
            return Err("No playable notes in the LilyPond score".into());
        }
        let mut active = self.meter.unwrap_or_default();
        self.meters.retain(|_, m| {
            let change = *m != active;
            active = *m;
            change
        });
        if self.meters.len().saturating_mul(self.staves.len()) > 262144 {
            return Err("Too many staff meter changes".into());
        }
        // A grace before tick zero delays every part by the same number of MIDI ticks.
        let lead = (self.lead * 5 + 1) / 2;
        self.length += lead;
        let count = self.staves.len();
        let mut parts = Vec::with_capacity(count);
        for (index, mut staff) in self.staves.into_iter().enumerate() {
            let instrument = InstrumentId::fresh();
            for note in &mut staff.notes {
                note.instrument = instrument;
                if staff.sounding_shift.is_none() {
                    let pitch = i32::from(note.pitch) + self.midi_shift;
                    if !(0..=127).contains(&pitch) {
                        return Err("MIDI transposition outside pitch range".into());
                    }
                    note.pitch = pitch as u8;
                }
                if note.start.0 < 0 {
                    let start = self.lead + note.start.0;
                    let at = (start * 5 + 1) / 2;
                    note.duration = Tick(((start + note.duration.0) * 5 + 1) / 2 - at);
                    note.start = Tick(at);
                } else {
                    note.start.0 += lead;
                }
            }
            let mut pattern =
                Pattern::restore(Tick(self.length), staff.notes).map_err(|e| e.to_string())?;
            pattern.source_marks = staff.source;
            let mut timing = staff.layout.timing;
            timing.meter = staff.opening.or(self.meter);
            if let Some(t) = self.tempo {
                timing.tempo(t);
            }
            if self.swing {
                timing.swing = 667;
            }
            timing.finish(&pattern);
            staff.layout.timing = timing;
            staff.layout.fifths = timing.key.map_or(0, |k| k.0);
            staff.layout.lead = lead;
            pattern.source_layout = staff.layout;
            pattern.meter_changes = self.meters.iter().map(|(&t, &m)| (t, m)).collect();
            pattern.tempo_changes = self
                .changes
                .iter()
                .map(|(&at, &bpm)| (at + lead, bpm))
                .collect();
            for (id, mark) in staff.marks {
                pattern.set_score_mark(id, mark);
            }
            let piano = staff.piano.then(|| {
                let mut layout = Piano::analyze(&pattern);
                layout.simplify = false;
                layout.legato = false;
                if let Some((fifths, _)) = timing.key {
                    layout.fifths = fifths.clamp(-5, 5);
                }
                layout
            });
            let reading = Reading {
                performance: None,
                bass: staff.bass && !staff.piano,
                piano,
                triple: staff.piano
                    && self
                        .meter
                        .is_some_and(|m| (m.numerator(), m.denominator()) == (3, 4)),
            };
            let name = if matches!(staff.name.as_str(), "voice oohs" | "choir aahs") {
                format!("{} · {}", staff.name, if staff.bass { "F" } else { "G" })
            } else if !staff.name.trim().is_empty() {
                staff.name
            } else if count == 1 {
                title.to_owned()
            } else if staff.piano {
                format!("Piano {}", index + 1)
            } else {
                format!("{title} {}", index + 1)
            };
            parts.push(Part {
                name,
                instrument,
                pattern,
                reading,
            });
        }
        Ok(Imported {
            parts,
            meter: self.meter,
            tempo: self.tempo,
        })
    }
}

impl<'a> Reader<'a> {
    fn peek(&self) -> &'a str {
        self.tokens.get(self.index).map_or("", |t| t.word)
    }

    fn take(&mut self) -> Result<&'a str, String> {
        let word = self.peek();
        if word.is_empty() {
            return Err("Unexpected end of LilyPond input".into());
        }
        self.remaining = self
            .remaining
            .checked_sub(10 + word.len())
            .ok_or("Music expansion limit reached")?;
        self.index += 1;
        Ok(word)
    }

    fn eat(&mut self, word: &str) -> Result<bool, String> {
        if self.peek() != word {
            return Ok(false);
        }
        self.take()?;
        Ok(true)
    }

    fn expect(&mut self, word: &str) -> Result<(), String> {
        if self.take()? == word {
            Ok(())
        } else {
            Err(format!("Expected {word}"))
        }
    }

    fn number(&mut self) -> Result<u32, String> {
        self.take()?
            .parse::<u32>()
            .ok()
            .filter(|&n| n > 0)
            .ok_or_else(|| "Expected a positive number".into())
    }

    fn fraction(&mut self) -> Result<(u32, u32), String> {
        let top = self.number()?;
        self.expect("/")?;
        Ok((top, self.number()?))
    }

    fn staff(&mut self, v: &mut Voice) -> Result<usize, String> {
        if let Some(id) = v.staff {
            return Ok(id);
        }
        let id = self.output.staves.len();
        if id >= 256 {
            return Err("Too many instruments (maximum 256)".into());
        }
        self.output.staves.push(Staff::default());
        v.staff = Some(id);
        Ok(id)
    }

    fn document(&mut self) -> Result<(), String> {
        self.select_performance()?;
        self.helpers()?;
        self.parallel_music()?;
        let mut voice = Voice::default();
        let mut lexical_duration = voice.duration;
        while !self.peek().is_empty() {
            if self
                .tokens
                .get(self.index + 1)
                .is_some_and(|t| t.word == "=")
            {
                let name = self.take()?;
                self.expect("=")?;
                if self
                    .peek()
                    .trim_start_matches(['#', '\'', '-'])
                    .parse::<u32>()
                    .is_ok()
                    && self.peek().starts_with('#')
                {
                    self.value()?;
                    continue;
                }
                if self.peek() == "#'"
                    && self
                        .tokens
                        .get(self.index + 1)
                        .is_some_and(|t| t.word.starts_with('"'))
                {
                    self.value()?;
                    continue;
                }
                if self.peek().starts_with('"')
                    || matches!(
                        self.peek(),
                        "##t" | "##f" | "#'none" | "#'landscape" | "#'portrait"
                    )
                {
                    self.take()?;
                    continue;
                }
                let start = self.index;
                // Validate the expression once. Only uses of the variable create tracks.
                let previous = std::mem::take(&mut self.output);
                self.binding_context
                    .insert(start, (lexical_duration, self.language));
                let mut definition = Voice {
                    duration: lexical_duration,
                    ..Default::default()
                };
                self.music(&mut definition, 0)?;
                lexical_duration = definition.duration;
                self.output = previous;
                if let Some(prev) = self.variables.insert(name, start) {
                    self.bindings.insert(start, (prev, self.index));
                }
            } else {
                self.music(&mut voice, 0)?;
            }
        }
        Ok(())
    }
}
