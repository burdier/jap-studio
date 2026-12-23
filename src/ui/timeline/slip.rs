//! Shared audio/MIDI slip editing: shifts the source window (trimmed clips) or freely rotates
//! MIDI notes inside an untrimmed/looped clip when holding Shift + drag.
use super::{DragKind, Timeline, clip_frame};
use elevate::musical::{
    model::Pattern,
    time::{PPQ, Tick},
};
use gpui::{Pixels, Point, px};

#[derive(Clone, Copy, PartialEq, Eq)]
enum SlipMode {
    Window,
    MidiNotes,
}

#[derive(Clone)]
pub(super) struct SlipDrag {
    pub(super) kind: DragKind,
    mode: SlipMode,
    pointer: Point<Pixels>,
    source_offset: f64,
    visible_length: f64,
    source_length: f64,
    original_pattern: Option<Pattern>,
    pub(super) original_audio: Option<super::trim::AudioWindow>,
    shift_beats: f64,
    pub(super) moved: bool,
}

fn shift_pattern_notes(original: &Pattern, delta_ticks: i64) -> Option<Pattern> {
    let len = original.length().0;
    if len <= 0 {
        return None;
    }
    let notes = original
        .notes()
        .iter()
        .map(|note| {
            let mut copy = note.clone();
            let start = (note.start.0 + delta_ticks).rem_euclid(len);
            copy.start = Tick(start);
            copy.duration = Tick(note.duration.0.min(len - start).max(1));
            copy
        })
        .collect();
    original.with_notes(notes, original.next_id()).ok()
}

impl Timeline {
    pub(crate) fn begin_slip(&mut self, position: Point<Pixels>, height: f32) -> Option<usize> {
        let bounds = self.lanes_bounds.get();
        if !bounds.contains(&position) {
            return None;
        }
        let y = f32::from(position.y - bounds.top());
        let row = self.row_at_y(y, height)?;
        let track = row.track;
        let midi = self.activate_midi_clip_at(position, height);
        if !midi && !self.activate_audio_clip_at(position, height) {
            return None;
        }
        // Only keep the top-left `[i|M|L]` capsule clickable so Shift+drag works across the full clip body.
        let local_y = y - Self::lane_top(row, y);
        if local_y <= clip_frame::CONTROL_TOP + clip_frame::CONTROL_HEIGHT {
            let clip_start = if midi {
                self.midi_clip.as_ref()?.start_beat
            } else {
                self.clip.as_ref()?.start_beat
            };
            let clip_left_x = self.viewport.x_at(clip_start).max(0.0) as f32;
            let click_x = f32::from(position.x - bounds.left());
            let pill_x = click_x - (clip_left_x + clip_frame::CONTROL_LEFT);
            if (0.0..=clip_frame::CONTROL_WIDTH).contains(&pill_x) {
                return None;
            }
        }
        let bps = self.tempo.beats_per_second();
        let (kind, mode, offset, length, source, original_pattern) = if midi {
            let clip = self.midi_clip.as_ref().filter(|c| !c.props.locked)?;
            let visible = clip.duration_beats();
            let source_len = clip.pattern_beats();
            let has_window_room = !clip.props.looped && (source_len - visible > 1e-6);
            let mode = if has_window_room {
                SlipMode::Window
            } else {
                SlipMode::MidiNotes
            };
            let pat = (mode == SlipMode::MidiNotes).then(|| clip.pattern.clone());
            (
                DragKind::Midi,
                mode,
                clip.trim_start,
                visible,
                source_len,
                pat,
            )
        } else {
            let clip = self.clip.as_ref().filter(|c| !c.props.locked)?;
            (
                DragKind::Audio,
                SlipMode::Window,
                clip.trim_start * bps,
                clip.length_seconds() * bps,
                clip.file.duration() * bps,
                None,
            )
        };
        self.clip_drag = None;
        self.trim_drag = None;
        self.slip_drag = Some(SlipDrag {
            kind,
            mode,
            pointer: position,
            source_offset: offset,
            visible_length: length,
            source_length: source,
            original_pattern,
            original_audio: if midi {
                None
            } else {
                self.clip.as_ref().map(super::trim::AudioWindow::capture)
            },
            shift_beats: 0.0,
            moved: false,
        });
        if midi {
            let id = self.midi_clip.as_ref()?.id;
            self.selected_audio.clear();
            self.begin_midi_gesture(&[id]);
        } else {
            self.press_active_clip(DragKind::Audio, true);
        }
        Some(track)
    }

    pub(super) fn finish_slip_selection(&mut self) -> bool {
        let Some(drag) = self
            .slip_drag
            .as_ref()
            .filter(|drag| drag.kind == DragKind::Midi)
        else {
            return false;
        };
        if drag.moved {
            self.select_active_midi(false);
        } else {
            self.select_midi_range();
        }
        true
    }

    pub(super) fn apply_slip(&mut self, position: Point<Pixels>) -> Option<usize> {
        let (kind, mode, pointer, source_offset, visible_length, source_length, moved) = {
            let drag = self.slip_drag.as_ref()?;
            (
                drag.kind,
                drag.mode,
                drag.pointer,
                drag.source_offset,
                drag.visible_length,
                drag.source_length,
                drag.moved,
            )
        };
        let dx = f64::from(f32::from(position.x - pointer.x));
        if !moved && (position.x - pointer.x).abs() < px(2.0) {
            return None;
        }
        if let Some(state) = &mut self.slip_drag {
            state.moved = true;
        }
        let delta_beats = dx / self.viewport.pixels_per_beat;
        match (kind, mode) {
            (DragKind::Midi, SlipMode::MidiNotes) => {
                let delta_ticks = (delta_beats * PPQ as f64).round() as i64;
                let shifted = {
                    let original = self.slip_drag.as_ref()?.original_pattern.as_ref()?;
                    shift_pattern_notes(original, delta_ticks)?
                };
                if let Some(state) = &mut self.slip_drag {
                    state.shift_beats = delta_ticks as f64 / PPQ as f64;
                }
                let clip = self.midi_clip.as_mut().filter(|c| !c.props.locked)?;
                clip.replace_pattern(shifted);
                Some(clip.track)
            }
            (DragKind::Midi, SlipMode::Window) => {
                let offset = (source_offset - delta_beats)
                    .clamp(0.0, (source_length - visible_length).max(0.0));
                if let Some(state) = &mut self.slip_drag {
                    state.shift_beats = source_offset - offset;
                }
                let clip = self.midi_clip.as_mut().filter(|c| !c.props.locked)?;
                if (clip.trim_start - offset).abs() > 1e-9 {
                    clip.trim_start = offset;
                    clip.trim_len = Some(visible_length);
                }
                Some(clip.track)
            }
            (DragKind::Audio, _) => {
                let bps = self.tempo.beats_per_second();
                let offset = (source_offset - delta_beats)
                    .clamp(0.0, (source_length - visible_length).max(0.0));
                if let Some(state) = &mut self.slip_drag {
                    state.shift_beats = source_offset - offset;
                }
                let clip = self.clip.as_mut().filter(|c| !c.props.locked)?;
                if (clip.trim_start - offset / bps).abs() > 1e-9 {
                    clip.trim_start = offset / bps;
                    clip.trim_len = Some(visible_length / bps);
                }
                Some(clip.track)
            }
        }
    }

    pub(crate) fn slipping(&self) -> bool {
        self.slip_drag.is_some()
    }

    pub(crate) fn slip_has_room(&self) -> bool {
        self.slip_drag.as_ref().is_some_and(|drag| {
            drag.mode == SlipMode::MidiNotes || drag.source_length - drag.visible_length > 1e-9
        })
    }

    pub(crate) fn slip_status_label(&self) -> String {
        let Some(drag) = self.slip_drag.as_ref() else {
            return String::new();
        };
        if drag.mode == SlipMode::MidiNotes {
            let ticks = (drag.shift_beats * PPQ as f64).round() as i64;
            format!(
                "Shift+drag MIDI content · {:+.2} beats ({:+} ticks) · clip borders fixed",
                drag.shift_beats, ticks
            )
        } else if self.slip_has_room() {
            format!(
                "Slip clip content · {:+.2} beats · edges and track fixed",
                drag.shift_beats
            )
        } else {
            "Clip shows the full audio source: trim an edge to slip hidden content".into()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use elevate::musical::{
        clip::MidiClip,
        model::{InstrumentId, NoteEvent, NoteId},
    };
    use gpui::{Bounds, size};

    #[test]
    fn shift_drag_on_untrimmed_midi_clip_moves_notes_freely_and_restores_on_return() {
        let mut timeline = Timeline::new(80.0);
        timeline.lanes_bounds.set(Bounds::new(
            Point::new(px(0.0), px(0.0)),
            size(px(800.0), px(120.0)),
        ));
        let notes = vec![
            NoteEvent {
                id: NoteId(1),
                instrument: InstrumentId(1),
                start: Tick(0),
                duration: Tick(PPQ / 2),
                pitch: 60,
                velocity: 100,
                expression: Default::default(),
                pitch_curve: Default::default(),
            },
            NoteEvent {
                id: NoteId(2),
                instrument: InstrumentId(1),
                start: Tick(3 * PPQ + PPQ / 2),
                duration: Tick(PPQ / 2),
                pitch: 64,
                velocity: 100,
                expression: Default::default(),
                pitch_curve: Default::default(),
            },
        ];
        let pat = Pattern::restore(Tick(4 * PPQ), notes).unwrap();
        let clip = MidiClip::new("Groove", 0, 0.0, pat);
        timeline.insert_midi_clip(clip);

        // Region remains armed while Shift operates directly on a clip.
        timeline.region_tool = true;
        // Shift+drag right by 60px at 80 px/beat = +0.75 beats (+360 ticks).
        assert_eq!(
            timeline.begin_slip(Point::new(px(120.0), px(25.0)), 40.0),
            Some(0)
        );
        assert!(timeline.slip_has_room());
        assert_eq!(
            timeline.apply_slip(Point::new(px(180.0), px(25.0))),
            Some(0)
        );

        let shifted = timeline.midi_clip.as_ref().unwrap();
        assert_eq!(shifted.start_beat, 0.0, "clip outer borders stay fixed");
        assert_eq!(shifted.duration_beats(), 4.0);
        assert_eq!(shifted.track, 0);
        let n1 = shifted.notes().iter().find(|n| n.id == NoteId(1)).unwrap();
        let n2 = shifted.notes().iter().find(|n| n.id == NoteId(2)).unwrap();
        assert_eq!(n1.start, Tick((3 * PPQ) / 4));
        // 3.5 + 0.75 = 4.25 -> wraps cleanly modulo 4.0 beats to 0.25 beats (PPQ / 4 ticks).
        assert_eq!(n2.start, Tick(PPQ / 4));

        // Dragging back to origin restores exact original note starts without drift.
        assert_eq!(
            timeline.apply_slip(Point::new(px(120.0), px(25.0))),
            Some(0)
        );
        let restored = timeline.midi_clip.as_ref().unwrap();
        assert_eq!(
            restored
                .notes()
                .iter()
                .find(|n| n.id == NoteId(1))
                .unwrap()
                .start,
            Tick(0)
        );
        assert_eq!(
            restored
                .notes()
                .iter()
                .find(|n| n.id == NoteId(2))
                .unwrap()
                .start,
            Tick(3 * PPQ + PPQ / 2)
        );
    }
}
