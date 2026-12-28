//! Conservative digital fault indicators. Separate left and right histories,
//! linked mute. Windows follow the sample rate, not the host buffer size.
use super::Fault;

#[derive(Default)]
struct Lane {
    last: f32,
    slope: f32,
    rise_start: f32,
    accelerating: u32,
    pinned: u32,
    power: f32,
    crossings: u32,
    last_quiet: bool,
    previous_power: f32,
    reference_power: f32,
    dense_jump: u8,
    oscillation: u8,
    noisy: u8,
    hot: u8,
    sum: f32,
    previous_dc: f32,
}

pub(in crate::audio) struct Detector {
    lanes: [Lane; 2],
    fast: u32,
    slow: u32,
    span: u32,
    dc_span: u32,
}

impl Detector {
    pub fn new(rate: u32) -> Self {
        let rate = rate.clamp(8000, 768000);
        Self {
            lanes: Default::default(),
            fast: 0,
            slow: 0,
            span: (rate * 128 + 24000) / 48000,
            dc_span: rate / 20,
        }
    }

    #[inline]
    pub fn inspect(&mut self, frames: &[[f32; 2]]) -> Option<Fault> {
        for frame in frames {
            self.fast += 1;
            self.slow += 1;
            for (lane, &sample) in self.lanes.iter_mut().zip(frame) {
                if !sample.is_finite() {
                    return Some(Fault::Invalid);
                }
                let amplitude = sample.abs();
                if amplitude >= 8. {
                    return Some(Fault::Peak);
                }
                // Catch accelerating feedback before a soft ceiling hides it.
                // A normal rising half-sine slows down as it reaches its peak.
                let previous = lane.last.abs();
                let slope = amplitude - previous;
                if slope > lane.slope.max(0.) && previous >= 1e-6 {
                    if lane.accelerating == 0 {
                        lane.rise_start = previous;
                    }
                    lane.accelerating += 1;
                    if amplitude >= 1.
                        && lane.accelerating >= self.span / 3
                        && amplitude >= 4. * lane.rise_start
                    {
                        return Some(Fault::Growth);
                    }
                } else {
                    lane.accelerating = 0;
                }
                lane.slope = slope;
                lane.pinned = if amplitude >= 0.999 {
                    lane.pinned + 1
                } else {
                    0
                };
                if lane.pinned >= 4 * self.span {
                    return Some(Fault::Rails);
                }
                lane.crossings +=
                    u32::from(sample.is_sign_negative() != lane.last.is_sign_negative());
                lane.last = sample;
                lane.power += sample * sample;
                lane.sum += sample;
            }
            if self.fast >= self.span {
                self.fast = 0;
                for lane in &mut self.lanes {
                    if let Some(fault) = lane.end_window(self.span) {
                        return Some(fault);
                    }
                }
            }
            if self.slow >= self.dc_span {
                self.slow = 0;
                for lane in &mut self.lanes {
                    let dc = lane.sum / self.dc_span as f32;
                    if dc.abs() > 0.35
                        && lane.previous_dc.abs() > 0.35
                        && dc.signum() == lane.previous_dc.signum()
                    {
                        return Some(Fault::Offset);
                    }
                    lane.previous_dc = dc;
                    lane.sum = 0.;
                }
            }
        }
        None
    }
}

impl Lane {
    fn end_window(&mut self, n: u32) -> Option<Fault> {
        let power = self.power / n as f32;
        let crossings = self.crossings;
        self.power = 0.;
        self.crossings = 0;
        // Persistently near-square or heavily overloaded even when individual
        // samples dip below the rail. Isolated peaks remain untouched.
        self.hot = if power >= 0.94 * 0.94 {
            self.hot.saturating_add(1)
        } else {
            0
        };
        if self.hot >= 4 {
            return Some(Fault::Energy);
        }
        // Heuristic for a sudden, sustained broadband burst from quiet. Require
        // a high sign-change density, excluding ordinary loud tonal material.
        let dense = power >= 0.5 * 0.5 && crossings * 100 >= n * 35;
        self.noisy = if dense && (self.last_quiet || self.noisy > 0) {
            self.noisy.saturating_add(1)
        } else {
            0
        };
        // Remember one transition window: a burst need not begin exactly on
        // a window edge. Also handle a burst on the first callback or over music.
        let before = self.previous_power.min(self.reference_power);
        self.dense_jump =
            if dense && (self.dense_jump > 0 || (before <= 0.2 * 0.2 && power >= 16. * before)) {
                self.dense_jump.saturating_add(1)
            } else {
                0
            };
        // Persistent HF oscillation may rise slowly and never cross a rail.
        self.oscillation = if power >= 0.6 * 0.6 && crossings * 100 >= n * 55 {
            self.oscillation.saturating_add(1)
        } else {
            0
        };
        self.reference_power = self.previous_power;
        self.previous_power = power;
        self.last_quiet = power < 0.03 * 0.03;
        if self.noisy >= 3 || self.dense_jump >= 4 || self.oscillation >= 15 {
            return Some(Fault::Noise);
        }
        None
    }
}
