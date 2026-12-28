//! Classic's playback window sits inside the outer flags. All ranges here
//! use source percentages and an exclusive end, before frame rounding or Snap.
use super::{
    CLASSIC_LENGTH, CLASSIC_START, END, LOOP_END, LOOP_START, START, SamplerParams, chop::Page,
};

impl SamplerParams {
    pub fn play_window(&self) -> (f32, f32) {
        let (left, right) = (self.get(START), self.get(END));
        if !self.chop.is_some_and(|c| c.page == Page::Classic) {
            return (left, right);
        }
        // Both distances use the entire flagged region. Moving Start does
        // not shorten the selected passage until it reaches the right flag.
        let offset = self.get(CLASSIC_START).min(99.9);
        let stop = offset + self.get(CLASSIC_LENGTH).max(0.1);
        let at = |pct: f32| left + (right - left) * (pct / 100.);
        (at(offset), if stop >= 100. { right } else { at(stop) })
    }

    /// A temporarily excluded loop stays editable when the flags are restored.
    /// Avoid collapsing a disjoint loop onto one sample at the nearest edge.
    pub fn loop_window(&self) -> (f32, f32) {
        let (start, end) = self.play_window();
        let a = self.get(LOOP_START).max(start);
        let b = self.get(LOOP_END).min(end);
        if a < b { (a, b) } else { (start, end) }
    }

    pub fn loop_length(&self) -> f32 {
        let (start, end) = self.play_window();
        let (a, b) = self.loop_window();
        if end <= start {
            return 0.;
        }
        (100. * ((b - a) / (end - start))).clamp(0., 100.)
    }

    /// Anchor a percentage loop to the playback tail, leaving the attack free.
    /// The same two absolute markers remain available for independent edits.
    pub fn set_loop_length(&mut self, percent: f32) {
        if !percent.is_finite() || !self.chop.is_some_and(|c| c.page == Page::Classic) {
            return;
        }
        let (start, end) = self.play_window();
        let width = (end - start) * (percent.clamp(0.1, 100.) / 100.);
        let (a, b) = if self.reverse {
            (start, (start + width).min(end))
        } else {
            ((end - width).max(start), end)
        };
        // Expand the old interval before setting the left handle. Otherwise
        // the previous loop end can pin a new loop to the wrong location.
        self.set(LOOP_END, self.get(END));
        self.set(LOOP_START, a);
        self.set(LOOP_END, b);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relative_start_and_length_follow_outer_flags_only_in_classic() {
        let mut p = SamplerParams::chop_instrument();
        p.set(START, 10.);
        p.set(END, 90.);
        p.set(CLASSIC_START, 25.);
        p.set(CLASSIC_LENGTH, 50.);
        assert_eq!(p.play_window(), (30., 70.));
        p.set(END, 50.);
        assert_eq!(p.play_window(), (20., 40.));
        for page in [Page::Shot, Page::Slice, Page::Classic] {
            p.chop.as_mut().unwrap().select_page(page);
            p.sync_chop();
            let expected = if page == Page::Classic {
                (20., 40.)
            } else {
                (10., 50.)
            };
            assert_eq!(p.play_window(), expected);
        }
        p.set(CLASSIC_START, 75.);
        assert_eq!(p.play_window(), (40., 50.));
    }

    #[test]
    fn moving_window_keeps_loop_playable_and_restores_old_markers() {
        let mut p = SamplerParams::chop_instrument();
        p.set(CLASSIC_LENGTH, 40.);
        p.set_loop_length(25.);
        assert_eq!(p.loop_window(), (30., 40.));
        p.set(CLASSIC_START, 50.);
        assert_eq!(p.loop_window(), (50., 90.));
        p.set(CLASSIC_START, 0.);
        assert_eq!(p.loop_window(), (30., 40.));
        p.set(CLASSIC_START, 50.);
        p.set_loop_length(25.);
        assert_eq!(p.loop_window(), (80., 90.));
        assert_eq!(p.loop_length(), 25.);
        p.reverse = true;
        p.set_loop_length(25.);
        assert_eq!(p.loop_window(), (50., 60.));
    }
}
