//! Visual interpolation; never writes engine position, events, or timing.
use elevate::musical::{
    clip::MidiClip,
    time::{PPQ, Tick},
};
use std::time::Instant;

pub(super) struct VisualTransport {
    frame_at: Instant,
    sample_at: Instant,
    sample: Option<f64>,
    playhead: Option<f64>,
    cursor: f64,
}
impl Default for VisualTransport {
    fn default() -> Self {
        let now = Instant::now();
        Self {
            frame_at: now,
            sample_at: now,
            sample: None,
            playhead: None,
            cursor: 0.0,
        }
    }
}
impl VisualTransport {
    pub fn advance(
        &mut self,
        raw: Option<f64>,
        cursor: f64,
        beats_per_second: f64,
        pixels_per_beat: f64,
    ) -> bool {
        let now = Instant::now();
        let elapsed = now.duration_since(self.frame_at).as_secs_f64();
        self.frame_at = now;
        // The chosen position is immediate for playback; only the visual cursor converges.
        let distance = cursor - self.cursor;
        let pending = distance.abs() * pixels_per_beat > 0.2;
        if pending {
            let dt = elapsed.min(1.0 / 30.0);
            self.cursor += distance * (1.0 - (-dt / 0.025).exp());
        } else {
            self.cursor = cursor;
        }
        let Some(raw) = raw.filter(|beat| beat.is_finite()) else {
            self.sample = None;
            self.playhead = None;
            return pending;
        };
        let discontinuity = self.sample.is_none_or(|previous| {
            raw < previous || raw - previous > beats_per_second * elapsed.max(0.1) + 0.25
        }) || elapsed > 0.25;
        if self.sample != Some(raw) {
            self.sample = Some(raw);
            self.sample_at = now;
        }
        // Bounded: if audio stops publishing frames, drawing stops too.
        let predicted =
            raw + now.duration_since(self.sample_at).as_secs_f64().min(0.08) * beats_per_second;
        self.playhead = Some(if discontinuity {
            raw
        } else {
            let advanced = self.playhead.unwrap_or(raw) + elapsed.min(0.05) * beats_per_second;
            let corrected = advanced + (predicted - advanced) * (1.0 - (-elapsed / 0.045).exp());
            corrected.clamp(raw, raw + beats_per_second * 0.08)
        });
        pending
    }
    pub fn playhead(&self, raw: Option<f64>) -> Option<f64> {
        raw.and(self.playhead).or(raw)
    }
    pub fn cursor(&self) -> f64 {
        self.cursor
    }
}

impl super::Timeline {
    pub(crate) fn advance_visual_transport(&mut self) -> bool {
        self.visual_transport.advance(
            self.playhead,
            self.edit_beat,
            self.tempo.beats_per_second(),
            self.viewport.pixels_per_beat,
        )
    }
    pub(crate) fn visual_playhead(&self) -> Option<f64> {
        self.visual_transport.playhead(self.playhead)
    }
    /// Maps an Arrangement beat to this MIDI clip's source beat (`0.0..=pattern_beats()`),
    /// clamping out-of-range beats and wrapping repeated loop cycles.
    pub(crate) fn clip_source_beat(clip: &MidiClip, beat: f64) -> f64 {
        let max_beat = clip.pattern_beats();
        let rel = (beat - clip.start_beat).max(0.0);
        let cycle = clip.cycle_beats();
        let source = if clip.props.looped && cycle > 1e-9 && beat < clip.end_beat() {
            clip.trim_start + (rel % cycle)
        } else {
            clip.trim_start + rel
        };
        source.clamp(0.0, max_beat)
    }

    /// Maps a Piano Roll source beat back to an Arrangement beat, preserving the active loop
    /// cycle when `reference_beat` is already inside a later repetition of `clip`.
    pub(crate) fn clip_arrangement_beat(
        clip: &MidiClip,
        source_beat: f64,
        reference_beat: f64,
    ) -> f64 {
        let rel = (source_beat - clip.trim_start).max(0.0);
        let cycle = clip.cycle_beats();
        let cycle_offset = if clip.props.looped
            && cycle > 1e-9
            && reference_beat >= clip.start_beat
            && reference_beat < clip.end_beat()
        {
            let cycle_index = ((reference_beat - clip.start_beat) / cycle)
                .floor()
                .max(0.0);
            if cycle_index * cycle + rel <= clip.duration_beats() + 1e-6 {
                cycle_index * cycle
            } else {
                0.0
            }
        } else {
            0.0
        };
        (clip.start_beat + cycle_offset + rel).max(0.0)
    }

    /// Clamped Piano Roll cursor tick corresponding to the current Timeline edit beat.
    pub(crate) fn clip_cursor_tick(&self, clip: &MidiClip) -> Tick {
        let source_beat = Self::clip_source_beat(clip, self.edit_beat);
        let max_tick = (clip.pattern.length().0 - 1).max(0);
        Tick(((source_beat * PPQ as f64).round() as i64).clamp(0, max_tick))
    }

    /// Converts the Arrangement position to MIDI source time.
    pub(crate) fn clip_visual_playhead(&self, clip: &MidiClip) -> Option<f64> {
        let beat = self.visual_playhead()?;
        (clip.start_beat..clip.end_beat())
            .contains(&beat)
            .then(|| Self::clip_source_beat(clip, beat))
    }
    pub(crate) fn visual_edit_beat(&self) -> f64 {
        self.visual_transport.cursor()
    }
}
