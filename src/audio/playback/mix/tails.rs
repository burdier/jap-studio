//! Transport and automatic export share the same one-shot completion check.
use super::{Mix, PreparedDrums};

impl Mix {
    pub fn has_one_shot_tail(&self) -> bool {
        self.drums
            .as_ref()
            .is_some_and(PreparedDrums::has_one_shot_tail)
            || self.tracks.iter().any(|track| {
                track.retirement.remaining().is_none()
                    && track
                        .midi
                        .as_ref()
                        .is_some_and(|voice| voice.has_sampler_tail())
            })
    }

    pub fn content_end(&self) -> u64 {
        self.score.before_hay_tail
    }

    pub fn finish_input(&mut self) {
        for track in &mut self.tracks {
            if let Some(voice) = &mut track.midi {
                voice.finish_input();
            }
        }
        if let Some(drums) = &mut self.drums {
            drums.finish_input();
        }
    }

    pub(in crate::audio::playback) fn stop_transport(&mut self, at: u64) -> u64 {
        self.stopped_at = Some(at);
        self.finish_input();
        let instrument_tail = self
            .vsts
            .iter()
            .map(|vst| vst.tail_frames)
            .chain(
                self.tracks
                    .iter()
                    .filter_map(|t| t.midi.as_ref())
                    .map(|v| v.lab_tail_frames()),
            )
            .max()
            .unwrap_or(0);
        let fx_tail = self
            .tracks
            .iter()
            .map(|track| {
                track.control.fx.tail_frames().saturating_add(
                    track
                        .control
                        .parent
                        .map_or(0, |parent| self.tracks[parent].control.fx.tail_frames()),
                )
            })
            .max()
            .unwrap_or(0);
        let return_tail = self
            .return_order
            .iter()
            .map(|&index| self.tracks[index].control.fx.tail_frames())
            .max()
            .unwrap_or(0);
        instrument_tail
            .saturating_add(fx_tail)
            .saturating_add(return_tail)
            .saturating_add(self.delays.read(|delays| delays.longest))
    }
}
