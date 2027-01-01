//! Manual per-clip reading settings.
use super::{Action, DawApp, Piano, Reading};
use elevate::musical::{notation::Performance, time::PPQ};
impl DawApp {
    pub(super) fn change_score_layout(&mut self, action: Action) {
        let Some(clip) = self.timeline.midi_clip.as_mut() else {
            return;
        };
        if clip.props.locked {
            return;
        }
        let staff = &mut self.piano_roll.score;
        let mut setup = clip.score_setup;
        match action {
            Action::Detect => {
                staff.analyzed = None;
                setup.manual = None;
            }
            Action::Span(span) => setup.bars = span,
            _ => {
                let mut reading = staff.reading;
                match action {
                    Action::Piano if reading.piano.is_some() => reading = Reading::default(),
                    Action::Piano => {
                        reading = Reading::detect(&clip.pattern, self.timeline.meter);
                        reading
                            .piano
                            .get_or_insert_with(|| Piano::analyze(&clip.pattern));
                    }
                    Action::PartGrid(0) => reading.performance = None,
                    Action::PartGrid(division)
                        if reading.piano.is_none() && Performance::eligible(&clip.pattern) =>
                    {
                        let current = reading
                            .performance
                            .unwrap_or_else(|| Performance::analyze(&clip.pattern));
                        reading.performance = Performance::new(current.pulse(), division);
                    }
                    Action::ProjectPulse => {
                        let Some(p) = reading.performance else { return };
                        reading.performance = Performance::new(PPQ, p.division());
                    }
                    Action::Clef => reading.bass = !reading.bass,
                    Action::Triple => reading.triple = !reading.triple,
                    _ => {
                        let Some(p) = reading.piano.as_mut() else {
                            return;
                        };
                        match action {
                            Action::Legato => {
                                p.legato = !p.simplify || !p.legato;
                                p.simplify = true;
                            }
                            Action::Simplify => p.simplify = !p.simplify,
                            Action::Key => p.fifths = if p.fifths == 5 { -5 } else { p.fifths + 1 },
                            Action::Split(delta) => {
                                let split = p.split.saturating_add_signed(delta).clamp(24, 96);
                                if split != p.split {
                                    clip.pattern.use_pitch_split();
                                    p.split = split;
                                }
                            }
                            _ => return,
                        }
                    }
                }
                setup.manual = Some(reading);
            }
        }
        if setup != clip.score_setup {
            clip.score_setup = setup;
            self.timeline.mark_history_dirty();
            self.commit_history_now("Change clip score layout");
        }
    }
}
