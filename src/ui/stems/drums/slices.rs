//! Place existing slice boundaries at the edit cursor without transcribing
//! the sample, re-slicing it, or replacing clips already on the track.
use crate::{audio::sampler::chop_bounds, ui::DawApp};
use elevate::{
    devices::sampler::{TUNE, chop::LIMIT},
    musical::{
        clip::MidiClip,
        model::{InstrumentId, Pattern},
        time::{PPQ, Tempo, Tick},
    },
};
use gpui::Context;

fn slice_pattern(
    edges: &[usize],
    rate: u32,
    tempo: Tempo,
    semitones: f32,
    first_key: u8,
    id: InstrumentId,
) -> Result<Pattern, String> {
    if !(2..=LIMIT + 1).contains(&edges.len())
        || usize::from(first_key) + edges.len() - 1 > 128
        || rate == 0
        || !semitones.is_finite()
    {
        return Err("Invalid Hay Chop slice map".into());
    }
    let speed = 2_f64.powf(f64::from(semitones) / 12.);
    let scale = tempo.beats_per_second() * PPQ as f64 / (speed * f64::from(rate));
    // Round absolute offsets once so small errors cannot accumulate across pads.
    let tick = |frame: usize| (frame.saturating_sub(edges[0]) as f64 * scale).round() as i64;
    let length = tick(edges[edges.len() - 1]);
    let mut pattern = Pattern::new(Tick(length)).map_err(|e| e.to_string())?;
    for (i, w) in edges.windows(2).enumerate() {
        let start = tick(w[0]);
        let end = tick(w[1]);
        if end <= start {
            return Err(format!("Slice {} is shorter than a MIDI tick", i + 1));
        }
        // Existing samples retain their own dynamics at full SFZ velocity.
        pattern
            .add_note(id, Tick(start), Tick(end - start), first_key + i as u8, 127)
            .map_err(|e| e.to_string())?;
    }
    Ok(pattern)
}

impl DawApp {
    pub(in crate::ui) fn chop_slices_to_midi(&mut self, cx: &mut Context<Self>) {
        self.status_message = match self.current_slice_clip() {
            Ok(clip) => {
                let count = clip.pattern.notes().len();
                let track = clip.track;
                self.timeline.clear_pointer_selection();
                self.timeline.insert_midi_clip(clip);
                self.select_track(track, false, false);
                self.publish_clip_edit();
                self.show_selected_editor(crate::ui::timeline::DragKind::Midi);
                self.refresh_project_dirty();
                self.commit_history_now("Hay Chop slices to MIDI");
                format!("Hay Chop · {count} slices placed at the edit cursor")
            }
            Err(reason) => reason,
        };
        cx.notify();
    }

    fn current_slice_clip(&self) -> Result<MidiClip, String> {
        let track = self.sampler_track().ok_or("Select a Hay Chop track")?;
        if self.sampler_ui.busy {
            return Err("Wait for Hay Chop to finish loading".into());
        }
        if !self.track_accepts_clips(track)
            || self.frozen_tracks.contains_key(&self.tracks[track].id)
        {
            return Err("Choose an editable Hay Chop track".into());
        }
        let params = &self.sampler.params;
        let slice = params.slices().ok_or("Select Slice in Hay Chop")?;
        let asset = self
            .sampler
            .asset
            .as_ref()
            .ok_or("Load a sample in Hay Chop")?;
        let edges = chop_bounds(asset, params);
        let pattern = slice_pattern(
            &edges,
            asset.file.sample_rate,
            self.timeline.tempo,
            params.get(TUNE),
            slice.first_key,
            self.active_sampler_id,
        )?;
        let start = self.timeline.edit_beat();
        let clip = MidiClip::new(
            format!("{} · Slices", asset.file.name),
            track,
            start,
            pattern,
        );
        if self.timeline.midi_clips().any(|other| {
            other.track == track && other.start_beat < clip.end_beat() && start < other.end_beat()
        }) {
            return Err("Move the edit cursor to an empty part of the Hay Chop track".into());
        }
        Ok(clip)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trimmed_slice_map_is_relative_to_trim_and_follows_tuning() {
        let id = InstrumentId(5);
        let pattern = slice_pattern(
            &[12_000, 24_000, 60_000],
            48_000,
            Tempo::default(),
            12.,
            48,
            id,
        )
        .unwrap();
        assert_eq!(pattern.length(), Tick(PPQ));
        let notes = pattern.notes();
        assert_eq!(notes.len(), 2);
        assert_eq!(
            (notes[0].start, notes[0].duration),
            (Tick(0), Tick(PPQ / 4))
        );
        assert_eq!(
            (notes[1].start, notes[1].duration),
            (Tick(PPQ / 4), Tick(PPQ * 3 / 4))
        );
        assert_eq!((notes[0].pitch, notes[1].pitch), (48, 49));
        assert!(
            notes
                .iter()
                .all(|n| n.instrument == id && n.velocity == 127)
        );
    }

    #[test]
    fn invalid_or_subtick_edges_never_produce_a_partial_clip() {
        for edges in [&[][..], &[0, 640, 641, 4096], &[32, 65536, 32000]] {
            assert!(
                slice_pattern(edges, 48_000, Tempo::default(), 0., 36, InstrumentId(1)).is_err()
            );
        }
    }
}
