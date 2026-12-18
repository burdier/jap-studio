//! Score controls share the roll's project edits, transport and note identities.
mod engrave;
mod input;
use super::PianoRoll;
use crate::ui::DawApp;
use elevate::musical::{clip::ClipId, notation::Score, note_expression::Articulation, time::PPQ};
pub(in crate::ui) use engrave::Page;
use gpui::{AppContext, Bounds, Context, Pixels};
use std::{cell::Cell, collections::VecDeque, rc::Rc, sync::Arc};

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(in crate::ui) enum Mode {
    #[default]
    Grid,
    Staff,
    Both,
}

#[derive(Clone, Copy)]
pub(in crate::ui) enum Action {
    View(Mode),
    Bar(i64),
    Clef,
    Accidental(i32),
    Length(u16),
    Dot,
    ApplyLength,
    Mark(Articulation),
    Dynamic(u8),
    Export,
    Retry,
}

#[derive(Default)]
pub(in crate::ui) struct Staff {
    pub mode: Mode,
    pub bar: i64,
    pub bass: bool,
    pub accidental: i32,
    pub dotted: bool,
    pub bounds: Rc<Cell<Bounds<Pixels>>>,
    pub hover: Option<(i64, u8)>,
    pub page: Option<Arc<Page>>,
    pub additions: Vec<(i64, u8, bool)>,
    pub error: Option<String>,
    pub(super) drag: Option<input::StaffDrag>,
    clip: Option<ClipId>,
    pending: bool,
    cache: VecDeque<(Score, Result<Arc<Page>, String>)>,
}

impl PianoRoll {
    pub(in crate::ui) fn score_duration(&self) -> i64 {
        let ticks = self.draw_length.ticks().0;
        if self.score.dotted {
            ticks + ticks / 2
        } else {
            ticks
        }
    }
}

impl DawApp {
    pub(in crate::ui) fn sync_roll_views(&mut self, cx: &mut Context<Self>) {
        self.follow_roll_playhead();
        if self.piano_roll_window.is_none() {
            self.sync_score(cx);
        }
    }

    pub(super) fn sync_score(&mut self, cx: &mut Context<Self>) {
        let roll = &mut self.piano_roll;
        if !roll.open || roll.score.mode == Mode::Grid || roll.score.drag.is_some() {
            return;
        }
        let Some(clip) = self.timeline.midi_clip.as_ref() else {
            return;
        };
        let staff = &mut roll.score;
        let meter = self.timeline.meter;
        let length = meter.ticks_per_bar();
        let last = (clip.pattern.length().0 - 1) / length;
        if staff.clip != Some(clip.id) {
            staff.page = None;
            staff.clip = Some(clip.id);
            staff.bar = roll.cursor.0 / length;
            staff.hover = None;
        }
        if roll.follow
            && let Some(beat) = self.timeline.clip_visual_playhead(clip)
        {
            staff.bar = (beat * PPQ as f64) as i64 / length;
        }
        staff.bar = staff.bar.clamp(0, last);
        let score = Score::new(&clip.pattern, meter, staff.bass, Some(staff.bar));
        staff.additions.clear();
        if let Some((_, result)) = staff.cache.iter().find(|(key, _)| *key == score) {
            match result {
                Ok(page) => {
                    staff.page = Some(page.clone());
                    staff.error = None;
                }
                Err(error) => {
                    staff.error = Some(error.clone());
                    staff.page = None;
                }
            }
            return;
        }
        let additions = staff.page.as_ref().and_then(|page| {
            staff
                .cache
                .iter()
                .find(|(_, cached)| cached.as_ref().is_ok_and(|p| Arc::ptr_eq(page, p)))
                .and_then(|(old, _)| score.additions_to(old))
        });
        if let Some(points) = additions {
            staff.additions = points;
        } else {
            staff.page = None;
        }
        staff.error = None;
        if staff.pending {
            return;
        }
        staff.pending = true;
        let work = cx.background_spawn(async move {
            let result = engrave::render(&score).map(Arc::new);
            (score, result)
        });
        cx.spawn(async move |this, cx| {
            let entry = work.await;
            let _ = this.update(cx, |this, cx| {
                let staff = &mut this.piano_roll.score;
                staff.pending = false;
                staff.cache.push_front(entry);
                staff.cache.truncate(12);
                cx.notify();
            });
        })
        .detach();
    }

    pub(in crate::ui) fn score_action(&mut self, action: Action, cx: &mut Context<Self>) {
        self.end_roll_drag();
        if matches!(action, Action::View(Mode::Staff | Mode::Both)) {
            self.piano_roll.hint = self.tr("score.hint").into();
        }
        let roll = &mut self.piano_roll;
        roll.score.hover = None;
        match action {
            Action::View(mode) => {
                roll.score.mode = mode;
                roll.score.clip = None;
            }
            Action::Bar(delta) => {
                let Some(clip) = &self.timeline.midi_clip else {
                    return;
                };
                let length = self.timeline.meter.ticks_per_bar();
                roll.score.bar =
                    (roll.score.bar + delta).clamp(0, (clip.pattern.length().0 - 1) / length);
                roll.cursor.0 = roll.score.bar * length;
                roll.viewport.first_beat = roll.cursor.0 as f64 / PPQ as f64;
                if self.player.is_some() {
                    roll.follow = false;
                }
            }
            Action::Clef => roll.score.bass = !roll.score.bass,
            Action::Accidental(value) => roll.score.accidental = value,
            Action::Retry => roll.score.cache.clear(),
            Action::Export => self.export_score(cx),
            Action::Length(value) => {
                if let Ok(grid) = elevate::musical::grid::NoteGrid::new(value) {
                    roll.draw_length = grid;
                }
            }
            Action::Dot => roll.score.dotted = !roll.score.dotted,
            Action::ApplyLength | Action::Mark(_) | Action::Dynamic(_) => {
                self.edit_score_selection(action)
            }
        }
        cx.notify();
    }

    fn edit_score_selection(&mut self, action: Action) {
        let Some(clip) = self.timeline.midi_clip.as_ref() else {
            return;
        };
        if clip.props.locked || self.piano_roll.selected_notes.is_empty() {
            return;
        }
        let length = clip.pattern.length().0;
        let duration = self.piano_roll.score_duration();
        let mut notes = clip.notes().to_vec();
        for n in notes
            .iter_mut()
            .filter(|n| self.piano_roll.selected_notes.contains(&n.id))
        {
            match action {
                Action::Mark(mark) => n.expression.articulation = mark,
                Action::Dynamic(0) => n.expression.show_dynamic = false,
                Action::Dynamic(velocity) => {
                    n.velocity = velocity;
                    n.expression.show_dynamic = true;
                }
                Action::ApplyLength => n.duration.0 = duration.min(length - n.start.0),
                _ => return,
            }
        }
        let pattern = match clip.pattern.with_notes(notes, clip.pattern.next_id()) {
            Ok(pattern) => pattern,
            Err(error) => {
                self.piano_roll.hint = error.to_string();
                return;
            }
        };
        if pattern == clip.pattern {
            return;
        }
        let ids = [clip.id];
        let before = self.timeline.midi_edit_draft(&ids);
        if let Some(clip) = self.timeline.midi_clip.as_mut() {
            clip.replace_pattern(pattern);
        }
        self.timeline.commit_midi_edit(before, &ids);
        self.publish_clip_edit();
        self.commit_history_now("Edit score");
    }

    fn export_score(&mut self, cx: &mut Context<Self>) {
        let Some(clip) = self.timeline.midi_clip.as_ref() else {
            return;
        };
        let score = Score::new(
            &clip.pattern,
            self.timeline.meter,
            self.piano_roll.score.bass,
            None,
        );
        let dir = dirs::document_dir()
            .or_else(dirs::home_dir)
            .unwrap_or_default();
        let prompt = cx.prompt_for_new_path(&dir, Some("score.pdf"));
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(mut path))) = prompt.await else {
                return;
            };
            if path.extension().is_none() {
                path.set_extension("pdf");
            }
            let result = cx
                .background_spawn(async move {
                    if !path.extension().is_some_and(|e| {
                        e.eq_ignore_ascii_case("pdf") || e.eq_ignore_ascii_case("ly")
                    }) {
                        return Err("Choose a .pdf or .ly file".to_string());
                    }
                    engrave::export(&score, &path).map(|_| format!("Score → {}", path.display()))
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.piano_roll.hint = result.unwrap_or_else(|error| error);
                cx.notify();
            });
        })
        .detach();
    }
}
