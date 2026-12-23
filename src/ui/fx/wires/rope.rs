//! One flexible cord under gravity, independent of the audio clock.
use super::gesture::{Pair, XY};
use std::time::Instant;

pub(in crate::ui) const N: usize = 20;
pub(in crate::ui) type Shape = [XY; N + 1];
const DT: f32 = 1. / 120.;
const GRAVITY: f32 = 2400.; // logical pixels per second squared
pub(in crate::ui) struct Rope {
    pub points: Shape,
    previous: Shape,
    clock: Instant,
    changed: Instant,
    remainder: f32,
    pub landing: Option<(Pair, Instant)>,
}
pub(in crate::ui) fn lerp(a: XY, b: XY, t: f32) -> XY {
    (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)
}
impl Rope {
    pub(in crate::ui) fn new(a: XY, b: XY, now: Instant) -> Self {
        let points = std::array::from_fn(|i| {
            let t = i as f32 / N as f32;
            let (x, y) = lerp(a, b, t);
            (x, y + 12. * t * (1. - t))
        });
        Self {
            points,
            previous: points,
            clock: now,
            changed: now,
            remainder: 0.,
            landing: None,
        }
    }
    pub(in crate::ui) fn move_ends(&mut self, a: XY, b: XY, now: Instant) -> bool {
        let (from, to) = (self.points[0], self.points[N]);
        if from != a || to != b {
            self.changed = now;
        }
        let elapsed = now
            .saturating_duration_since(self.clock)
            .as_secs_f32()
            .min(0.075);
        self.clock = now;
        self.remainder += elapsed;
        let steps = (self.remainder / DT) as usize;
        self.remainder -= steps as f32 * DT;
        for i in 1..=steps {
            let t = i as f32 / steps as f32;
            self.step(lerp(from, a, t), lerp(to, b, t));
        }
        self.points[0] = a;
        self.points[N] = b;
        now.duration_since(self.changed).as_secs_f32() < 1.1
    }
    fn step(&mut self, a: XY, b: XY) {
        self.points[0] = a;
        self.points[N] = b;
        // Feed out more cable when stretched. Keep slack when the plugs come close.
        let span = (b.0 - a.0).hypot(b.1 - a.1);
        let rest = (span + 26.).max(130.) / N as f32;
        for i in 1..N {
            let p = self.points[i];
            let (x, y) = lerp(p, self.previous[i], -0.965);
            self.previous[i] = p;
            self.points[i] = (x, y + GRAVITY * DT * DT);
        }
        // Alternate sweep direction to avoid pulling the centre toward one plug.
        for pass in 0..14 {
            for k in 0..N {
                let i = if pass % 2 == 0 { k } else { N - 1 - k };
                let (p, q) = (self.points[i], self.points[i + 1]);
                let d = (q.0 - p.0).hypot(q.1 - p.1);
                if d <= rest {
                    continue;
                }
                let correction = (1. - rest / d) * if i == 0 || i + 1 == N { 1. } else { 0.5 };
                if i != 0 {
                    self.points[i] = lerp(p, q, correction);
                }
                if i + 1 != N {
                    self.points[i + 1] = lerp(q, p, correction);
                }
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    #[test]
    fn slack_falls_and_both_plugs_stay_pinned_at_different_refresh_rates() {
        let start = Instant::now();
        let a = (0., 0.);
        let b = (180., 0.);
        let run = |fps: u32| {
            let mut cord = Rope::new(a, b, start);
            for frame in 1..=fps {
                cord.move_ends(
                    a,
                    b,
                    start + Duration::from_secs_f64(frame as f64 / fps as f64),
                );
            }
            assert_eq!(cord.points[0], a);
            assert_eq!(cord.points[N], b);
            assert!(cord.points[N / 2].1 > 25.);
            assert!(!cord.move_ends(a, b, start + Duration::from_secs(2)));
            cord.points[N / 2].1
        };
        assert!((run(30) - run(144)).abs() < 1.);
    }
}
