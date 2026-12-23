//! Live MPE channel ownership only lasts until key-up. Attach expression to
//! the captured note's index before sorting so that unisons remain independent.
use super::*;
use crate::musical::{
    model::NoteId,
    note_expression::NoteProperty,
    pitch_curve::{MAX_PITCH_POINTS, PITCH_RANGE_CENTS, PitchCurve, PitchPoint, pitch_fraction},
};

#[derive(Debug, Clone, Copy)]
struct State {
    pressure: u8,
    slide: u8,
    cents: i16,
    rpn: [u8; 2],
    range: Option<f32>,
}
impl Default for State {
    fn default() -> Self {
        Self {
            pressure: 0,
            slide: 64,
            cents: 0,
            rpn: [127, 127],
            range: None,
        }
    }
}
#[derive(Debug)]
struct Held {
    start: Tick,
    velocity: u8,
    pressure: u8,
    slide: u8,
    bends: Vec<(i64, i16)>,
}
#[derive(Debug, Default)]
pub(super) struct Members {
    state: [State; 16],
    active: HashMap<(u8, u8), Held>,
    finished: HashMap<usize, (u8, u8, PitchCurve)>,
}
impl Members {
    pub(super) fn active_count(&self) -> usize {
        self.active.len()
    }
    pub(super) fn apply(&self, index: usize, pattern: &mut Pattern, id: NoteId) {
        if let Some((pressure, slide, curve)) = self.finished.get(&index) {
            let _ = pattern.set_note_property(id, NoteProperty::Pressure, i16::from(*pressure));
            let _ = pattern.set_note_property(id, NoteProperty::Slide, i16::from(*slide));
            let _ = pattern.set_pitch_curve(id, curve.clone());
        }
    }
}
impl Held {
    fn bend(&mut self, tick: Tick, cents: i16) {
        let at = (tick.0 - self.start.0).max(0);
        if let Some(last) = self.bends.last_mut() {
            if last.0 == at {
                last.1 = cents;
                return;
            }
            if last.1 == cents {
                return;
            }
        } else {
            if cents == 0 {
                return;
            }
            if at > 0 {
                self.bends.push((0, 0));
            }
        }
        self.bends.push((at, cents));
        // Bound continuous controller streams while keeping attacks and turns.
        if self.bends.len() > 2 * MAX_PITCH_POINTS {
            let mut index = 0;
            self.bends.retain(|_| {
                index += 1;
                index % 2 == 1
            });
        }
    }
    fn curve(self, duration: Tick) -> PitchCurve {
        if self.bends.is_empty() {
            return PitchCurve::default();
        }
        let mut points: Vec<PitchPoint> = Vec::new();
        for (tick, cents) in self.bends {
            let at = pitch_fraction(tick, duration.0);
            if let Some(last) = points.last_mut().filter(|p| p.at == at) {
                last.cents = cents;
            } else {
                points.push(PitchPoint { at, cents });
            }
        }
        // Drop the smallest interpolation errors first. Reserve the endpoint
        // that PitchCurve inserts for a constant final value.
        while points.len() > MAX_PITCH_POINTS - 1 {
            let i = points
                .windows(3)
                .enumerate()
                .min_by_key(|(_, w)| {
                    let t = f32::from(w[1].at - w[0].at) / f32::from(w[2].at - w[0].at);
                    (f32::from(w[1].cents - w[0].cents) - t * f32::from(w[2].cents - w[0].cents))
                        .abs()
                        .to_bits()
                })
                .unwrap()
                .0;
            points.remove(i + 1);
        }
        PitchCurve::new(points).unwrap_or_default()
    }
}

impl MidiCapture {
    fn close_member(&mut self, key: (u8, u8), end: Tick) {
        let Some(held) = self.members.active.remove(&key) else {
            return;
        };
        let duration = Tick((end.0 - held.start.0).max(MIN_DURATION_TICKS));
        let note = CapturedNote {
            start: held.start,
            duration,
            pitch: key.1,
            velocity: held.velocity,
            release_velocity: 64,
        };
        self.members.finished.insert(
            self.notes.len(),
            (held.pressure, held.slide, held.curve(duration)),
        );
        self.notes.push(note);
    }
    pub(super) fn flush_members(&mut self, end: Tick) {
        let mut keys: Vec<_> = self.members.active.keys().copied().collect();
        keys.sort_unstable();
        for key in keys {
            self.close_member(key, end);
        }
        self.members.state.fill(State::default());
    }
    /// The clip model stores pitch ramps, plus one Slide and Pressure value
    /// per note. Retain the strongest gesture on each of those two axes.
    pub fn record_member(
        &mut self,
        [status, a, b]: [u8; 3],
        default_range: f32,
        now_ns: u64,
        bpm: f64,
    ) {
        if a > 127 || b > 127 {
            return;
        }
        let ch = status & 15;
        let kind = status & 0xf0;
        if !self.recording
            && self.active.is_empty()
            && self.members.active.is_empty()
            && self
                .last_event_ns
                .is_some_and(|last| now_ns.saturating_sub(last) > RETROSPECTIVE_GAP_NS)
        {
            self.clear();
        }
        let origin = *self.origin_ns.get_or_insert(now_ns);
        let capture_bpm = *self.capture_bpm.get_or_insert(bpm);
        let tick = ns_to_tick(now_ns.saturating_sub(origin), capture_bpm);
        let manager_pressure = if ch == 0 {
            0
        } else {
            self.members.state[0].pressure
        };
        let state = &mut self.members.state[ch as usize];
        match (kind, a) {
            (0x90, _) if b > 0 => {
                let mut note = Held {
                    start: tick,
                    velocity: b,
                    pressure: state.pressure.saturating_add(manager_pressure).min(127),
                    slide: state.slide,
                    bends: vec![],
                };
                note.bend(tick, state.cents);
                self.close_member((ch, a), tick);
                self.members.active.insert((ch, a), note);
            }
            (0x80 | 0x90, _) => self.close_member((ch, a), tick),
            (0xb0, 101) => state.rpn[0] = b,
            (0xb0, 100) => state.rpn[1] = b,
            (0xb0, 6) if state.rpn == [0, 0] => state.range = Some(f32::from(b.min(96))),
            (0xb0, 38) if state.rpn == [0, 0] => {
                state.range = Some(
                    (state.range.unwrap_or(default_range).floor() + f32::from(b.min(99)) * 0.01)
                        .min(96.),
                )
            }
            (0xe0, _) | (0xb0, 74 | 121) | (0xd0, _) | (0xa0, _) => {
                match kind {
                    0xe0 => {
                        let bend = (i32::from(b) * 128 + i32::from(a) - 8192) as f32 / 8192.;
                        state.cents = ((bend * 100. * state.range.unwrap_or(default_range)).round()
                            as i16)
                            .clamp(-PITCH_RANGE_CENTS, PITCH_RANGE_CENTS);
                    }
                    0xb0 if a == 74 => state.slide = b,
                    0xb0 => *state = State::default(),
                    0xd0 => state.pressure = a,
                    _ => {}
                }
                for (&(channel, key), note) in &mut self.members.active {
                    if channel != ch && !(kind == 0xd0 && ch == 0) {
                        continue;
                    }
                    match kind {
                        0xd0 => {
                            note.pressure = note
                                .pressure
                                .max(a.saturating_add(manager_pressure).min(127))
                        }
                        0xa0 if key == a => {
                            note.pressure = note
                                .pressure
                                .max(b.saturating_add(manager_pressure).min(127))
                        }
                        0xb0 if a == 74 => {
                            if b.abs_diff(64) > note.slide.abs_diff(64) {
                                note.slide = b;
                            }
                        }
                        0xe0 | 0xb0 => note.bend(tick, state.cents),
                        _ => {}
                    }
                }
            }
            _ => return,
        }
        self.last_event_ns = Some(now_ns);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn independent_unisons_survive_sorting_retriggers_and_channel_reuse() {
        let mut c = MidiCapture::new();
        c.start_recording();
        for (time, m) in [
            (0, [0xb1, 74, 105]),
            (0, [0x91, 60, 98]),
            (0, [0x92, 60, 77]),
            (1, [0xd1, 101, 0]),
            (2, [0xd1, 0, 0]),
            (3, [0xe2, 0, 96]),
            (4, [0xa2, 60, 22]),
            (5, [0x82, 60, 0]),
            (6, [0xe2, 0, 64]),
            (7, [0x92, 60, 99]),
            (8, [0x81, 60, 0]),
        ] {
            c.record_member(m, 48., time * 100_000_000, 120.);
        }
        assert_eq!(c.note_count(), 3);
        assert_eq!(c.control_count(), 0);
        let clip = c
            .to_clip("MPE", 0, 0., InstrumentId(1), 1_000_000_000, 120.)
            .unwrap();
        let find = |velocity| {
            clip.notes()
                .iter()
                .find(|n| n.velocity == velocity)
                .unwrap()
        };
        let a = find(98);
        let b = find(77);
        let d = find(99);
        assert!(a.duration > b.duration);
        assert_eq!((a.expression.pressure, a.expression.slide), (101, 105));
        assert!(a.pitch_curve.points().is_empty());
        assert_eq!((b.expression.pressure, b.expression.slide), (22, 64));
        assert_eq!(b.pitch_curve.cents_at(u16::MAX), 2400);
        assert_eq!(d.expression.pressure, 0);
        assert!(d.pitch_curve.points().is_empty());
        c.clear();
        assert!(!c.has_events());
    }
    #[test]
    fn rpn_and_dense_bends_remain_bounded_in_retrospective_capture() {
        let mut c = MidiCapture::new();
        for msg in [
            [0xb3, 101, 0],
            [0xb3, 100, 0],
            [0xb3, 6, 12],
            [0x93, 72, 88],
        ] {
            c.record_member(msg, 48., 0, 120.);
        }
        for i in 1..=400 {
            c.record_member(
                [0xe3, (i % 128) as u8, 64 + (i % 32) as u8],
                48.,
                i * 1_000_000,
                120.,
            );
        }
        c.record_member([0xe3, 0, 96], 48., 450_000_000, 120.);
        let clip = c
            .to_clip("MPE", 0, 0., InstrumentId(1), 500_000_000, 120.)
            .unwrap();
        let curve = &clip.notes()[0].pitch_curve;
        assert!(curve.points().len() <= MAX_PITCH_POINTS);
        assert_eq!(curve.cents_at(u16::MAX), 600);
    }
}
