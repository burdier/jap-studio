//! A single immutable source contains all passes. Audio uses seconds, MIDI beats.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Takes {
    pub period: f64,
    pub length: f64,
    pub phase: f64,
}

impl Takes {
    pub fn new(period: f64, length: f64, phase: f64) -> Option<Self> {
        let t = Self {
            period,
            length,
            phase,
        };
        (period.is_finite()
            && period > 0.
            && length.is_finite()
            && length > 0.
            && (0.0..period).contains(&phase)
            && t.count() >= 2
            && t.count() <= 1_000_000)
            .then_some(t)
    }
    pub fn count(self) -> usize {
        (((self.phase + self.length) / self.period) - 1e-9).ceil() as usize
    }
    pub fn index(self, trim: f64) -> usize {
        (((self.phase + trim) / self.period) + 1e-9).floor() as usize
    }
    pub fn start(self, index: usize) -> f64 {
        self.period * index as f64 - self.phase
    }
    pub fn last_complete(self) -> Option<usize> {
        let n = (((self.phase + self.length) / self.period) + 1e-9).floor() as usize;
        n.checked_sub(1).filter(|&i| self.start(i) >= 0.)
    }
    /// Intersect the requested window with recorded material in the target pass.
    /// Values are relative to the visible fragment, except the source trim offset.
    pub fn window(self, trim: f64, from: f64, to: f64, index: usize) -> Option<(f64, f64, f64)> {
        let current = self.index(trim);
        if index >= self.count() || current >= self.count() || current == index {
            return None;
        }
        let phase = trim - self.start(current);
        let src = self.start(index) + phase;
        let a = from.max(-src).max(0.);
        let b = to.min(self.length - src).min(self.period - phase);
        (b - a > self.period * 1e-9).then_some((a, b, (src + a).max(0.)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn takes_partial_ends_and_mid_loop_recording() {
        let t = Takes::new(4., 10., 1.).unwrap();
        assert_eq!(t.count(), 3);
        assert_eq!(t.last_complete(), Some(1));
        assert_eq!(t.window(3., 0., 4., 0), Some((1., 4., 0.)));
        assert_eq!(t.window(3., 0., 4., 2), Some((0., 3., 7.)));
        assert_eq!(t.window(5., 0., 2., 2), Some((0., 1., 9.)));
        assert_eq!(t.window(6., 0., 1., 2), None);
        assert_eq!(Takes::new(0.1, 0.3, 0.).unwrap().count(), 3);
        assert!(Takes::new(0., 1., 0.).is_none());
    }
}
