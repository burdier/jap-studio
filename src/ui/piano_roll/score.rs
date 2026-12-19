//! Score controls share the roll's project edits, transport and note identities.
mod engrave;
mod input;
mod proof;
use super::PianoRoll;
use crate::ui::DawApp;
use elevate::musical::{
    clip::ClipId,
    model::NoteId,
    notation::{Piano, Reading, Score, ScoreEdit, ScoreEditError},
    note_expression::Articulation,
    time::{Meter, PPQ},
};
pub(in crate::ui) use engrave::Page;
use gpui::{AppContext, Bounds, Context, Pixels};
use std::{cell::Cell, collections::VecDeque, rc::Rc, sync::Arc};

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(in crate::ui) enum Mode {
    #[default]
    Grid,
    Staff,
    Both,
    Pages,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(in crate::ui) enum Palette {
    #[default]
    Expression,
    Piano,
    Playback,
}

#[derive(Clone, Copy)]
pub(in crate::ui) enum Action {
    View(Mode),
    Palette(Palette),
    Multi,
    Written(ScoreEdit),
    Page(i32),
    Zoom(usize),
    CopySource,
    Bar(i64),
    Span(Span),
    FileTiming,
    Swing,
    Detect,
    Clef,
    Piano,
    Triple,
    Simplify,
    Legato,
    Key,
    Split(i8),
    Accidental(i32),
    Length(u16),
    Dot,
    ApplyLength,
    Tie,
    Slur,
    Reset,
    Mark(Articulation),
    Dynamic(u8),
    Import,
    Export,
    Retry,
}

pub(in crate::ui) use elevate::musical::notation::SystemBars as Span;

#[derive(Default)]
pub(in crate::ui) struct Staff {
    pub mode: Mode,
    pub palette: Palette,
    pub multi: bool,
    pub proof: proof::Proof,
    pub bar: i64,
    pub span: Span,
    pub hovered: Option<NoteId>,
    pub backdrop: Option<Arc<Page>>,
    pub reading: Reading,
    analyzed: Option<(ClipId, Option<Reading>, Meter, bool)>,
    pub accidental: i32,
    pub dotted: bool,
    pub bounds: Rc<Cell<Bounds<Pixels>>>,
    pub hover: Option<(i64, u8)>,
    pub page: Option<Arc<Page>>,
    pub additions: Vec<(i64, u8, bool)>,
    pub error: Option<String>,
    pub(super) drag: Option<input::StaffDrag>,
    clip: Option<ClipId>,
    selection: Option<(NoteId, i64)>,
    pending: bool,
    cache: VecDeque<(Score, Result<Arc<Page>, String>)>,
}

impl Staff {
    pub(in crate::ui) fn meter(&self, project: Meter) -> Meter {
        self.reading.meter(project)
    }
    pub(in crate::ui) fn written(&self, tick: i64) -> i64 {
        self.reading.piano.map_or(tick, |p| p.written(tick))
    }
    fn source(&self, tick: i64) -> i64 {
        self.reading.piano.map_or(tick, |p| p.source(tick))
    }
    pub(in crate::ui) fn flats(&self) -> bool {
        self.reading.piano.is_some_and(|p| p.fifths < 0)
    }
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
        let drums = clip.drum_target.is_some()
            || self
                .tracks
                .get(clip.track)
                .is_some_and(|track| track.kind == elevate::musical::track::TrackKind::Drum);
        let setup = clip.score_setup;
        let key = (clip.id, setup.manual, self.timeline.meter, drums);
        // Freeze the fitted pulse while editing. Reload settings on clip changes and undo.
        if staff.analyzed != Some(key) {
            staff.reading = setup.manual.unwrap_or_else(|| {
                if drums {
                    Reading::default()
                } else {
                    Reading::detect(&clip.pattern, self.timeline.meter)
                }
            });
            staff.analyzed = Some(key);
            staff.clip = None;
            staff.selection = None;
        }
        if staff.span != setup.bars {
            staff.span = setup.bars;
            staff.bar = staff.span.page(staff.bar);
            staff.page = None;
            staff.backdrop = None;
        }
        if staff.mode == Mode::Pages {
            self.sync_proof(cx);
            return;
        }
        let meter = staff.meter(self.timeline.meter);
        let length = meter.ticks_per_bar();
        let last = (staff.written(clip.pattern.length().0) - 1) / length;
        let selected = roll.selected.and_then(|id| {
            clip.notes()
                .iter()
                .find(|n| n.id == id)
                .map(|n| (id, Score::attack(n.start.0, staff.reading.piano) / length))
        });
        let changed_clip = staff.clip != Some(clip.id);
        let follow = roll
            .follow
            .then(|| self.timeline.clip_visual_playhead(clip))
            .flatten();
        let target = if let Some(beat) = follow {
            staff.written((beat * PPQ as f64) as i64) / length
        } else if let Some((_, bar)) = selected.filter(|_| staff.selection != selected) {
            bar
        } else if changed_clip {
            Score::attack(roll.cursor.0, staff.reading.piano) / length
        } else {
            staff.bar
        };
        staff.selection = selected;
        let bar = staff.span.page(target.clamp(0, last));
        if changed_clip || staff.bar != bar {
            staff.page = None;
            staff.backdrop = None;
            if changed_clip {
                staff.multi = false;
            }
            staff.clip = Some(clip.id);
            staff.bar = bar;
            staff.hover = None;
            staff.hovered = None;
        }
        let bars = staff.span as i64;
        let mut score = Score::project(
            &clip.pattern,
            meter,
            staff.reading.bass,
            Some((bar, bars)),
            staff.reading.piano,
        );
        staff.additions.clear();
        if let Some((_, result)) = staff.cache.iter().find(|(key, _)| *key == score) {
            staff.backdrop = None;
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
            // Prepare the next system during playback, keeping a single LilyPond job in flight.
            if staff.pending || follow.is_none() || staff.error.is_some() || bar + bars > last {
                return;
            }
            score = Score::project(
                &clip.pattern,
                meter,
                staff.reading.bass,
                Some((bar + bars, bars)),
                staff.reading.piano,
            );
            if staff.cache.iter().any(|(key, _)| key == &score) {
                return;
            }
        } else {
            let additions = staff.page.as_ref().and_then(|page| {
                staff
                    .cache
                    .iter()
                    .find(|(_, cached)| cached.as_ref().is_ok_and(|p| Arc::ptr_eq(page, p)))
                    .and_then(|(old, _)| score.additions_to(old))
            });
            if let Some(points) = additions {
                staff.additions = points;
            } else if let Some(old) = staff.page.take() {
                // Preserve visual context during reflow but never hit-test obsolete shapes.
                staff.backdrop = Some(old);
                staff.hovered = None;
                staff.hover = None;
            }
            staff.error = None;
        }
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
        let duration = self.piano_roll.score_duration();
        let roll = &mut self.piano_roll;
        roll.score.hover = None;
        roll.score.hovered = None;
        let length = roll.score.meter(self.timeline.meter).ticks_per_bar();
        match action {
            Action::FileTiming => {
                if let Some(c) = self.timeline.midi_clip.as_ref() {
                    let t = c.pattern.import_timing();
                    self.apply_file_timing(t, true);
                    self.timeline.mark_history_dirty();
                    self.commit_history_now("Use imported tempo and meter");
                }
            }
            Action::Swing => {
                if let Some(c) = self.timeline.midi_clip.as_mut()
                    && !c.props.locked
                {
                    let t = c.pattern.import_timing();
                    if !t.performed {
                        c.pattern.set_swing(match t.swing {
                            0 => 550,
                            550 => 600,
                            600 => 667,
                            667 => 700,
                            700 => 750,
                            _ => 0,
                        });
                        self.timeline.mark_history_dirty();
                        self.publish_clip_edit();
                        self.commit_history_now("Adjust playback swing");
                    }
                }
            }
            Action::Palette(palette) => {
                roll.score.palette = palette;
                self.piano_roll.hint = self
                    .tr(if palette == Palette::Playback {
                        "score.sound"
                    } else {
                        "score.hint"
                    })
                    .into();
            }
            Action::Multi => roll.score.multi = !roll.score.multi,
            Action::Written(edit) => self.edit_written_score(edit),
            Action::Page(delta) => {
                let proof = &mut roll.score.proof;
                if let Some(doc) = proof.ready() {
                    proof.index = proof
                        .index
                        .saturating_add_signed(delta as isize)
                        .min(doc.pages.len() - 1);
                }
            }
            Action::Zoom(zoom) => roll.score.proof.zoom = zoom,
            Action::CopySource => self.copy_score_source(cx),
            Action::View(mode) => {
                if roll.score.mode == Mode::Grid {
                    roll.score.clip = None;
                    roll.score.analyzed = None;
                }
                roll.score.mode = mode;
            }
            Action::Bar(delta) => {
                let Some(clip) = &self.timeline.midi_clip else {
                    return;
                };
                let span = roll.score.span;
                let last = (roll.score.written(clip.pattern.length().0) - 1) / length;
                let bar = span.page((roll.score.bar + delta * span as i64).clamp(0, last));
                if bar == roll.score.bar {
                    return;
                }
                roll.selected = None;
                roll.selected_notes.clear();
                roll.score.bar = bar;
                roll.score.page = None;
                roll.score.backdrop = None;
                roll.cursor.0 = roll.score.source(roll.score.bar * length);
                roll.viewport.first_beat = roll.cursor.0 as f64 / PPQ as f64;
                if self.player.is_some() || self.file_playback.is_some() {
                    roll.follow = false;
                }
            }
            Action::Detect
            | Action::Span(_)
            | Action::Clef
            | Action::Piano
            | Action::Triple
            | Action::Simplify
            | Action::Legato
            | Action::Key
            | Action::Split(_) => self.change_score_layout(action),
            Action::Accidental(value) => roll.score.accidental = value,
            Action::Retry if roll.score.mode == Mode::Pages => roll.score.proof.retry(),
            Action::Retry => roll.score.cache.clear(),
            Action::Import => {
                self.lilypond_command("lilypond.import", cx);
            }
            Action::Export => self.export_score(cx),
            Action::Length(value) => {
                if let Ok(grid) = elevate::musical::grid::NoteGrid::new(value) {
                    roll.draw_length = grid;
                }
            }
            Action::Dot => roll.score.dotted = !roll.score.dotted,
            Action::ApplyLength => self.edit_written_score(ScoreEdit::Duration(duration)),
            Action::Tie => self.edit_written_score(ScoreEdit::Tie),
            Action::Slur => self.edit_written_score(ScoreEdit::Slur),
            Action::Reset => self.edit_written_score(ScoreEdit::Reset),
            Action::Mark(_) | Action::Dynamic(_) => self.edit_score_selection(action),
        }
        cx.notify();
    }

    fn change_score_layout(&mut self, action: Action) {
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

    fn edit_written_score(&mut self, edit: ScoreEdit) {
        let Some(clip) = self.timeline.midi_clip.as_ref() else {
            return;
        };
        if clip.props.locked || self.piano_roll.selected_notes.is_empty() {
            return;
        }
        let staff = &self.piano_roll.score;
        let score = Score::project(
            &clip.pattern,
            staff.meter(self.timeline.meter),
            staff.reading.bass,
            None,
            staff.reading.piano,
        );
        let result = score.edit(&clip.pattern, &self.piano_roll.selected_notes, edit);
        let pattern = match result {
            Ok(pattern) => pattern,
            Err(error) => {
                self.piano_roll.hint = self
                    .tr(match error {
                        ScoreEditError::Chord => "score.chord_error",
                        ScoreEditError::Line => "score.line_error",
                        ScoreEditError::Tie => "score.tie_error",
                        ScoreEditError::Slur => "score.slur_error",
                        ScoreEditError::Duration => "score.duration_error",
                        ScoreEditError::Selection => "score.hint",
                    })
                    .into();
                return;
            }
        };
        if pattern == clip.pattern {
            return;
        }
        // Never republish the playback plan or break a drum link for a visual change.
        self.timeline.midi_clip.as_mut().unwrap().pattern = pattern;
        self.timeline.mark_history_dirty();
        self.commit_history_now("Edit written notation");
        self.piano_roll.hint = self.tr("score.written").into();
    }

    fn edit_score_selection(&mut self, action: Action) {
        let Some(clip) = self.timeline.midi_clip.as_ref() else {
            return;
        };
        if clip.props.locked || self.piano_roll.selected_notes.is_empty() {
            return;
        }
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
}
