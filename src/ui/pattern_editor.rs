//! Adapter between visual cells and notes. The pattern stores ticks, not columns.
mod action;
mod hydrogen;
mod hydrogen_xml;
mod inspector;
mod mpc;
mod repeat;
mod roll;
pub(super) use repeat::RepeatBars;

use super::{CenterView, DawApp, workspace_focus::Panel};
use elevate::musical::{
    drums::{DrumPlaybackSource, DrumSession},
    model::{NoteEvent, Pattern},
    time::{Meter, PPQ},
};
use gpui::{ScrollHandle, Task};

pub(super) use action::PatternAction;
pub(super) use inspector::DrumSampleTarget;
pub(super) use mpc::{
    DrumViewMode, MPC_BANK_COUNT, MPC_KEY_LABELS, MPC_PAD_COUNT, MPC_VISUAL_ROWS, MpcState,
    NoteRepeatRate, SixteenLevelsMode,
};

pub(in crate::ui) const SONG_BARS_PER_PAGE: i64 = 8;

pub(in crate::ui) type WaveformPeakMap = std::rc::Rc<
    std::cell::RefCell<std::collections::HashMap<String, Option<std::sync::Arc<Vec<[f32; 2]>>>>>,
>;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::ui) enum PatternOptions {
    Grid,
    Kit,
    Repeat,
}

#[derive(Clone, Copy)]
pub(in crate::ui) struct DrumLaneMenu {
    pub lane: usize,
    pub step: Option<usize>,
    pub position: gpui::Point<gpui::Pixels>,
}

pub(super) struct CopiedLane {
    pub base_note: u8,
    pub notes: Vec<NoteEvent>,
}

pub(super) struct PatternEditor {
    pub session: DrumSession,
    pub cursor_lane: usize,
    pub steps_scroll: ScrollHandle,
    pub options: Option<PatternOptions>,
    pub repeat: Option<RepeatBars>,
    pub lane_menu: Option<DrumLaneMenu>,
    pub copied_lane: Option<CopiedLane>,
    pub cursor_step: usize,
    pub step_page: usize,
    pub bars_per_page: usize,
    pub follow_playhead: bool,
    pub song_page: i64,
    pub workspace_ratio: Option<f32>,
    pub inspector_open: bool,
    pub mixer_open: bool,
    pub view_mode: DrumViewMode,
    pub mpc: MpcState,
    pub roll: roll::DrumRoll,
    sample_task: Option<Task<()>>,
    /// Normalized peaks per drum sample; `None` while decoding or if decoding failed.
    pub waveforms: WaveformPeakMap,
    offset_drag: Option<inspector::DrumOffsetDrag>,
}

impl Default for PatternEditor {
    fn default() -> Self {
        Self {
            session: Default::default(),
            cursor_lane: 0,
            steps_scroll: ScrollHandle::new(),
            options: None,
            repeat: None,
            lane_menu: None,
            copied_lane: None,
            cursor_step: 0,
            step_page: 0,
            bars_per_page: 1,
            follow_playhead: true,
            song_page: 0,
            workspace_ratio: None,
            inspector_open: false,
            mixer_open: false,
            view_mode: DrumViewMode::Steps,
            mpc: MpcState::default(),
            roll: Default::default(),
            sample_task: None,
            waveforms: Default::default(),
            offset_drag: None,
        }
    }
}

impl PatternEditor {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_dragging(&self) -> bool {
        self.offset_drag.is_some()
    }

    pub fn pattern(&self) -> &Pattern {
        &self.session.active_pattern().notes
    }

    pub fn step_bars_per_page(&self) -> usize {
        self.bars_per_page.clamp(1, 2)
    }

    pub fn step_total_bars(&self, meter: Meter) -> usize {
        let bar = meter.ticks_per_bar().max(1);
        let span = self.pattern().length().0.max(bar);
        ((span + bar - 1) / bar).max(1) as usize
    }

    pub fn step_page_count(&self, meter: Meter) -> usize {
        self.step_total_bars(meter)
            .div_ceil(self.step_bars_per_page())
            .max(1)
    }

    /// Returns `(visible_page, start_tick, end_tick)` for the paginated grid without horizontal scroll.
    pub fn visible_step_window(&self, meter: Meter, play_tick: Option<i64>) -> (usize, i64, i64) {
        let bar = meter.ticks_per_bar().max(1);
        let span = self.pattern().length().0.max(bar);
        let page_ticks = self.step_bars_per_page() as i64 * bar;
        let pages = self.step_page_count(meter);
        let page = if self.follow_playhead
            && let Some(tick) = play_tick
        {
            ((tick.max(0) / page_ticks) as usize).min(pages - 1)
        } else {
            self.step_page.min(pages - 1)
        };
        let start = page as i64 * page_ticks;
        let end = (start + page_ticks).min(span);
        (page, start, end)
    }

    pub fn page_has_notes(&self, start: i64, end: i64) -> bool {
        let notes = self.pattern().notes();
        let idx = notes.partition_point(|n| n.start.0 < start);
        notes.get(idx).is_some_and(|n| n.start.0 < end)
    }

    pub fn set_bars_per_page(&mut self, bars: usize, meter: Meter) {
        let old_bars = self.step_bars_per_page();
        let first_bar = self.step_page * old_bars;
        self.bars_per_page = bars.clamp(1, 2);
        let pages = self.step_page_count(meter);
        self.step_page = (first_bar / self.bars_per_page).min(pages - 1);
    }

    pub fn show_roll(&mut self, lane: usize) {
        if let Some(piece) = self.session.kit.pieces.get(lane) {
            self.cursor_lane = lane;
            let pattern = self.session.active_pattern();
            self.roll.snap = pattern.grid;
            self.roll.focus(piece, &pattern.notes);
        }
    }

    pub fn song_page_start(&self, meter: Meter) -> i64 {
        self.song_page
            .saturating_mul(SONG_BARS_PER_PAGE * meter.ticks_per_bar())
    }

    pub fn step_count(&self) -> usize {
        self.session.active_pattern().step_count()
    }

    pub fn ticks_per_step(&self) -> i64 {
        self.session.active_pattern().grid.ticks().0
    }

    #[cfg(feature = "p2p")]
    pub(in crate::ui) fn editing_project_drums(&self) -> bool {
        self.sample_task.is_some() || self.offset_drag.is_some() || self.roll.dragging()
    }

    #[cfg(feature = "p2p")]
    pub(in crate::ui) fn install_shared_drums(&mut self, session: DrumSession) {
        let previous = self.session.active;
        let cursor_tick = self.cursor_step as i64 * self.ticks_per_step();
        self.session = session;
        if self.session.active == previous {
            self.cursor_step = (cursor_tick / self.ticks_per_step()) as usize;
        }
        self.cursor_step = self.cursor_step.min(self.step_count() - 1);
        self.cursor_lane = self
            .cursor_lane
            .min(self.session.kit.pieces.len().saturating_sub(1));
        if self.session.active != previous
            || self
                .roll
                .selected
                .is_some_and(|id| !self.pattern().notes().iter().any(|note| note.id == id))
        {
            self.roll.reset_selection();
        }
        if self
            .roll
            .piece
            .is_some_and(|id| !self.session.kit.pieces.iter().any(|piece| piece.id == id))
        {
            self.roll.piece = None;
        }
        self.roll.snap = self.session.active_pattern().grid;
    }

    pub(in crate::ui) fn step_notes(
        &self,
        lane: usize,
        step: usize,
    ) -> impl Iterator<Item = &NoteEvent> {
        let piece = self.session.kit.pieces.get(lane).map(|piece| piece.id);
        let notes = self.pattern().notes();
        let count = self.step_count();
        let step_ticks = self.ticks_per_step();
        let start = step.min(count) as i64 * step_ticks;
        let first = notes.partition_point(|note| note.start.0 < start);
        let end = notes.partition_point(|note| note.start.0 < start + step_ticks);
        notes[first..end]
            .iter()
            .filter(move |note| Some(note.instrument) == piece)
    }
}

impl DawApp {
    pub(super) fn apply_pattern_action(&mut self, action: PatternAction) {
        self.pattern_editor.lane_menu = None;
        let selected_pattern = self.pattern_editor.session.active;
        let removed_piece = match &action {
            PatternAction::RemovePiece(lane) => self
                .pattern_editor
                .session
                .kit
                .pieces
                .get(*lane)
                .map(|piece| (self.pattern_editor.session.kit.id, piece.id)),
            _ => None,
        };
        let deleted_pattern = match &action {
            PatternAction::DeletePattern(id) => Some(*id),
            _ => None,
        };
        let updates_notes = matches!(
            &action,
            PatternAction::Toggle { .. }
                | PatternAction::SplitStep { .. }
                | PatternAction::ClearStep { .. }
                | PatternAction::Velocity { .. }
                | PatternAction::StepProbability { .. }
                | PatternAction::StepPitch { .. }
                | PatternAction::Swing(_)
                | PatternAction::Bars(_)
                | PatternAction::Repeat(_)
                | PatternAction::ClearPattern
                | PatternAction::InsertNote { .. }
                | PatternAction::MoveNote(_)
                | PatternAction::DeleteNote(_)
                | PatternAction::NoteVelocity { .. }
                | PatternAction::FillLane { .. }
                | PatternAction::ClearLane(_)
                | PatternAction::InvertLane(_)
                | PatternAction::ShiftLane { .. }
                | PatternAction::PasteLaneMidi(_)
                | PatternAction::CloneLane {
                    copy_midi: true,
                    ..
                }
        );
        let updates_score = updates_notes
            || matches!(
                &action,
                PatternAction::Select(_)
                    | PatternAction::Duplicate
                    | PatternAction::NewPattern
                    | PatternAction::DeletePattern(_)
                    | PatternAction::RemovePiece(_)
                    | PatternAction::SongCell(_)
                    | PatternAction::UseSource(_)
                    | PatternAction::CloneLane { .. }
            );
        let updates_ruler = matches!(&action, PatternAction::Grid(_));
        if updates_ruler {
            self.pattern_editor.options = None;
        }
        #[cfg(feature = "p2p")]
        let touched_step = self.pattern_editor.action_step(&action);
        let activating_arrangement_source = matches!(
            &action,
            PatternAction::UseSource(DrumPlaybackSource::Arrangement)
        );
        let meter = self.timeline.meter;
        match self.pattern_editor.apply(action, meter) {
            Ok(message) => {
                #[cfg(feature = "p2p")]
                if let Some(step) = touched_step {
                    self.mark_drum_step(step);
                }
                if let Some((kit, piece)) = removed_piece {
                    self.timeline.detach_removed_drum_piece(kit, piece);
                }
                if let Some(pattern) = deleted_pattern {
                    self.timeline.detach_removed_drum_pattern(pattern);
                }
                let (pat_notes, active_after, has_pieces) = {
                    let editor = &mut self.pattern_editor;
                    editor.cursor_step = editor.cursor_step.min(editor.step_count() - 1);
                    if editor.session.active != selected_pattern
                        || (updates_notes && editor.options == Some(PatternOptions::Repeat))
                    {
                        editor.options = None;
                        editor.repeat = None;
                    }
                    if editor.session.active != selected_pattern {
                        editor.roll.reset_selection();
                        editor.roll.snap = editor.session.active_pattern().grid;
                    }
                    (
                        editor.pattern().notes().len(),
                        editor.session.active,
                        !editor.session.kit.pieces.is_empty(),
                    )
                };
                if activating_arrangement_source
                    && has_pieces
                    && !self.has_linked_drum_clips(active_after)
                {
                    match self.sync_drum_pattern_with_arrangement(
                        active_after,
                        self.timeline.edit_beat(),
                        true,
                    ) {
                        Ok(synced) => {
                            self.status_message =
                                format!("Timeline synced · {synced} clips placed in Arrangement");
                            return;
                        }
                        Err(error) => {
                            self.status_message = error;
                            return;
                        }
                    }
                }
                self.status_message = format!("{message} · {pat_notes} notes");
                if updates_notes {
                    self.detach_non_drum_clip_targets();
                    if let Err(error) = self
                        .timeline
                        .refresh_drum_links(&self.pattern_editor.session, selected_pattern)
                    {
                        self.status_message = error;
                        return;
                    }
                }
                if updates_score {
                    self.publish_drum_edit();
                } else if !updates_ruler {
                    self.publish_drum_mix();
                }
                self.refresh_project_dirty();
            }
            Err(error) => self.status_message = error,
        }
    }

    pub(in crate::ui) fn drums_panel_active(&self) -> bool {
        self.center_view == CenterView::Session && self.workspace_focus.active == Panel::Center
    }

    pub(super) fn handle_drum_key(&mut self, key: &str) -> bool {
        if self.pattern_editor.mixer_open {
            return if key == "escape" {
                self.pattern_editor.mixer_open = false;
                self.mixer_drag = None;
                true
            } else {
                false
            };
        }
        if key == "escape"
            && (self.pattern_editor.lane_menu.take().is_some()
                || self.pattern_editor.options.take().is_some())
        {
            return true;
        }
        if self.pattern_editor.roll.piece.is_some() {
            return self.handle_drum_roll_key(key);
        }
        let editor = &mut self.pattern_editor;
        if editor.session.kit.pieces.is_empty() {
            return matches!(
                key,
                "enter" | "h" | "left" | "l" | "right" | "k" | "up" | "j" | "down"
            );
        }
        match key {
            "enter" => {
                let lane = editor.cursor_lane;
                let step = editor.cursor_step;
                self.apply_pattern_action(PatternAction::Toggle { lane, step });
            }
            "delete" | "backspace" => {
                let lane = editor.cursor_lane;
                let step = editor.cursor_step;
                self.apply_pattern_action(PatternAction::ClearStep { lane, step });
            }
            "h" | "left" => editor.cursor_step = editor.cursor_step.saturating_sub(1),
            "l" | "right" => {
                editor.cursor_step = (editor.cursor_step + 1).min(editor.step_count() - 1)
            }
            "k" | "up" => editor.cursor_lane = editor.cursor_lane.saturating_sub(1),
            "j" | "down" => {
                editor.cursor_lane =
                    (editor.cursor_lane + 1).min(editor.session.kit.pieces.len() - 1);
            }
            _ => return false,
        }
        true
    }

    /// Active pattern position read from the engine. Song and Arrangement modes map active occurrences.
    pub(in crate::ui) fn drum_pattern_playhead(&self) -> Option<f64> {
        let player = self.player.as_ref()?;
        let session = &self.pattern_editor.session;
        match session.source {
            DrumPlaybackSource::Pattern => {
                let length = self
                    .pattern_loop_beats
                    .filter(|length| length.is_finite() && *length > 0.0)?;
                Some(player.beat().rem_euclid(length))
            }
            DrumPlaybackSource::Song => {
                let length = self
                    .pattern_loop_beats
                    .filter(|length| length.is_finite() && *length > 0.0)?;
                let beat = player.beat().rem_euclid(length);
                let tick = beat * PPQ as f64;
                let pat_ticks = self.pattern_editor.pattern().length().0 as f64;
                session.song.iter().rev().find_map(|cell| {
                    let local = tick - cell.at.0 as f64;
                    (cell.pattern == session.active && local >= 0.0 && local < pat_ticks)
                        .then_some(local / PPQ as f64)
                })
            }
            DrumPlaybackSource::Arrangement => {
                let beat = player.beat();
                let pat_beats = self.pattern_editor.pattern().length().0 as f64 / PPQ as f64;
                if !pat_beats.is_finite() || pat_beats <= 0.0 {
                    return None;
                }
                self.timeline
                    .midi_clip
                    .iter()
                    .chain(&self.timeline.other_midi_clips)
                    .find_map(|clip| {
                        let target = clip
                            .drum_target
                            .filter(|_| self.clip_routes_to_drums(clip))?;
                        (target.linked
                            && target.kit == session.kit.id
                            && target.pattern == session.active
                            && beat >= clip.start_beat
                            && beat < clip.start_beat + clip.duration_beats())
                        .then(|| (clip.trim_start + (beat - clip.start_beat)).rem_euclid(pat_beats))
                    })
            }
        }
    }

    pub(super) fn pattern_play_step(&self) -> Option<usize> {
        self.drum_pattern_playhead().map(|beat| {
            (beat * PPQ as f64 / self.pattern_editor.ticks_per_step() as f64).floor() as usize
        })
    }

    fn drum_kits_dir() -> std::path::PathBuf {
        let dir = dirs::config_dir()
            .unwrap_or_else(|| std::env::current_dir().unwrap_or_default())
            .join("hay-daw")
            .join("kits");
        let _ = std::fs::create_dir_all(&dir);
        dir
    }

    pub(in crate::ui) fn save_drum_kit_dialog(&mut self, cx: &mut gpui::Context<Self>) {
        let kit = self.pattern_editor.session.kit.clone();
        if kit.pieces.is_empty() {
            self.status_message = "Add at least one sample before saving a kit".into();
            return;
        }
        let dir = Self::drum_kits_dir();
        let suggested = format!(
            "{}.haykit",
            kit.pieces
                .first()
                .map(|p| p.name.as_str())
                .unwrap_or("my-kit")
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                    c
                } else {
                    '_'
                })
                .take(32)
                .collect::<String>()
        );
        let prompt = cx.prompt_for_new_path(&dir, Some(&suggested));
        cx.spawn(async move |this, cx| {
            let result = prompt.await;
            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok(Ok(Some(mut path))) => {
                        if path.extension().is_none() {
                            path.set_extension("haykit");
                        }
                        match elevate::project::save_kit_preset(&kit, &path) {
                            Ok(()) => {
                                let name = path
                                    .file_stem()
                                    .map(|s| s.to_string_lossy().into_owned())
                                    .unwrap_or_else(|| path.display().to_string());
                                this.status_message = format!(
                                    "Kit \"{name}\" saved ({} pieces) → {}",
                                    kit.pieces.len(),
                                    path.display()
                                );
                            }
                            Err(e) => {
                                this.status_message = format!("Save kit: {e}");
                            }
                        }
                    }
                    Ok(Ok(None)) => {}
                    _ => {
                        this.status_message = "Could not open the save kit dialog".into();
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(in crate::ui) fn load_drum_kit_dialog(&mut self, cx: &mut gpui::Context<Self>) {
        let prompt = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Load kit (.haykit)".into()),
        });
        cx.spawn(async move |this, cx| {
            let result = prompt.await;
            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok(Ok(Some(paths))) => {
                        if let Some(path) = paths.first() {
                            this.load_drum_kit_from_path(path);
                        }
                    }
                    Ok(Ok(None)) => {}
                    _ => {
                        this.status_message = "Could not open the kit picker".into();
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(in crate::ui) fn load_drum_kit_from_path(&mut self, path: &std::path::Path) {
        match elevate::project::load_kit_preset(path) {
            Ok(mut loaded) => {
                // Preserves the session kit's identity so linked clips don't break.
                loaded.id = self.pattern_editor.session.kit.id;
                let valid_ids: std::collections::HashSet<_> =
                    loaded.pieces.iter().map(|p| p.id).collect();
                let piece_count = loaded.pieces.len();
                self.pattern_editor.session.kit = loaded;
                for pat in &mut self.pattern_editor.session.patterns {
                    let kept: Vec<_> = pat
                        .notes
                        .notes()
                        .iter()
                        .filter(|n| valid_ids.contains(&n.instrument))
                        .cloned()
                        .collect();
                    if kept.len() != pat.notes.notes().len()
                        && let Ok(cleaned) = pat.notes.with_notes(kept, pat.notes.next_id())
                    {
                        pat.notes = cleaned;
                    }
                }
                self.pattern_editor.cursor_lane = 0;
                self.pattern_editor.mpc.bank = 0;
                self.pattern_editor.mpc.selected_pad = 0;
                self.pattern_editor.roll.piece = None;
                self.pattern_editor.roll.reset_selection();
                self.pattern_editor.waveforms.borrow_mut().clear();
                self.publish_drum_edit();
                self.sync_drum_audition_kit();
                if self.center_view == CenterView::Session {
                    self.workspace_focus.active = Panel::Center;
                    self.sync_midi_focus();
                }
                self.refresh_project_dirty();
                let name = path
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_else(|| path.display().to_string());
                self.status_message = format!("Kit \"{name}\" loaded ({piece_count} pieces)");
            }
            Err(error) => {
                self.status_message = format!("Load kit: {error}");
            }
        }
    }
}
