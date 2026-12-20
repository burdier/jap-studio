//! MIDI properties validated before modifying the clip or its preferences.
use crate::ui::DawApp;
use elevate::musical::{grid::NoteGrid, time::Tick};

impl DawApp {
    pub(super) fn toggle_roll_clip_property(&mut self, loop_property: bool) {
        let Some(clip) = self.timeline.midi_clip.as_ref() else {
            return;
        };
        if clip.props.locked {
            self.piano_roll.hint = "Clip locked".into();
            return;
        }
        if let Some(clip) = self.timeline.midi_clip.as_mut() {
            if loop_property {
                clip.props.looped = !clip.props.looped;
            } else {
                clip.props.muted = !clip.props.muted;
            }
        }
        self.publish_clip_edit();
        self.commit_history_now("MIDI clip property");
        self.piano_roll.hint = "Property applied live".into();
    }

    pub(super) fn apply_roll_parameter(
        &mut self,
        name: &str,
        args: &[String],
    ) -> Result<(), String> {
        let spec = elevate::actions::find(name).ok_or("Unknown action")?;
        if args.len() != 1 {
            return Err(format!("Usage: {name} <{}>", spec.parameters[0].label));
        }
        spec.parameters[0].parse(&args[0])?;
        let value = args[0].trim();
        if let Some(field) = elevate::musical::motion::Field::from_command(name) {
            let id = self
                .timeline
                .midi_clip
                .as_ref()
                .ok_or("Select a MIDI clip")?
                .id;
            let amount = value
                .parse::<u8>()
                .map_err(|_| "Invalid dynamics percentage")?;
            return self.change_dynamics(
                id,
                field,
                elevate::musical::motion::Amount::new(amount),
                false,
            );
        }
        match name {
            "midi.clip.channel" | "midi.clip.rename" => {
                let clip = self
                    .timeline
                    .midi_clip
                    .as_ref()
                    .ok_or("Select a MIDI clip")?;
                if clip.props.locked {
                    return Err("Clip locked".into());
                }
                if name == "midi.clip.channel" {
                    let channel = value.parse().map_err(|_| "Invalid MIDI channel")?;
                    if let Some(clip) = self.timeline.midi_clip.as_mut() {
                        clip.channel = channel;
                    }
                    self.publish_clip_edit();
                } else if let Some(clip) = self.timeline.midi_clip.as_mut() {
                    clip.name = value.to_string();
                }
            }
            "midi.clip.length" => {
                let bars: f64 = value
                    .replace(',', ".")
                    .parse()
                    .map_err(|_| "Invalid length")?;
                self.resize_roll_pattern(Tick(
                    (bars * self.timeline.meter.ticks_per_bar() as f64).round() as i64,
                ))?;
            }
            "midi.draw.length" => {
                self.piano_roll.draw_length =
                    NoteGrid::new(value.parse().map_err(|_| "Invalid note value")?)?
            }
            "midi.humanize.amount" => {
                self.piano_roll.humanize_amount = value.parse().map_err(|_| "Invalid percentage")?
            }
            "midi.scale.root" => {
                self.piano_roll.scale_root =
                    parse_root(value).ok_or("Invalid root; use C, C#, Db… B")?
            }
            "midi.scale.mode" => {
                self.piano_roll.scale_minor = match value.to_lowercase().as_str() {
                    "minor" | "menor" => true,
                    "major" | "mayor" => false,
                    _ => return Err("Invalid scale; use major or minor".into()),
                }
            }
            _ => return Err("Unknown parameter".into()),
        }
        Ok(())
    }

    fn resize_roll_pattern(&mut self, length: Tick) -> Result<(), String> {
        let clip = self
            .timeline
            .midi_clip
            .as_ref()
            .ok_or("Select a MIDI clip")?;
        if clip.props.locked {
            return Err("Clip locked".into());
        }
        if self.piano_roll.drag.is_some() {
            return Err("Finish dragging before changing the length".into());
        }
        let mut pattern = clip.pattern.clone();
        pattern.resize(length).map_err(|error| error.to_string())?;
        let beats = length.0 as f64 / elevate::musical::time::PPQ as f64;
        if clip.trim_start >= beats {
            return Err("Length must exceed the trim start".into());
        }
        let clip = self
            .timeline
            .midi_clip
            .as_mut()
            .ok_or("Select a MIDI clip")?;
        clip.replace_pattern(pattern);
        if let Some(trim) = &mut clip.trim_len {
            *trim = trim.min(beats - clip.trim_start);
        }
        self.publish_clip_edit();
        self.commit_history_now("Resize MIDI clip");
        let cursor = self.piano_roll.cursor;
        self.set_roll_cursor(cursor);
        let viewport = &mut self.piano_roll.viewport;
        viewport.first_beat = viewport
            .first_beat
            .min((beats - beats / viewport.zoom).max(0.0));
        Ok(())
    }
}

pub(super) fn parse_root(value: &str) -> Option<u8> {
    match value
        .to_uppercase()
        .replace('♯', "#")
        .replace('♭', "B")
        .as_str()
    {
        "C" | "B#" => Some(0),
        "C#" | "DB" => Some(1),
        "D" => Some(2),
        "D#" | "EB" => Some(3),
        "E" | "FB" => Some(4),
        "F" | "E#" => Some(5),
        "F#" | "GB" => Some(6),
        "G" => Some(7),
        "G#" | "AB" => Some(8),
        "A" => Some(9),
        "A#" | "BB" => Some(10),
        "B" | "CB" => Some(11),
        _ => None,
    }
}
