//! Flujo 14 performance layer for pitched clips. Source notes remain immutable.
mod fields;
use super::{
    clip::MidiClip,
    motion::{Amount, Field},
    time::{Meter, PPQ},
};
use std::{cell::RefCell, rc::Rc};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Flujo {
    pub enabled: bool,
    pub parts: [Amount; 4],
    pub mix: u8,
    /// 0 = reverse, 50 = level, 100 = follow the model.
    pub direction: u8,
    pub freedom: u8,
    pub take: u8,
    pub meter: Meter,
}
impl Default for Flujo {
    fn default() -> Self {
        Self {
            enabled: false,
            parts: [Amount::new(100); 4],
            mix: 100,
            direction: 100,
            freedom: 0,
            take: 0,
            meter: Meter::default(),
        }
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Control {
    Part(Field),
    Mix,
    Direction,
    Freedom,
}
impl Flujo {
    pub fn value(self, param: Control) -> u8 {
        match param {
            Control::Part(f) => self.parts[f as usize].percent(),
            Control::Mix => self.mix,
            Control::Direction => self.direction,
            Control::Freedom => self.freedom,
        }
    }
    pub fn set(&mut self, param: Control, pct: u8) {
        let pct = pct.min(100);
        match param {
            Control::Part(f) => self.parts[f as usize] = Amount::new(pct),
            Control::Mix => self.mix = pct,
            Control::Direction => self.direction = pct,
            Control::Freedom => self.freedom = pct,
        }
    }
    pub(crate) fn settings(self) -> [(&'static str, i64); 10] {
        let [g, b, l, c] = self.parts.map(Amount::encoded);
        [
            ("flow_on", self.enabled as i64),
            ("flow_phrase", g),
            ("flow_balance", b),
            ("flow_local", l),
            ("flow_chord", c),
            ("flow_mix", self.mix as i64),
            ("flow_direction", self.direction as i64),
            ("flow_freedom", self.freedom as i64),
            ("flow_take", self.take as i64),
            (
                "flow_meter",
                self.meter.numerator() as i64 * 32 + self.meter.denominator() as i64,
            ),
        ]
    }
    pub(crate) fn decode(values: [i64; 10]) -> Result<Self, String> {
        let [on, g, b, l, c, mix, dir, freedom, take, meter] = values;
        if !matches!(on, 0 | 1)
            || ![mix, dir, freedom].iter().all(|v| (0..=100).contains(v))
            || !(0..=255).contains(&take)
            || !(33..=1040).contains(&meter)
        {
            return Err("Invalid Flujo settings".into());
        }
        Ok(Self {
            enabled: on == 1,
            parts: [
                Amount::decode(g)?,
                Amount::decode(b)?,
                Amount::decode(l)?,
                Amount::decode(c)?,
            ],
            mix: mix as u8,
            direction: dir as u8,
            freedom: freedom as u8,
            take: take as u8,
            meter: Meter::new((meter / 32) as u8, (meter % 32) as u8)
                .map_err(|_| "Invalid Flujo meter")?,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Input {
    tick: i64,
    duration: i64,
    pitch: u8,
    muted: bool,
}
#[derive(Clone, Copy, Default)]
struct Prediction {
    parts: [f64; 4],
    margin: u8,
    role: usize,
}
#[derive(Default)]
struct Cache {
    input: Vec<Input>,
    meters: Vec<(i64, Meter)>,
    rows: Rc<[Prediction]>,
}
thread_local! {static LAST:RefCell<Cache>=RefCell::new(Cache::default());}

#[derive(Debug, Clone, Copy)]
pub struct Reading {
    pub center: u8,
    pub velocity: u8,
    pub margin: u8,
}

fn velocity(v: f64) -> u8 {
    v.round().clamp(1., 127.) as u8
}
impl Prediction {
    fn perform(&self, flow: Flujo, start: i64, dry: u8) -> Reading {
        if self.margin == 0 {
            return Reading {
                center: dry,
                velocity: dry,
                margin: 0,
            };
        }
        let shape = self
            .parts
            .iter()
            .zip(flow.parts)
            .filter(|(_, a)| a.active())
            .map(|(v, a)| v * a.percent() as f64 / 100.)
            .sum::<f64>();
        let drive = (flow.direction as f64 - 50.) / 50.;
        let mix = flow.mix as f64 / 100.;
        let center = dry as f64 * (1. - mix) + (64. + drive * shape) * mix;
        let margin = self.margin as f64 * mix;
        // Continuous, repeatable movement shared by simultaneous attacks.
        // A new take changes the phase, never note position or duration.
        let beat = start as f64 / PPQ as f64;
        let phase = flow.take as f64 * 2.399963229728653;
        let gesture =
            0.65 * (1.83 * beat + phase + 0.68).sin() + 0.35 * (4.47 * beat - 1.31 * phase).sin();
        Reading {
            center: velocity(center),
            margin: margin.round() as u8,
            velocity: velocity(center + gesture * margin * flow.freedom as f64 / 100.),
        }
    }
}
impl MidiClip {
    fn predictions(&self) -> Rc<[Prediction]> {
        let inputs = || {
            self.notes().iter().map(|n| Input {
                tick: n.start.0,
                duration: n.duration.0,
                pitch: n.pitch,
                muted: self.muted_notes.contains(&n.id),
            })
        };
        let fallback = [(
            0,
            self.pattern
                .import_timing()
                .meter
                .unwrap_or(self.motion.flujo.meter),
        )];
        let meters = if self.pattern.meter_changes.is_empty() {
            &fallback[..]
        } else {
            self.pattern.meter_changes.as_slice()
        };
        LAST.with_borrow_mut(|cache| {
            if cache.meters != meters
                || cache.input.len() != self.notes().len()
                || !inputs().eq(cache.input.iter().copied())
            {
                cache.input = inputs().collect();
                cache.meters = meters.to_vec();
                cache.rows = fields::analyze(&cache.input, meters).into();
            }
            cache.rows.clone()
        })
    }
    /// Single projection shared by the roll, audition, playback, bounce and SMF export.
    pub fn visit_flujo(
        &self,
        range: std::ops::Range<usize>,
        mut visit: impl FnMut(usize, Reading),
    ) {
        if !self.motion.flujo.enabled || self.drum_target.is_some() || range.is_empty() {
            return;
        }
        let rows = self.predictions();
        for i in range.take_while(|i| *i < rows.len()) {
            let note = &self.notes()[i];
            visit(
                i,
                rows[i].perform(self.motion.flujo, note.start.0, note.velocity),
            );
        }
    }
}
