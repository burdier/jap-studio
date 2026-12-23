//! The same list drives mouse, keyboard, and disabled states.
use super::{ClipAction as A, MenuItem, MenuPage};
use crate::audio::groove::Focus;
use crate::ui::{DawApp, timeline::DragKind};

impl MenuItem {
    fn new(label: impl Into<String>, action: A) -> Self {
        Self {
            label: label.into(),
            action,
            enabled: true,
            checked: false,
            separator: false,
        }
    }
    fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }
    fn checked(mut self, checked: bool) -> Self {
        self.checked = checked;
        self
    }
    fn separated(mut self) -> Self {
        self.separator = true;
        self
    }
}

impl DawApp {
    pub(in crate::ui) fn clip_menu_items(&self) -> Vec<MenuItem> {
        let Some(menu) = &self.clip_menu else {
            return Vec::new();
        };
        let Some(kind) = menu.clip_kind else {
            return vec![
                MenuItem::new("Insert MIDI clip", A::InsertMidi),
                MenuItem::new(
                    format!("Insert MIDI capture ({})", self.midi_capture.note_count()),
                    A::InsertCapture,
                )
                .enabled(self.midi_capture.has_notes()),
            ];
        };
        let Some(props) = self.active_clip_props(kind) else {
            return Vec::new();
        };
        let (audio_ids, midi_ids) = self.collect_active_clip_ids(kind);
        let selection_count = audio_ids.len() + midi_ids.len();
        let any_locked = self.selection_is_locked(&audio_ids, &midi_ids);
        let back = MenuItem::new("‹ Back", A::Page(MenuPage::Main));
        match menu.page {
            MenuPage::Route => {
                let selected = self
                    .timeline
                    .midi_clip
                    .as_ref()
                    .and_then(|clip| clip.hilo_target);
                let mut items = vec![
                    back,
                    MenuItem::new("Lane output", A::RouteMidi(None)).checked(selected.is_none()),
                ];
                for (index, group) in self
                    .tracks
                    .iter()
                    .enumerate()
                    .filter(|(_, track)| track.hilo.is_some())
                {
                    items.push(
                        MenuItem::new(
                            format!("{} · {}", index + 1, group.name),
                            A::RouteMidi(Some(group.id)),
                        )
                        .checked(selected == Some(group.id)),
                    );
                }
                items
            }
            MenuPage::Rename => vec![
                MenuItem::new("Save name · Enter", A::Rename)
                    .enabled(!menu.rename.trim().is_empty()),
                MenuItem::new("Cancel · Esc", A::Page(MenuPage::Main)),
            ],
            MenuPage::Gain => vec![
                back,
                MenuItem::new("Decrease 3 dB", A::Gain(Some(-3.0)))
                    .enabled(selection_count > 1 || props.gain_db > -24.0),
                MenuItem::new("Reset to 0 dB", A::Gain(None)),
                MenuItem::new("Increase 3 dB", A::Gain(Some(3.0)))
                    .enabled(selection_count > 1 || props.gain_db < 12.0),
            ],
            MenuPage::Main => {
                let mut items = Vec::new();
                let drum = (kind == DragKind::Midi)
                    .then(|| {
                        self.timeline
                            .midi_clip
                            .as_ref()
                            .filter(|clip| self.clip_routes_to_drums(clip))
                            .and_then(|clip| clip.drum_target)
                    })
                    .flatten();
                if kind == DragKind::Audio {
                    items.push(MenuItem::new(self.tr("audio.edit"), A::EditAudio));
                    if let Some(active_audio) = self.timeline.active_audio() {
                        if let Some((_, linked)) =
                            self.timeline.overlapping_audio_partner(active_audio.id)
                        {
                            items.push(
                                MenuItem::new(
                                    if linked {
                                        "Remove crossfade"
                                    } else {
                                        "Create crossfade"
                                    },
                                    A::ToggleCrossfade,
                                )
                                .checked(linked)
                                .enabled(!props.locked),
                            );
                        }
                        if active_audio
                            .processing
                            .edit
                            .fades
                            .iter()
                            .any(|f| f.active())
                        {
                            items.push(
                                MenuItem::new("Remove Fade In / Out", A::ClearFades)
                                    .enabled(!props.locked),
                            );
                        }
                    }
                    items.push(MenuItem::new(self.stems_button(), A::SeparateStems));
                    items.push(
                        MenuItem::new("Audio → MIDI (Polyphonic)", A::AudioToMidi)
                            .enabled(self.audio_to_midi_task.is_none()),
                    );
                    for (key, focus) in [
                        ("groove.extract_audio", Focus::Kit),
                        ("groove.hats_extract", Focus::Hats),
                        ("groove.kick_extract", Focus::Kick),
                        ("groove.snare_extract", Focus::Snare),
                    ] {
                        items.push(
                            MenuItem::new(self.tr(key), A::AudioGroove(focus))
                                .enabled(self.piano_roll.groove.job.is_none()),
                        );
                    }
                    items.push(MenuItem::new("Send to Hay Sampler", A::SendToSampler));
                    items.push(
                        MenuItem::new("Reverse by chords…", A::ReverseChords)
                            .enabled(!props.locked),
                    );
                }
                if kind == DragKind::Midi {
                    items.push(MenuItem::new("Edit in Piano Roll", A::EditMidi));
                    items.push(
                        MenuItem::new(self.tr("quantize.clip"), A::QuantizeMidi).enabled(
                            !props.locked
                                && selection_count <= 1
                                && self
                                    .timeline
                                    .midi_clip
                                    .as_ref()
                                    .is_some_and(|c| !c.notes().is_empty()),
                        ),
                    );
                    items.push(
                        MenuItem::new("Bounce to Audio (WAV) · Ctrl+B", A::Bounce)
                            .enabled(self.export_job.is_none()),
                    );
                    items.push(
                        MenuItem::new("Bounce → Hay Sampler", A::SendToSampler)
                            .enabled(self.export_job.is_none()),
                    );
                    items.push(MenuItem::new("Export MIDI (.mid)…", A::ExportMidi));
                    let destination = self
                        .timeline
                        .midi_clip
                        .as_ref()
                        .and_then(|clip| clip.hilo_target)
                        .and_then(|id| self.tracks.iter().find(|track| track.id == id));
                    if let Some(target) = drum {
                        items.push(MenuItem::new(
                            if target.linked {
                                "Open in Drums (Stepper/MPC · Linked)"
                            } else {
                                "Open in Drums (Stepper/MPC · Local)"
                            },
                            A::OpenInDrums,
                        ));
                    } else {
                        items.push(
                            MenuItem::new("Sync MIDI → Drums & Arr", A::SendMidiToDrums)
                                .enabled(!self.pattern_editor.session.kit.pieces.is_empty()),
                        );
                        items.push(MenuItem::new(
                            format!(
                                "MIDI output · {}  ›",
                                destination.map_or("Lane", |track| track.name.as_ref())
                            ),
                            A::Page(MenuPage::Route),
                        ));
                    }
                    items.push(
                        MenuItem::new(
                            format!("Materialize · {} MIDI", self.timeline.selected_midi.len()),
                            A::Materialize,
                        )
                        .enabled(!self.timeline.selected_midi.is_empty()),
                    );
                }
                let duplicate_label = if selection_count > 1 {
                    format!("Duplicate {selection_count} clips · Ctrl+D")
                } else {
                    "Duplicate after · Ctrl+D".into()
                };
                let delete_label = if selection_count > 1 {
                    format!("Delete {selection_count} clips")
                } else {
                    "Delete clip".into()
                };
                let gain_enabled = !audio_ids.is_empty()
                    || drum.is_none()
                    || midi_ids.iter().any(|id| {
                        self.timeline
                            .midi_clips()
                            .any(|clip| clip.id == *id && !self.clip_routes_to_drums(clip))
                    });
                items.extend([
                    MenuItem::new("Copy selection · Ctrl+C", A::Copy).separated(),
                    MenuItem::new("Cut selection · Ctrl+X", A::Cut).enabled(!any_locked),
                    MenuItem::new("Rename…", A::Page(MenuPage::Rename)),
                    MenuItem::new(duplicate_label, A::Duplicate).enabled(!any_locked),
                    MenuItem::new("Consolidate · Ctrl+J", A::Consolidate),
                    MenuItem::new("Split at cursor", A::Split).enabled(
                        self.timeline
                            .can_split_clips(&audio_ids, &midi_ids, menu.beat),
                    ),
                    MenuItem::new("Restore trim", A::RestoreTrim)
                        .enabled(self.timeline.has_trimmed_clips(&audio_ids, &midi_ids)),
                    MenuItem::new("Mute", A::Mute)
                        .checked(props.muted)
                        .separated(),
                    MenuItem::new("Loop", A::Loop).checked(props.looped),
                    MenuItem::new("Lock position and size", A::Lock).checked(props.locked),
                    MenuItem::new(
                        format!("Gain · {:+.1} dB  ›", props.gain_db),
                        A::Page(MenuPage::Gain),
                    )
                    .enabled(gain_enabled),
                    MenuItem::new("Move to previous track", A::Move(-1))
                        .enabled(self.timeline.can_shift_clips_track(
                            &audio_ids,
                            &midi_ids,
                            &self.tracks,
                            -1,
                        ))
                        .separated(),
                    MenuItem::new("Move to next track", A::Move(1)).enabled(
                        self.timeline
                            .can_shift_clips_track(&audio_ids, &midi_ids, &self.tracks, 1),
                    ),
                ]);
                let selection_tracks = self
                    .timeline
                    .audio_clips()
                    .filter(|c| audio_ids.contains(&c.id))
                    .map(|c| c.track)
                    .chain(
                        self.timeline
                            .midi_clips()
                            .filter(|c| midi_ids.contains(&c.id))
                            .map(|c| c.track),
                    );
                let in_group = selection_tracks
                    .clone()
                    .any(|idx| self.tracks.get(idx).and_then(|t| t.parent).is_some());
                if in_group {
                    items.push(
                        MenuItem::new("Remove from group", A::ExtractFromGroup)
                            .enabled(!any_locked),
                    );
                }
                let in_z_track = self.timeline.layout.as_ref().is_some_and(|layout| {
                    selection_tracks.clone().any(|idx| layout.has_z_layers(idx))
                });
                if in_z_track {
                    items.push(
                        MenuItem::new("Separate to new track (exit Z)", A::SeparateToNewTrack)
                            .enabled(!any_locked),
                    );
                }
                items.push(
                    MenuItem::new(delete_label, A::Delete)
                        .enabled(!any_locked)
                        .separated(),
                );
                items.push(
                    MenuItem::new("Track color", A::Color(None))
                        .checked(props.color_index.is_none())
                        .separated(),
                );
                for index in 0..self.ds.clip_palette().len() {
                    items.push(
                        MenuItem::new("", A::Color(Some(index as u8)))
                            .checked(props.color_index == Some(index as u8)),
                    );
                }
                items
            }
        }
    }
}
