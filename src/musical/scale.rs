//! Membership of a MIDI pitch in a scale, independent of the UI.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PitchScale {
    pub root: u8,
    pub intervals: u16,
}

impl PitchScale {
    pub const C_NATURAL_MINOR: Self = Self {
        root: 0,
        intervals: (1 << 0) | (1 << 2) | (1 << 3) | (1 << 5) | (1 << 7) | (1 << 8) | (1 << 10),
    };

    pub fn contains(self, pitch: u8) -> bool {
        let interval = (pitch % 12 + 12 - self.root % 12) % 12;
        self.intervals & (1 << interval) != 0
    }

    /// Snaps `pitch` (`0..=127`) to the nearest pitch in this scale, preferring lower on ties.
    pub fn snap(self, pitch: u8) -> u8 {
        let pitch = pitch.min(127);
        if self.intervals == 0 || self.contains(pitch) {
            return pitch;
        }
        for distance in 1..=11u8 {
            if let Some(lower) = pitch.checked_sub(distance)
                && self.contains(lower)
            {
                return lower;
            }
            if let Some(upper) = pitch.checked_add(distance)
                && upper <= 127
                && self.contains(upper)
            {
                return upper;
            }
        }
        pitch
    }

    /// Steps `pitch` by `steps` scale degrees (or chromatic semitones + snap for `|steps| >= 12`).
    pub fn step_in_scale(self, pitch: u8, steps: i32) -> u8 {
        let pitch = pitch.min(127);
        if self.intervals == 0 {
            return (i32::from(pitch) + steps).clamp(0, 127) as u8;
        }
        if steps == 0 {
            return self.snap(pitch);
        }
        if steps.abs() >= 12 {
            return self.snap((i32::from(pitch) + steps).clamp(0, 127) as u8);
        }
        let dir = steps.signum();
        let mut remaining = steps.abs();
        let mut cur = i32::from(pitch);
        while remaining > 0 {
            let next = cur + dir;
            if !(0..=127).contains(&next) {
                break;
            }
            cur = next;
            if self.contains(cur as u8) {
                remaining -= 1;
            }
        }
        self.snap(cur as u8)
    }
}

#[cfg(test)]
mod tests {
    use super::PitchScale;

    #[test]
    fn snap_chooses_nearest_and_prefers_lower_on_tie() {
        let c_minor = PitchScale::C_NATURAL_MINOR;
        // C4 (60) and Eb4 (63) are in scale; C#4 (61) is 1 from C4, 2 from Eb4 -> 60.
        assert_eq!(c_minor.snap(60), 60);
        assert_eq!(c_minor.snap(61), 60);
        // E4 (64) is 1 from Eb4 (63) and 1 from F4 (65) -> tie prefers lower (63).
        assert_eq!(c_minor.snap(64), 63);
        // F#4 (66) is 1 from F4 (65) and 1 from G4 (67) -> 65.
        assert_eq!(c_minor.snap(66), 65);
        // B4 (71) is 1 from Bb4 (70) and 1 from C5 (72) -> 70.
        assert_eq!(c_minor.snap(71), 70);
    }

    #[test]
    fn step_in_scale_walks_scale_degrees_without_sticking() {
        let c_minor = PitchScale::C_NATURAL_MINOR;
        assert_eq!(c_minor.step_in_scale(60, 1), 62); // C -> D
        assert_eq!(c_minor.step_in_scale(62, 1), 63); // D -> Eb
        assert_eq!(c_minor.step_in_scale(63, -1), 62); // Eb -> D
        assert_eq!(c_minor.step_in_scale(60, 12), 72); // +1 octave
    }
}
