//! Live Piano Roll playhead pass-through state, sweep glow, and active-MIDI badge.
use super::grid_background::{label, rectangle};
use crate::ui::{DesignSystem, components::button::led_dot, piano_roll::geometry::Grid};
use elevate::musical::{
    clip::MidiClip,
    model::{NoteEvent, NoteId},
    pitch::note_name,
    time::PPQ,
};
use gpui::{App, ContentMask, Div, Window, div, fill, point, prelude::*, px, rgb, rgba};
use std::collections::HashSet;

const BEAT_EPS: f64 = 1e-6;

/// Snapshot of MIDI notes currently sounding or already passed by the playhead.
pub(in crate::ui::views) struct RollPlayheadState {
    pub beat: f64,
    pub active_notes: HashSet<NoteId>,
    pub active_pitches: [bool; 128],
    pub active_labels: Vec<String>,
    pub passed_notes: usize,
    pub total_notes: usize,
}

impl RollPlayheadState {
    pub fn for_clip(clip: &MidiClip, arp_notes: &[NoteEvent], beat: f64) -> Self {
        if clip.groove_active() {
            Self::for_source(clip, clip.performance_source().notes(), arp_notes, beat)
        } else {
            Self::for_source(clip, clip.notes(), arp_notes, beat)
        }
    }
    pub(super) fn for_source(
        clip: &MidiClip,
        notes: &[NoteEvent],
        arp_notes: &[NoteEvent],
        beat: f64,
    ) -> Self {
        let mut state = Self::from_iter(
            notes
                .iter()
                .filter(|note| !clip.muted_notes.contains(&note.id)),
            beat,
        );
        if !clip.props.muted {
            for note in arp_notes {
                let start = note.start.0 as f64 / PPQ as f64;
                let end = (note.start.0 + note.duration.0.max(1)) as f64 / PPQ as f64;
                if start <= beat + BEAT_EPS && beat < end {
                    state.active_pitches[usize::from(note.pitch.min(127))] = true;
                }
            }
            state.rebuild_labels();
        }
        state
    }

    pub fn for_notes(notes: &[NoteEvent], beat: f64) -> Self {
        Self::from_iter(notes.iter(), beat)
    }

    fn from_iter<'a>(notes: impl Iterator<Item = &'a NoteEvent>, beat: f64) -> Self {
        let mut active_notes = HashSet::new();
        let mut active_pitches = [false; 128];
        let mut passed_notes = 0usize;
        let mut total_notes = 0usize;
        for note in notes {
            total_notes += 1;
            let start = note.start.0 as f64 / PPQ as f64;
            let end = (note.start.0 + note.duration.0.max(1)) as f64 / PPQ as f64;
            if start <= beat + BEAT_EPS {
                passed_notes += 1;
                if beat < end {
                    active_notes.insert(note.id);
                    active_pitches[usize::from(note.pitch.min(127))] = true;
                }
            }
        }
        let mut state = Self {
            beat,
            active_notes,
            active_pitches,
            active_labels: Vec::new(),
            passed_notes,
            total_notes,
        };
        state.rebuild_labels();
        state
    }

    fn rebuild_labels(&mut self) {
        self.active_labels.clear();
        let mut extra = 0usize;
        for pitch in 0u8..=127 {
            if self.active_pitches[usize::from(pitch)] {
                if self.active_labels.len() < 5 {
                    self.active_labels.push(note_name(pitch));
                } else {
                    extra += 1;
                }
            }
        }
        if extra > 0 {
            self.active_labels.push(format!("+{extra}"));
        }
    }

    pub fn has_active(&self) -> bool {
        !self.active_labels.is_empty()
    }

    pub fn summary_text(&self) -> String {
        if self.active_labels.is_empty() {
            format!("LIVE · {}/{}", self.passed_notes, self.total_notes)
        } else {
            format!(
                "♪ {} · {}/{}",
                self.active_labels.join(" · "),
                self.passed_notes,
                self.total_notes
            )
        }
    }
}

/// Paints the playhead beam, trailing sweep glow, and ruler caret on any Piano Roll grid.
pub(in crate::ui::views) fn paint_playhead_sweep(
    grid: &Grid,
    ds: &DesignSystem,
    beat: f64,
    has_active: bool,
    window: &mut Window,
    cx: &mut App,
) {
    let x = grid.x(beat);
    if x < grid.notes.left() || x >= grid.notes.right() {
        return;
    }
    let color = if has_active { ds.cyan } else { ds.success };
    let height = f32::from(grid.all.bottom() - grid.notes.top()) - 10.0;
    let sweep_w = f32::from(x - grid.notes.left()).min(if has_active { 22.0 } else { 14.0 });
    if sweep_w > 1.0 {
        rectangle(
            window,
            x - px(sweep_w),
            grid.notes.top(),
            sweep_w,
            height,
            (color << 8) | if has_active { 0x26 } else { 0x14 },
        );
    }
    rectangle(
        window,
        x - px(1.0),
        grid.notes.top(),
        4.0,
        height,
        (color << 8) | if has_active { 0x58 } else { 0x30 },
    );
    rectangle(
        window,
        x,
        grid.notes.top(),
        2.0,
        height,
        (color << 8) | 0xff,
    );
    label(
        window,
        cx,
        "▼",
        point(x - px(5.0), grid.notes.top() - px(14.0)),
        color,
        11.0,
    );
}

/// Paints arpeggiator preview notes with live playhead illumination.
pub(in crate::ui::views) fn paint_arp_preview(
    grid: &Grid,
    ds: &DesignSystem,
    notes: &[NoteEvent],
    playhead: Option<f64>,
    window: &mut Window,
) {
    window.with_content_mask(Some(ContentMask { bounds: grid.notes }), |window| {
        for note in notes {
            let bounds = grid.note_bounds(note.start, note.duration, note.pitch);
            if bounds.right() < grid.notes.left() || bounds.left() > grid.notes.right() {
                continue;
            }
            let start = note.start.0 as f64 / PPQ as f64;
            let end = (note.start.0 + note.duration.0.max(1)) as f64 / PPQ as f64;
            let playing = playhead.is_some_and(|beat| start <= beat + BEAT_EPS && beat < end);
            let fill_alpha = if playing { 0x98 } else { 0x34 };
            let edge_color = if playing { 0xffffff } else { ds.cyan };
            window
                .paint_quad(fill(bounds, rgba((ds.cyan << 8) | fill_alpha)).corner_radii(px(2.5)));
            rectangle(
                window,
                bounds.left(),
                bounds.top(),
                f32::from(bounds.size.width),
                if playing { 2.0 } else { 1.2 },
                (edge_color << 8) | if playing { 0xf5 } else { 0xc8 },
            );
        }
    });
}

pub(super) fn arp_preview(clip: &MidiClip) -> Vec<NoteEvent> {
    clip.arp
        .as_ref()
        .filter(|_| !clip.notes().is_empty())
        .and_then(|arp| elevate::musical::arp::arpeggiate_pattern(&clip.pattern, arp).ok())
        .map(|pat| pat.notes().to_vec())
        .unwrap_or_default()
}

/// Compact header indicator showing live MIDI pass-through notes or passed status for `clip`.
pub(in crate::ui::views) fn render_midi_pass_badge(
    ds: &DesignSystem,
    clip: &MidiClip,
    arr_playhead: Option<f64>,
    clip_playhead: Option<f64>,
) -> Option<Div> {
    if clip.props.muted {
        return None;
    }
    if let Some(local_beat) = clip_playhead {
        let arp_notes = arp_preview(clip);
        let state = RollPlayheadState::for_clip(clip, &arp_notes, local_beat);
        return Some(render_pass_pill(
            ds,
            if state.has_active() {
                ds.cyan
            } else {
                ds.success
            },
            state.has_active(),
            state.summary_text(),
        ));
    }
    let arr_beat = arr_playhead?;
    if arr_beat >= clip.end_beat() {
        let total = clip
            .notes()
            .iter()
            .filter(|note| !clip.muted_notes.contains(&note.id))
            .count();
        return Some(render_pass_pill(
            ds,
            ds.success,
            false,
            format!("✓ Passed MIDI ({total}/{total})"),
        ));
    }
    None
}

pub(in crate::ui::views) fn render_pass_pill(
    ds: &DesignSystem,
    accent: u32,
    glow: bool,
    text: String,
) -> Div {
    div()
        .flex()
        .items_center()
        .gap_1()
        .px(px(6.0))
        .py(px(1.5))
        .rounded(px(4.0))
        .bg(rgba((accent << 8) | if glow { 0x2c } else { 0x18 }))
        .border_1()
        .border_color(rgba((accent << 8) | if glow { 0xc8 } else { 0x70 }))
        .text_size(px(ds.font_size_xs - 1.0))
        .text_color(rgb(accent))
        .child(led_dot(accent, 5.5, glow))
        .child(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use elevate::musical::{
        model::{InstrumentId, Pattern},
        time::Tick,
    };

    fn make_note(id: u64, start_beats: f64, dur_beats: f64, pitch: u8) -> NoteEvent {
        NoteEvent {
            id: NoteId(id),
            instrument: InstrumentId(1),
            start: Tick((start_beats * PPQ as f64).round() as i64),
            duration: Tick((dur_beats * PPQ as f64).round() as i64),
            pitch,
            velocity: 100,
            expression: Default::default(),
            pitch_curve: Default::default(),
        }
    }

    #[test]
    fn playhead_state_tracks_active_chord_muted_notes_and_passed_count() {
        let notes = vec![
            make_note(1, 0.0, 1.0, 60), // C4
            make_note(2, 0.0, 1.0, 64), // E4
            make_note(3, 0.0, 1.0, 67), // G4 (will be muted)
            make_note(4, 2.0, 1.0, 72), // C5
        ];
        let pat = Pattern::restore(Tick(4 * PPQ), notes).unwrap();
        let mut clip = MidiClip::new("Chord", 0, 4.0, pat);
        clip.muted_notes.insert(NoteId(3));

        let mid_chord = RollPlayheadState::for_clip(&clip, &[], 0.5);
        assert_eq!(mid_chord.total_notes, 3);
        assert_eq!(mid_chord.passed_notes, 2);
        assert!(mid_chord.active_notes.contains(&NoteId(1)));
        assert!(mid_chord.active_notes.contains(&NoteId(2)));
        assert!(!mid_chord.active_notes.contains(&NoteId(3)));
        assert_eq!(mid_chord.active_labels, vec!["C4", "E4"]);
        assert_eq!(mid_chord.summary_text(), "♪ C4 · E4 · 2/3");

        let between = RollPlayheadState::for_clip(&clip, &[], 1.5);
        assert!(between.active_notes.is_empty());
        assert_eq!(between.passed_notes, 2);
        assert_eq!(between.summary_text(), "LIVE · 2/3");

        let later = RollPlayheadState::for_clip(&clip, &[], 2.25);
        assert_eq!(later.passed_notes, 3);
        assert_eq!(later.active_labels, vec!["C5"]);
    }
}
