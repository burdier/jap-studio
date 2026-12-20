//! Both preview and print use this voice writer. Only SVG hit targets and
//! continuation marks at the cut edges of isolated systems are preview-specific.
use super::{
    Line, Meter, NoteId, Score, ScoreEdit, Tie, UNIT, WHOLE, WrittenNote, name,
    signs::{Lines, write_marks},
};
use std::{collections::HashMap, fmt::Write};

use super::tuplets::{mixed, rest_triplet, triplet_figure, tuplet};
pub(super) type Voice<'a> = [Vec<&'a WrittenNote>];

#[derive(Default, Clone, Copy)]
struct Phrase {
    open: Option<NoteId>,
    close: bool,
    lines: Lines,
}

// Resolve endpoints after voice allocation. Never emit unmatched parentheses
// after deleting, moving or respelling a note, or when paging through a clip.
fn phrases(voice: &Voice<'_>) -> Vec<Phrase> {
    if !voice
        .iter()
        .flatten()
        .any(|n| n.mark.slur_to.is_some() || n.mark.swell.is_some() || n.mark.pedal_to.is_some())
    {
        return vec![];
    }
    let indices: HashMap<_, _> = voice
        .iter()
        .enumerate()
        .flat_map(|(i, c)| c.iter().map(move |n| (n.id, i)))
        .collect();
    let mut result = vec![Phrase::default(); voice.len()];
    // Allocate one non-overlapping stream per kind in this voice. Only
    // emit a pair if both endpoints belong to this system.
    let mut last = [0; 3];
    for (i, chord) in voice.iter().enumerate() {
        for n in chord {
            let mark = n.mark;
            let endpoints = [mark.slur_to, mark.swell.map(|s| s.0), mark.pedal_to];
            for (k, id) in endpoints.into_iter().enumerate() {
                if i < last[k] {
                    continue;
                }
                let Some(end) = id
                    .and_then(|id| indices.get(&id).copied())
                    .filter(|&end| end > i)
                else {
                    continue;
                };
                match k {
                    0 => {
                        result[i].open = Some(n.id);
                        result[end].close = true;
                    }
                    1 => {
                        result[i].lines.swell = Some((n.id, mark.swell.unwrap().1));
                        result[end].lines.end_swell = true;
                    }
                    _ => {
                        result[i].lines.pedal = Some(n.id);
                        result[end].lines.end_pedal = true;
                    }
                }
                last[k] = end;
            }
        }
    }
    result
}

fn joins(n: &WrittenNote, next: &[&WrittenNote]) -> bool {
    matches!(n.mark.tie, Tie::To(id) if next.iter().any(|m|
        m.id == id && m.start == n.end && name(m.pitch,m.flat) == name(n.pitch,n.flat)))
}

pub(super) fn resolved(voice: &Voice<'_>, id: NoteId, edit: ScoreEdit) -> bool {
    if matches!(edit, ScoreEdit::Tie) {
        return voice
            .windows(2)
            .any(|pair| pair[0].iter().any(|n| n.id == id && joins(n, &pair[1])));
    }
    phrases(voice).iter().any(|p| match edit {
        ScoreEdit::Slur => p.open == Some(id),
        ScoreEdit::Line(Line::Pedal) => p.lines.pedal == Some(id),
        ScoreEdit::Line(_) => p.lines.swell.is_some_and(|(from, _)| from == id),
        _ => false,
    })
}

fn adjacent_grace(a: &[&WrittenNote], b: &[&WrittenNote]) -> bool {
    matches!((a,b),([x],[y]) if x.source.grace>0 && y.source.grace>0 && x.end==y.start)
}
fn grace_end(voice: &Voice<'_>) -> i64 {
    let count = voice
        .windows(2)
        .take_while(|w| adjacent_grace(&w[0], &w[1]))
        .count();
    voice[count][0].end
}

pub(super) fn write_voice(
    score: &Score,
    out: &mut String,
    voice: &Voice<'_>,
    other_voices: &[Vec<Vec<&WrittenNote>>],
    primary: bool,
    interactive: bool,
) {
    let markings = phrases(voice);
    let mut writer = Writer {
        tuplet: None,
        cut: None,
        out,
        first: score.first,
        meter: score.meter,
        pickup: score.layout.pickup,
        primary,
        interactive,
    };
    let mut cursor = score.first;
    let mut tuplet_end = 0;
    let mut tail = None;
    let mut mixed_end = None;
    let mut raw_cursor = 0;
    let mut stems_up = false;
    for (i, chord) in voice.iter().enumerate() {
        let head = chord[0];
        let start = head.start.max(score.first);
        if head.source.grace > 0 && chord.len() == 1 && head.start >= score.first {
            if i == 0 || !adjacent_grace(&voice[i - 1], chord) {
                let target = grace_end(&voice[i..]).min(score.end);
                writer.rest(cursor, target);
                cursor = target;
                writer.out.push_str("\\slashedGrace { ");
            }
            if interactive {
                write!(
                    writer.out,
                    "\\tweak output-attributes #'((id . \"n{}-{start}\")) ",
                    head.id.0
                )
                .unwrap();
            }
            write!(
                writer.out,
                "{}{} ",
                name(head.pitch, head.flat),
                head.source.grace
            )
            .unwrap();
            if !voice
                .get(i + 1)
                .is_some_and(|next| adjacent_grace(chord, next))
            {
                writer.out.push_str("} ");
            }
            continue;
        }
        if i >= tuplet_end
            && let Some(pair) = voice.get(i..i + 2)
            && let Some((from, den)) = rest_triplet(pair, score, cursor)
        {
            writer.rest(cursor, from);
            let rest = if primary { "r" } else { "s" };
            write!(writer.out, "\\tuplet 3/2 {{ {rest}{den} ").unwrap();
            writer.tuplet = Some(den);
            tuplet_end = i + 2;
        } else if mixed_end.is_none() {
            writer.rest(cursor, start);
        }
        if head.source.breath && head.start == start {
            writer.out.push_str("\\breathe ");
        }
        cursor = head.end.min(score.end);
        // Change voice style by measure, so a beam keeps a single direction.
        // An isolated collision elsewhere must not turn the whole melody stem-up.
        if primary && !other_voices.is_empty() && head.source.voice == 0 {
            let bar = score.meter.ticks_per_bar();
            let from = (start - writer.pickup).div_euclid(bar) * bar + writer.pickup;
            let to = ((cursor - 1 - writer.pickup).div_euclid(bar) + 1) * bar + writer.pickup;
            let overlap = other_voices.iter().any(|part| {
                let idx = part.partition_point(|c| c[0].end <= from);
                part.get(idx).is_some_and(|c| c[0].start < to)
            });
            if overlap != stems_up {
                writer.out.push_str(if overlap {
                    "\\voiceOne "
                } else {
                    "\\oneVoice "
                });
                stems_up = overlap;
            }
        }
        let next = voice.get(i + 1).map_or(&[][..], Vec::as_slice);
        if let [grace] = next
            && grace.source.grace > 0
            && cursor == grace.start
        {
            cursor = grace_end(&voice[i + 1..]).min(score.end);
        }
        if i >= tuplet_end
            && let Some(group) = tuplet(&voice[i..], score)
        {
            tuplet_end = i + group.count;
            writer.tuplet = Some(group.den);
            tail = Some(group.end);
            write!(writer.out, "\\tuplet {}/{} {{ ", group.count, group.normal).unwrap();
        }
        if i >= tuplet_end
            && let Some((count, end)) = mixed(&voice[i..], score)
        {
            tuplet_end = i + count;
            raw_cursor = start;
            mixed_end = Some(end);
            writer.out.push_str("\\tuplet 3/2 { ");
        }
        if mixed_end.is_some() {
            writer.triplet_rest(head.raw.0 - raw_cursor);
            writer.tuplet = triplet_figure(head.raw.1);
            raw_cursor = head.raw.0 + head.raw.1;
        }
        if i + 1 == tuplet_end {
            writer.cut = tail.take().filter(|&tick| tick < cursor);
        }
        writer.span(
            start,
            cursor,
            chord,
            next,
            markings.get(i).copied().unwrap_or_default(),
        );
        if i + 1 == tuplet_end && writer.tuplet.is_some() {
            if let Some(end) = mixed_end.take() {
                writer.triplet_rest(end - raw_cursor);
                cursor = end;
            }
            writer.out.push_str("} ");
            writer.tuplet = None;
        }
    }
    writer.rest(cursor, score.end);
}

struct Writer<'a> {
    tuplet: Option<i64>,
    cut: Option<i64>,
    out: &'a mut String,
    first: i64,
    meter: Meter,
    pickup: i64,
    primary: bool,
    interactive: bool,
}

// Reveal the next beat when a sustained note begins off it. In 3/4 a note
// starting on the second eighth and lasting to the barline reads 8~ 2.
fn figure(meter: Meter, tick: i64, end: i64, split: bool, explicit: bool) -> (i64, bool, i64) {
    let bar = meter.ticks_per_bar();
    let beat = meter.ticks_per_beat();
    let mut remaining = (end - tick).min(bar - tick % bar);
    if !explicit && tick % beat != 0 && remaining > beat {
        remaining = beat - tick % beat;
    }
    if split && remaining >= 2 * UNIT {
        remaining = (remaining / (2 * UNIT)).max(1) * UNIT;
    }
    let mut denominator = 1;
    while WHOLE / denominator > remaining {
        denominator *= 2;
    }
    let ticks = WHOLE / denominator;
    let dotted = ticks >= UNIT * 2 && ticks * 3 / 2 <= remaining;
    (
        denominator,
        dotted,
        if dotted { ticks * 3 / 2 } else { ticks },
    )
}

pub(super) fn automatic_tie(meter: Meter, note: &WrittenNote) -> bool {
    figure(meter, note.start, note.end, false, note.mark.ticks != 0).2 < note.end - note.start
}

impl Writer<'_> {
    fn triplet_rest(&mut self, ticks: i64) {
        if let Some(den) = triplet_figure(ticks) {
            let kind = if self.primary { "r" } else { "s" };
            write!(self.out, "{kind}{den} ").unwrap();
        }
    }

    fn rest(&mut self, tick: i64, end: i64) {
        if tick >= end {
            return;
        }
        if self.primary {
            self.span(tick, end, &[], &[], Phrase::default());
        } else {
            write!(self.out, "s1*{}/{} ", end - tick, WHOLE).unwrap();
        }
    }

    fn span(
        &mut self,
        mut tick: i64,
        end: i64,
        chord: &[&WrittenNote],
        next: &[&WrittenNote],
        phrase: Phrase,
    ) {
        let out = &mut self.out;
        let head = chord.first().copied();
        while tick < end {
            let split = head.is_some_and(|n| n.start == tick && n.mark.tie == Tie::Split);
            let (denominator, dotted, duration) = if let Some(den) = self.tuplet {
                (den, false, self.cut.unwrap_or(end) - tick)
            } else {
                figure(
                    self.meter,
                    tick - self.pickup + self.meter.ticks_per_bar(),
                    end - self.pickup + self.meter.ticks_per_bar(),
                    split,
                    chord.iter().any(|n| n.mark.ticks != 0),
                )
            };
            let last = tick + duration == end;
            if chord.is_empty() {
                out.push('r');
            }
            if chord.len() > 1 {
                out.push('<');
            }
            for n in chord {
                if self.interactive {
                    write!(
                        out,
                        "\\tweak output-attributes #'((id . \"n{}-{tick}\")) ",
                        n.id.0
                    )
                    .unwrap();
                }
                out.push_str(&name(n.pitch, n.flat));
                if chord.len() > 1 {
                    if tick == n.start {
                        out.push_str(n.mark.signs.finger());
                    }
                    if last && joins(n, next) {
                        out.push('~');
                    }
                    out.push(' ');
                }
            }
            if chord.len() > 1 {
                out.push('>');
            }
            write!(out, "{denominator}").unwrap();
            if dotted {
                out.push('.');
            }
            if let Some(n) = head {
                if n.start == tick {
                    write_marks(out, chord, phrase.lines);
                    if phrase.close {
                        out.push(')');
                    }
                    if phrase.open.is_some() {
                        out.push('(');
                    }
                } else if self.interactive
                    && tick % self.meter.ticks_per_bar() == 0
                    && tick == self.first
                    && n.mark.tie != Tie::Separate
                {
                    out.push_str("\\repeatTie");
                }
                if (!last && n.mark.tie != Tie::Separate)
                    || (last && chord.len() == 1 && joins(n, next))
                {
                    out.push('~');
                }
            }
            out.push(' ');
            tick += duration;
            if self.cut == Some(tick) {
                out.push_str("} ");
                self.tuplet = None;
                self.cut = None;
            }
        }
    }
}
