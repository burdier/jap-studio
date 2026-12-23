//! Capture a repeating attack profile. No note IDs or pitches enter the pool.
use super::{
    clip::MidiClip,
    model::Pattern,
    time::{Meter, PPQ, Tick},
};
use std::{borrow::Cow, sync::Arc};

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Grid {
    #[default]
    Auto,
    Eighth,
    Sixteenth,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Step {
    pub offset: i16,
    pub accent: i16,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Template {
    pub name: String,
    division: u8,
    slots: Vec<Option<Step>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Groove {
    pub template: Arc<Template>,
    pub amount: u8,
    pub timing: bool,
    pub velocity: bool,
    pub bypass: bool,
}

fn step_ticks(division: u8) -> i64 {
    4 * PPQ / i64::from(division)
}

fn cell(t: i64, step: i64) -> i64 {
    t / step + i64::from(t % step >= step / 2)
}

fn median(values: &mut [i64]) -> i64 {
    values.sort_unstable();
    (values[(values.len() - 1) / 2] + values[values.len() / 2]) / 2
}

impl Template {
    pub fn division(&self) -> u8 {
        self.division
    }
    pub fn slots(&self) -> &[Option<Step>] {
        &self.slots
    }

    /// Duration of the first subdivision as a percentage of a pair.
    /// Compare paired attacks so a late downbeat isn't counted as swing.
    pub fn swing(&self) -> Option<i64> {
        let mut delays: Vec<_> = self
            .slots
            .chunks_exact(2)
            .filter_map(|p| Some(i64::from(p[1]?.offset - p[0]?.offset)))
            .collect();
        let step = step_ticks(self.division);
        (!delays.is_empty()).then(|| ((step + median(&mut delays)) * 100 + step) / (2 * step))
    }

    pub fn capture(clip: &MidiClip, meter: Meter, grid: Grid, bars: u8) -> Option<Self> {
        let start = (clip.trim_start * PPQ as f64).round() as i64;
        let length = (clip.duration_beats().min(clip.cycle_beats()) * PPQ as f64).round() as i64;
        let mut source = Cow::Borrowed(&clip.pattern);
        let timing = source.import_timing();
        if timing.swing > 500 && !timing.performed {
            source.to_mut().swing_playback(0);
        }
        // Each distinct attack gets one vote, regardless of the chord size.
        let mut attacks = Vec::new();
        for group in source.notes().chunk_by(|a, b| a.start == b.start) {
            let t = group[0].start.0 - start;
            if !(0..length).contains(&t) {
                continue;
            }
            let mut total = 0i64;
            let mut count = 0i64;
            for n in group.iter().filter(|n| !clip.muted_notes.contains(&n.id)) {
                total += i64::from(n.velocity);
                count += 1;
            }
            if count > 0 {
                attacks.push((t, (total + count / 2) / count));
            }
        }
        let bar = timing.meter.unwrap_or(meter).ticks_per_bar();
        let period = (bar * i64::from(bars.clamp(1, 4))).min(length);
        Self::from_attacks(&clip.name, grid, period, attacks)
    }

    /// Attack positions are relative to the loop origin. Later cycles vote
    /// in the same cells as earlier cycles, regardless of the input format.
    pub fn from_attacks(
        name: &str,
        grid: Grid,
        period: i64,
        attacks: Vec<(i64, i64)>,
    ) -> Option<Self> {
        if period <= 0
            || attacks.is_empty()
            || attacks
                .iter()
                .any(|&(t, v)| t < 0 || !(1..=127).contains(&v))
        {
            return None;
        }
        // A swung eighth can land at 2/3 of a beat. Look for intervening
        // sixteenths before treating that late offbeat as a sixteenth.
        let division = match grid {
            Grid::Auto => {
                let subdivisions = attacks
                    .iter()
                    .filter(|(t, _)| {
                        let phase = t % PPQ;
                        (PPQ / 6..=PPQ / 3).contains(&phase)
                            || (PPQ * 7 / 10..PPQ * 7 / 8).contains(&phase)
                    })
                    .count();
                if subdivisions * 8 >= attacks.len() {
                    16
                } else {
                    8
                }
            }
            Grid::Eighth => 8,
            Grid::Sixteenth => 16,
        };
        let step = step_ticks(division);
        let count = (1 + (period - 1) / step).clamp(1, 512) as usize;
        let mut buckets = vec![(Vec::new(), Vec::new()); count];
        for (tick, vel) in attacks {
            let i = cell(tick, step);
            let bucket = &mut buckets[i as usize % count];
            bucket
                .0
                .push(tick % step - if tick % step >= step / 2 { step } else { 0 });
            bucket.1.push(vel);
        }
        let mut slots: Vec<_> = buckets
            .into_iter()
            .map(|(mut offsets, mut velocities)| {
                (!offsets.is_empty()).then(|| Step {
                    offset: median(&mut offsets) as i16,
                    accent: median(&mut velocities) as i16,
                })
            })
            .collect();
        let n = slots.iter().flatten().count() as i64;
        let center = (slots
            .iter()
            .flatten()
            .map(|s| i64::from(s.accent))
            .sum::<i64>()
            + n / 2)
            / n;
        for slot in slots.iter_mut().flatten() {
            slot.accent -= center as i16;
        }
        let name = name
            .chars()
            .filter(|c| !c.is_control())
            .take(80)
            .collect::<String>();
        Some(Self {
            name,
            division,
            slots,
        })
    }

    /// A bounded, versioned payload shared by the project and local pool.
    /// The final field is free text, including separators and Unicode.
    pub fn encode(&self) -> String {
        let slots = self
            .slots
            .iter()
            .map(|s| s.map_or_else(|| "-".into(), |s| format!("{},{}", s.offset, s.accent)))
            .collect::<Vec<_>>()
            .join(" ");
        format!("1|{}|{slots}|{}", self.division, self.name)
    }
    pub fn decode(text: &str) -> Option<Self> {
        if text.len() > 8192 {
            return None;
        }
        let mut parts = text.strip_prefix("1|")?.splitn(3, '|');
        let division = match parts.next()? {
            "8" => 8,
            "16" => 16,
            _ => return None,
        };
        let data = parts.next()?;
        let name = parts.next()?;
        if name.chars().count() > 80 || name.chars().any(char::is_control) {
            return None;
        }
        let mut slots = Vec::new();
        let half = step_ticks(division) / 2;
        for item in data.split(' ') {
            if slots.len() >= 512 {
                return None;
            }
            if item == "-" {
                slots.push(None);
                continue;
            }
            let (t, v) = item.split_once(',')?;
            let offset = t.parse::<i16>().ok()?;
            let accent = v.parse::<i16>().ok()?;
            if !(-half..half).contains(&i64::from(offset)) || !(-126..=126).contains(&accent) {
                return None;
            }
            slots.push(Some(Step { offset, accent }));
        }
        if !slots.iter().any(Option::is_some) {
            return None;
        }
        Some(Self {
            name: name.to_owned(),
            division,
            slots,
        })
    }
}

impl Groove {
    pub fn new(template: Arc<Template>) -> Self {
        Self {
            template,
            amount: 100,
            timing: true,
            velocity: true,
            bypass: false,
        }
    }
    pub fn active(&self) -> bool {
        !self.bypass && self.amount > 0 && (self.timing || self.velocity)
    }
    pub fn encode(&self) -> String {
        let flags =
            u8::from(self.timing) | (u8::from(self.velocity) << 1) | (u8::from(self.bypass) << 2);
        format!("{}|{flags}|{}", self.amount, self.template.encode())
    }
    pub fn decode(text: &str) -> Option<Self> {
        let mut parts = text.splitn(3, '|');
        let amount = parts.next()?.parse::<u8>().ok()?;
        let flags = parts.next()?.parse::<u8>().ok()?;
        if amount > 100 || flags > 7 {
            return None;
        }
        Some(Self {
            template: Arc::new(Template::decode(parts.next()?)?),
            amount,
            timing: flags & 1 != 0,
            velocity: flags & 2 != 0,
            bypass: flags & 4 != 0,
        })
    }

    pub fn velocity_at(&self, tick: i64, velocity: u8) -> u8 {
        if !self.active() || !self.velocity || tick < 0 {
            return velocity;
        }
        let step = step_ticks(self.template.division);
        let index = cell(tick, step) as usize % self.template.slots.len();
        self.template.slots[index].map_or(velocity, |s| {
            (i64::from(velocity) + self.blend(i64::from(s.accent))).clamp(1, 127) as u8
        })
    }

    fn blend(&self, delta: i64) -> i64 {
        (delta * i64::from(self.amount.min(100)) + delta.signum() * 50) / 100
    }

    fn apply(&self, pattern: &mut Pattern, origin: i64, end: i64) {
        let step = step_ticks(self.template.division);
        let mut next = [None::<(i64, i64)>; 128];
        // Work backwards so a delayed release cannot cut off a retrigger.
        // Move a whole cell by one delta to keep chords and flams intact.
        let window = &mut pattern.notes;
        let from = window.partition_point(|n| n.start.0 < origin);
        let to = window.partition_point(|n| n.start.0 < end);
        let slot = |tick: i64| cell(tick - origin, step);
        for group in window[from..to]
            .chunk_by_mut(|a, b| slot(a.start.0) == slot(b.start.0))
            .rev()
        {
            let index = slot(group[0].start.0);
            let entry = self.template.slots[index as usize % self.template.slots.len()];
            let anchor = index.saturating_mul(step).saturating_add(origin);
            let shift = if self.timing
                && let Some(s) = entry
            {
                let first = group[0].start.0;
                let last = group[group.len() - 1].start.0;
                let closest = group
                    .iter()
                    .min_by_key(|n| n.start.0.abs_diff(anchor))
                    .unwrap()
                    .start
                    .0;
                let lo = (anchor - step / 2).max(origin) - first;
                let hi = anchor.saturating_add(step / 2 - 1).min(end - 1) - last;
                self.blend(i64::from(s.offset) - (closest - anchor))
                    .clamp(lo, hi)
            } else {
                0
            };
            for note in group.iter_mut().rev() {
                let old = note.start.0;
                note.velocity = self.velocity_at(old - origin, note.velocity);
                let start = old + shift;
                let mut limit = end;
                let following = &mut next[note.pitch as usize];
                if let Some((old_next, new_next)) = *following
                    && old + note.duration.0 <= old_next
                {
                    limit = new_next;
                }
                *following = Some((old, start));
                note.start = Tick(start);
                let duration = (limit - start).max(1);
                if duration < note.duration.0 {
                    note.pitch_curve = note.pitch_curve.window(0, duration, note.duration.0);
                    note.duration = Tick(duration);
                }
            }
        }
    }
}

impl MidiClip {
    pub fn groove_active(&self) -> bool {
        self.groove.as_ref().is_some_and(Groove::active)
    }
    /// Use a copy, keeping the editor's pattern and undo history untouched.
    pub fn performance_source(&self) -> Cow<'_, Pattern> {
        let mut source = self.accented_source();
        if let Some(groove) = self.groove.as_ref().filter(|g| g.active()) {
            let start = (self.trim_start * PPQ as f64).round() as i64;
            let len = (self.duration_beats().min(self.cycle_beats()) * PPQ as f64).round() as i64;
            if len > 0 && start < source.length().0 {
                let p = source.to_mut();
                if groove.timing && p.import_timing().swing > 500 && !p.import_timing().performed {
                    p.swing_playback(0);
                }
                groove.apply(p, start, start.saturating_add(len).min(p.length().0));
            }
        }
        source
    }
}
