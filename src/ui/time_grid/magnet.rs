//! Grid magnet: measures in pixels the distance from an edge to its target line.
//! Stateless and GPUI-free; the controller decides whether to use the captured target.
use super::TimeGrid;

/// Radius in pixels where the target line starts announcing itself.
const APPROACH_PX: f64 = 28.0;
/// Radius in pixels where the edge snaps to the line.
const CAPTURE_PX: f64 = 7.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::ui) struct MagnetHit {
    /// Beat of the target line.
    pub target: f64,
    /// 0 upon entering the approach radius, 1 once captured.
    pub proximity: f32,
    pub captured: bool,
}

impl TimeGrid {
    /// Nearest line to `beat` on a grid of `step` beats.
    pub fn magnet(self, beat: f64, step: f64) -> Option<MagnetHit> {
        self.magnet_to(beat, self.snap(beat, step).max(0.0), step)
    }

    /// Target already computed by the gesture's snap (e.g., relative note snap).
    /// Radii shrink with zoom so dense grids don't capture everywhere.
    pub fn magnet_to(self, beat: f64, target: f64, step: f64) -> Option<MagnetHit> {
        if !(step > 0.0) || !beat.is_finite() || !target.is_finite() || self.pixels_per_beat <= 0.0
        {
            return None;
        }
        let step_px = step * self.pixels_per_beat;
        let approach = APPROACH_PX.min(step_px * 0.5);
        let capture = CAPTURE_PX.min(step_px * 0.3);
        let distance = (beat - target).abs() * self.pixels_per_beat;
        if distance > approach {
            return None;
        }
        let proximity = if approach > capture {
            1.0 - ((distance - capture).max(0.0) / (approach - capture))
        } else {
            1.0
        };
        Some(MagnetHit {
            target,
            proximity: proximity.clamp(0.0, 1.0) as f32,
            captured: distance <= capture,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn announces_before_capturing_and_ignores_far_positions() {
        let grid = TimeGrid {
            first_beat: 0.0,
            pixels_per_beat: 100.0,
        };
        let near = grid.magnet(1.05, 1.0).expect("5 px from the line");
        assert!(near.captured && near.target == 1.0);
        let approaching = grid.magnet(1.2, 1.0).expect("20 px from the line");
        assert!(!approaching.captured && approaching.proximity > 0.0);
        assert!(grid.magnet(1.45, 1.0).is_none());
    }
}
