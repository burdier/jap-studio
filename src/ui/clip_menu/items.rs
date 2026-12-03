//! The same list drives mouse, keyboard, and disabled states.
use super::{ClipAction as A, MenuItem, MenuPage};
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
                    MenuItem::new("Lane output", A::RouteMidi(None))
                        .checked(selected.is_none()),
                ];
                for (index, group) in self
                    .tracks
                    .iter()
                    .enumerate()
                    .filter(|(_, track)| track.hilo.is_some())
                {
                    items.push(
                        MenuItem::new(
                            format!("Thread {} · {}", index + 1, group.name),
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
                MenuItem::new("Decrease 3 dB", A::Gain(Some(-3.0))).enabled(props.gain_db > -24.0),
                MenuItem::new("Reset to 0 dB", A::Gain(None)),
                MenuItem::new("Increase 3 dB", A::Gain(Some(3.0))).enabled(props.gain_db < 12.0),
            ],
            MenuPage::Main => {
                let mut items = Vec::new();
                let drum = (kind == DragKind::Midi)
                    .then(|| {
                        self.timeline
                            .midi_clip
                            .as_ref()
                            .and_then(|clip| clip.drum_target)
                    })
                    .flatten();
                if kind == DragKind::Audio {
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
                    items.push(
                        MenuItem::new("Audio → MIDI (Polyphonic)", A::AudioToMidi)
                            .enabled(self.audio_to_midi_task.is_none()),
                    );
                    items.push(MenuItem::new("Send to Hay Sampler", A::SendToSampler));
                    items.push(
                        MenuItem::new("Reverse by chords…", A::ReverseChords)
                            .enabled(!props.locked),
                    );
                }
                if kind == DragKind::Midi {
                    items.push(MenuItem::new("Edit in Piano Roll", A::EditMidi));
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
                        items.push(
                            MenuItem::new(
                                if target.linked {
                                    "Drums Latex · Linked"
                                } else {
                                    "Drums Latex · Local"
                                },
                                A::Page(MenuPage::Route),
                            )
                            .enabled(false),
                        );
                    } else {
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
                items.extend([
                    MenuItem::new("Copy selection · Ctrl+C", A::Copy).separated(),
                    MenuItem::new("Cut selection · Ctrl+X", A::Cut),
                    MenuItem::new("Rename…", A::Page(MenuPage::Rename)),
                    MenuItem::new("Duplicate after · Ctrl+D", A::Duplicate),
                    MenuItem::new("Consolidate · Ctrl+J", A::Consolidate),
                    MenuItem::new("Split at cursor", A::Split)
                        .enabled(!props.locked && self.timeline.can_split_clip(kind, menu.beat)),
                    MenuItem::new("Restore trim", A::RestoreTrim).enabled(
                        !props.locked
                            && self
                                .timeline
                                .clip_extent(kind)
                                .is_some_and(|(_, _, _, trimmed)| trimmed),
                    ),
                    MenuItem::new("Mute", A::Mute)
                        .checked(props.muted)
                        .separated(),
                    MenuItem::new("Loop", A::Loop).checked(props.looped),
                    MenuItem::new("Lock position and size", A::Lock).checked(props.locked),
                    MenuItem::new(
                        format!("Gain · {:+.1} dB  ›", props.gain_db),
                        A::Page(MenuPage::Gain),
                    )
                    .enabled(drum.is_none()),
                    MenuItem::new("Move to previous track", A::Move(-1))
                        .enabled(!props.locked && menu.track > 0)
                        .separated(),
                    MenuItem::new("Move to next track", A::Move(1))
                        .enabled(!props.locked && menu.track + 1 < self.tracks.len()),
                ]);
                if self.tracks.get(menu.track).and_then(|t| t.parent).is_some() {
                    items.push(
                        MenuItem::new("Remove from group", A::ExtractFromGroup)
                            .enabled(!props.locked),
                    );
                }
                let in_z_track = self
                    .timeline
                    .layout
                    .as_ref()
                    .is_some_and(|layout| layout.has_z_layers(menu.track));
                if in_z_track {
                    items.push(
                        MenuItem::new("Separate to new track (exit Z)", A::SeparateToNewTrack)
                            .enabled(!props.locked),
                    );
                }
                items.push(MenuItem::new("Delete clip", A::Delete).separated());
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
