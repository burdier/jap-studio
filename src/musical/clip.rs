//! `MidiClip` component and MIDI capture recorder/buffer (`MidiCapture`).
//! No GPUI, CPAL, or audio engines: maps what is played from the controller
//! into `NoteEvent` ticks (`Pattern`) to insert onto a lane and play back.
mod member;
use super::{
    arp::{ArpSpec, arpeggiate_pattern},
    drums::{DrumClipTarget, DrumSession, piece_pattern},
    midi::MidiMessage,
    model::{InstrumentId, NoteEvent, Pattern},
    time::{Meter, PPQ, Tick},
    track::{Track, TrackId},
};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};

/// Instance identity during the session; cloning for rendering preserves the ID.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ClipId(u64);
static NEXT_CLIP_ID: AtomicU64 = AtomicU64::new(1);

impl ClipId {
    pub fn fresh() -> Self {
        loop {
            let id = NEXT_CLIP_ID.fetch_add(1, Ordering::Relaxed);
            if super::edit_ids::accepts(id) {
                return Self(id);
            }
        }
    }

    pub fn value(self) -> u64 {
        self.0
    }

    pub fn next_id() -> u64 {
        NEXT_CLIP_ID.load(Ordering::Relaxed)
    }

    pub fn reserve_next_id(next: u64) -> Result<(), String> {
        if next == 0 || next > i64::MAX as u64 {
            return Err("Invalid next clip ID".into());
        }
        NEXT_CLIP_ID.fetch_max(next, Ordering::Relaxed);
        Ok(())
    }

    /// Restores a persisted identity while preventing future insertions from reusing it.
    pub fn restore(value: u64) -> Result<Self, String> {
        if value == 0 || value >= i64::MAX as u64 {
            return Err("Invalid clip ID".into());
        }
        NEXT_CLIP_ID.fetch_max(value + 1, Ordering::Relaxed);
        Ok(Self(value))
    }
}

/// Individual per-clip properties (REAPER Media Item style).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClipProps {
    pub takes: Option<super::takes::Takes>,
    pub muted: bool,
    pub locked: bool,
    pub looped: bool,
    pub gain_db: f32,
    pub pitch_semitones: i8,
    pub color_index: Option<u8>,
}

impl Default for ClipProps {
    fn default() -> Self {
        Self {
            takes: None,
            muted: false,
            locked: false,
            looped: false,
            gain_db: 0.0,
            pitch_semitones: 0,
            color_index: None,
        }
    }
}

impl ClipProps {
    pub fn gain_linear(self) -> f32 {
        if self.muted {
            0.0
        } else {
            10.0_f32.powf(self.gain_db / 20.0)
        }
    }
}

/// MIDI clip component placed on an Arrangement lane.
/// Advanced editing features (piano roll, split, internal loop) will arrive in
/// later stages; this first stage stores the mapped `Pattern` and its position.
#[derive(Debug, Clone, PartialEq)]
pub struct MidiClip {
    pub id: ClipId,
    pub name: String,
    pub track: usize,
    /// Explicit musical destination; the visual lane remains `track`.
    /// `None` uses the lane's instrument or its own header's Thread.
    pub hilo_target: Option<TrackId>,
    /// Position and trims belong to this occurrence, identified by `id`.
    pub drum_target: Option<DrumClipTarget>,
    pub start_beat: f64,
    pub pattern: Pattern,
    /// Clip output channel, numbered 1–16.
    pub channel: u8,
    pub props: ClipProps,
    pub muted_notes: HashSet<super::model::NoteId>,
    /// Non-destructive trim: pattern beats skipped at the start.
    pub trim_start: f64,
    /// Non-destructive trim: visible beats; `None` = until the end of the pattern.
    pub trim_len: Option<f64>,
    /// Non-destructive arpeggiator: reads `pattern` at playback without altering source notes.
    pub arp: Option<ArpSpec>,
    /// Playback-only chord velocity blend, independent of the source notes.
    pub chord_accent: super::chord_accent::ChordAccent,
    /// Per-clip phrasing and voice balance. Zero preserves the original performance.
    pub motion: super::motion::Motion,
    pub operators: super::operators::Operators,
    pub groove: Option<super::groove::Groove>,
    /// Engraving preferences only. Never part of the sounding pattern.
    pub score_setup: super::notation::ScoreSetup,
}

impl MidiClip {
    pub fn new(name: impl Into<String>, track: usize, start_beat: f64, pattern: Pattern) -> Self {
        Self {
            id: ClipId::fresh(),
            name: name.into(),
            track,
            hilo_target: None,
            drum_target: None,
            start_beat: start_beat.max(0.0),
            pattern,
            channel: 1,
            props: ClipProps::default(),
            muted_notes: HashSet::new(),
            trim_start: 0.0,
            trim_len: None,
            arp: None,
            chord_accent: Default::default(),
            motion: Default::default(),
            operators: Default::default(),
            groove: None,
            score_setup: Default::default(),
        }
    }

    /// Editable copy with a new identity; not to be confused with a render snapshot.
    pub fn duplicate(&self) -> Self {
        let mut copy = self.clone();
        copy.id = ClipId::fresh();
        copy
    }

    /// A header clip uses that Thread by default; an explicit destination
    /// allows routing clips from any other lane without moving them.
    pub fn targets_hilo(&self, group_index: usize, group: TrackId) -> bool {
        self.drum_target.is_none()
            && (self.hilo_target == Some(group)
                || (self.hilo_target.is_none() && self.track == group_index))
    }

    pub fn refresh_drum_link(&mut self, session: &DrumSession) -> Result<(), String> {
        if let Some(target) = self.drum_target
            && let Some(source) = target.resolve(session)?
        {
            let swung = source.swung_notes()?;
            self.pattern = piece_pattern(&swung, target.piece)?;
        }
        Ok(())
    }

    /// Commits a note change with the same IDs and detaches only this clip.
    pub fn replace_pattern(&mut self, mut pattern: Pattern) {
        if let Some(target) = self.drum_target {
            for note in &mut pattern.notes {
                note.instrument = target.piece;
            }
        }
        if self.pattern != pattern {
            self.detach_drum_link();
        }
        self.pattern = pattern;
    }

    /// The link requires comparing the result so it is preserved when no changes occurred.
    pub fn edit_pattern<R>(&mut self, edit: impl FnOnce(&mut Pattern) -> R) -> R {
        if self.drum_target.is_some() {
            let mut pattern = self.pattern.clone();
            let result = edit(&mut pattern);
            self.replace_pattern(pattern);
            result
        } else {
            edit(&mut self.pattern)
        }
    }

    pub fn detach_drum_link(&mut self) {
        if let Some(target) = &mut self.drum_target {
            target.linked = false;
        }
    }

    /// Only clips residing on a pure drum track route to the global drum engine.
    pub fn routes_to_drums(&self, tracks: &[Track]) -> bool {
        self.drum_target.is_some() && tracks.get(self.track).is_some_and(Track::is_pure_drum)
    }

    pub fn clear_non_drum_target(&mut self, tracks: &[Track]) -> bool {
        if self.drum_target.is_some() && !self.routes_to_drums(tracks) {
            self.drum_target = None;
            true
        } else {
            false
        }
    }

    /// Full length of the pattern, without trimming.
    pub fn pattern_beats(&self) -> f64 {
        self.pattern.length().0 as f64 / PPQ as f64
    }

    /// Length of one unlooped cycle (pattern minus initial trim).
    pub fn cycle_beats(&self) -> f64 {
        (self.pattern_beats() - self.trim_start).max(0.0)
    }

    /// Visible length in the Arrangement (trimmed or looped pattern).
    pub fn duration_beats(&self) -> f64 {
        let available = self.cycle_beats();
        if self.props.looped {
            self.trim_len.unwrap_or(available).max(0.0)
        } else {
            self.trim_len.map_or(available, |len| len.min(available))
        }
    }

    /// Pattern to play back: visible window (looped/arpeggiated if active), without modifying the original.
    pub fn playback_pattern(&self) -> Pattern {
        if self.operators.result(self).is_some() {
            let mut rendered = self.clone();
            if rendered.print_operators().is_ok() {
                return rendered.playback_pattern();
            }
        }
        // Score attacks before trimming or looping. Sustains cut at the same
        // window edge must not become a new chord.
        let source = self.performance_source();
        let needs_loop = self.props.looped && self.duration_beats() > self.cycle_beats() + 1e-6;
        let base = if !needs_loop
            && self.trim_start == 0.0
            && self.trim_len.is_none()
            && self.muted_notes.is_empty()
        {
            source.into_owned()
        } else {
            let window_start = (self.trim_start * PPQ as f64).round() as i64;
            let window_len = (self.duration_beats() * PPQ as f64).round().max(1.0) as i64;
            let cycle_len = (self.cycle_beats() * PPQ as f64).round().max(1.0) as i64;
            let Ok(mut trimmed) = Pattern::new(Tick(window_len)) else {
                return self.pattern.clone();
            };
            let cycles = if self.props.looped {
                (window_len + cycle_len - 1) / cycle_len
            } else {
                1
            };
            for cycle in 0..cycles {
                let cycle_offset = cycle * cycle_len;
                let cycle_end_in_window = (cycle_offset + cycle_len).min(window_len);
                let cycle_span = cycle_end_in_window - cycle_offset;
                if cycle_span <= 0 {
                    break;
                }
                for note in source.notes() {
                    if self.muted_notes.contains(&note.id) {
                        continue;
                    }
                    let start = note.start.0.max(window_start);
                    let end = (note.start.0 + note.duration.0).min(window_start + cycle_span);
                    if end > start {
                        let mut note = note.clone();
                        note.pitch_curve = note.pitch_curve.window(
                            start - note.start.0,
                            end - start,
                            note.duration.0,
                        );
                        let _ = trimmed.add_note_copy(
                            &note,
                            Tick(cycle_offset + (start - window_start)),
                            Tick(end - start),
                            note.instrument,
                        );
                    }
                }
            }
            trimmed.automation = self
                .pattern
                .controls()
                .window(Tick(window_start), Tick(window_len.min(cycle_len)));
            trimmed
        };
        if let Some(arp) = &self.arp
            && !base.notes().is_empty()
            && let Ok(mut arped) = arpeggiate_pattern(&base, arp)
        {
            arped.automation = base.automation;
            return arped;
        }
        base
    }

    pub fn end_beat(&self) -> f64 {
        self.start_beat + self.duration_beats()
    }

    pub fn bake_arp(&self, spec: &ArpSpec) -> Result<Pattern, super::model::EditError> {
        let mut out = arpeggiate_pattern(&self.pattern, spec)?;
        out.automation = self.pattern.controls().clone();
        Ok(out)
    }

    pub fn notes(&self) -> &[NoteEvent] {
        self.pattern.notes()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CapturedNote {
    pub start: Tick,
    pub duration: Tick,
    pub pitch: u8,
    pub velocity: u8,
    pub release_velocity: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CapturedControl {
    pub at: Tick,
    pub lane: super::automation::ControlLane,
    pub value: i16,
}

/// Recorder and retrospective MIDI output buffer.
/// - Always retains the latest played notes and controls (CC, Pitch Bend) (for Capture MIDI
///   style recovery even if Record was not pressed before playing).
/// - Also supports explicit `recording` mode (`R` / `●` button on transport) that clears
///   the take on arming and builds the `MidiClip` on stop.
#[derive(Debug, Default)]
pub struct MidiCapture {
    recording: bool,
    origin_ns: Option<u64>,
    origin_beat: Option<f64>,
    take_loop: Option<(f64, f64)>,
    stopped_at: Option<u64>,
    capture_bpm: Option<f64>,
    last_event_ns: Option<u64>,
    active: HashMap<u8, (Tick, u8)>,
    members: member::Members,
    notes: Vec<CapturedNote>,
    controls: Vec<CapturedControl>,
}

/// If the musician stops playing for more than 6 seconds while not explicitly recording,
/// the next phrase starts a clean retrospective capture.
const RETROSPECTIVE_GAP_NS: u64 = 6_000_000_000;
const MIN_DURATION_TICKS: i64 = 24;
const MAX_CAPTURED_CONTROLS: usize = 32_768;

impl MidiCapture {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_recording(&self) -> bool {
        self.recording
    }

    pub fn note_count(&self) -> usize {
        self.notes.len() + self.active.len() + self.members.active_count()
    }

    pub fn control_count(&self) -> usize {
        self.controls.len()
    }

    pub fn has_notes(&self) -> bool {
        self.note_count() > 0
    }

    pub fn has_events(&self) -> bool {
        self.has_notes() || !self.controls.is_empty()
    }

    pub fn start_recording(&mut self) {
        self.clear();
        self.recording = true;
    }

    pub fn set_take_loop(&mut self, range: Option<(f64, f64)>) {
        self.take_loop =
            range.filter(|&(a, b)| a >= 0. && b.is_finite() && b - a >= 1. / PPQ as f64);
    }

    pub fn recording_takes(&self) -> bool {
        self.recording && self.take_loop.is_some()
    }

    /// Anchor the first audible loop pass, including rests before the first key.
    /// Count-in ends without restarting capture, which would clear the loop.
    pub fn anchor_take(&mut self, beat: f64, now_ns: u64, bpm: f64) {
        if self.recording
            && self.origin_beat.is_none()
            && self.take_loop.is_some_and(|(a, b)| (a..b).contains(&beat))
        {
            self.set_transport_anchor(beat, now_ns, bpm);
        }
    }

    pub fn stop_recording(&mut self, now_ns: u64, bpm: f64) {
        self.stopped_at = Some(now_ns);
        self.flush_active(now_ns, self.capture_bpm.unwrap_or(bpm));
        self.recording = false;
    }

    pub fn clear(&mut self) {
        self.origin_ns = None;
        self.origin_beat = None;
        self.take_loop = None;
        self.stopped_at = None;
        self.capture_bpm = None;
        self.last_event_ns = None;
        self.active.clear();
        self.members = member::Members::default();
        self.notes.clear();
        self.controls.clear();
    }

    /// Anchors the capture origin to the real transport musical clock (`beat`) when
    /// the user plays while Play/Metronome is active, preserving pickups and offbeats.
    pub fn set_transport_anchor(&mut self, beat: f64, event_ns: u64, bpm: f64) {
        if !beat.is_finite() || beat < 0.0 {
            return;
        }
        if !self.recording
            && let Some(last) = self.last_event_ns
            && self.active.is_empty()
            && self.members.active_count() == 0
            && event_ns.saturating_sub(last) > RETROSPECTIVE_GAP_NS
        {
            self.clear();
        }
        if self.origin_beat.is_none() {
            let origin = *self.origin_ns.get_or_insert(event_ns);
            let capture_bpm = *self.capture_bpm.get_or_insert(bpm);
            let elapsed_beats =
                event_ns.saturating_sub(origin) as f64 / 1_000_000_000.0 * (capture_bpm / 60.0);
            self.origin_beat = Some((beat - elapsed_beats).max(0.0));
        }
    }

    /// Records a MIDI message with a monotonic nanosecond timestamp.
    pub fn record(&mut self, message: MidiMessage, now_ns: u64, bpm: f64) {
        match message {
            MidiMessage::NoteOn { note, velocity } => {
                if !self.recording
                    && let Some(last) = self.last_event_ns
                    && self.active.is_empty()
                    && self.members.active_count() == 0
                    && now_ns.saturating_sub(last) > RETROSPECTIVE_GAP_NS
                {
                    self.clear();
                }
                let origin = *self.origin_ns.get_or_insert(now_ns);
                let capture_bpm = *self.capture_bpm.get_or_insert(bpm);
                let tick = ns_to_tick(now_ns.saturating_sub(origin), capture_bpm);
                // If the same note retriggers before its NoteOff (e.g. sustain pedal or bounce),
                // close the previous instance instead of discarding it.
                if let Some((prev_start, prev_vel)) = self.active.remove(&note) {
                    let duration = Tick((tick.0 - prev_start.0).max(MIN_DURATION_TICKS));
                    self.notes.push(CapturedNote {
                        start: prev_start,
                        duration,
                        pitch: note,
                        velocity: prev_vel,
                        release_velocity: 64,
                    });
                }
                self.active.insert(note, (tick, velocity.max(1)));
                self.last_event_ns = Some(now_ns);
            }
            MidiMessage::NoteOff { note } => {
                if let Some((start, velocity)) = self.active.remove(&note) {
                    let origin = self.origin_ns.unwrap_or(now_ns);
                    let end = ns_to_tick(
                        now_ns.saturating_sub(origin),
                        self.capture_bpm.unwrap_or(bpm),
                    );
                    let duration = Tick((end.0 - start.0).max(MIN_DURATION_TICKS));
                    self.notes.push(CapturedNote {
                        start,
                        duration,
                        pitch: note,
                        velocity,
                        release_velocity: 64,
                    });
                    self.last_event_ns = Some(now_ns);
                }
            }
            MidiMessage::AllNotesOff => {
                self.flush_active(now_ns, self.capture_bpm.unwrap_or(bpm));
            }
            MidiMessage::ControlChange { cc, value } => {
                if cc < 128 && value < 128 {
                    self.record_control(
                        super::automation::ControlLane::Cc(cc),
                        i16::from(value),
                        now_ns,
                        bpm,
                    );
                }
            }
            MidiMessage::PitchBend { bend } => {
                self.record_control(
                    super::automation::ControlLane::PitchBend,
                    bend.clamp(-8192, 8191),
                    now_ns,
                    bpm,
                );
            }
            MidiMessage::ProgramChange { .. } => {}
        }
    }

    fn record_control(
        &mut self,
        lane: super::automation::ControlLane,
        value: i16,
        now_ns: u64,
        bpm: f64,
    ) {
        if !self.recording
            && let Some(last) = self.last_event_ns
            && self.active.is_empty()
            && self.members.active_count() == 0
            && now_ns.saturating_sub(last) > RETROSPECTIVE_GAP_NS
        {
            self.clear();
        }
        let origin = *self.origin_ns.get_or_insert(now_ns);
        let capture_bpm = *self.capture_bpm.get_or_insert(bpm);
        let at = ns_to_tick(now_ns.saturating_sub(origin), capture_bpm);
        self.last_event_ns = Some(now_ns);
        if let Some(prev) = self.controls.iter_mut().rev().find(|c| c.lane == lane) {
            if prev.at == at {
                prev.value = value;
                return;
            }
            if prev.value == value {
                return;
            }
        }
        if self.controls.len() < MAX_CAPTURED_CONTROLS {
            self.controls.push(CapturedControl { at, lane, value });
        }
    }

    fn flush_active(&mut self, now_ns: u64, bpm: f64) {
        let origin = self.origin_ns.unwrap_or(now_ns);
        let end = ns_to_tick(now_ns.saturating_sub(origin), bpm);
        self.flush_members(end);
        let mut active: Vec<(u8, (Tick, u8))> = self.active.drain().collect();
        active.sort_by_key(|&(pitch, _)| pitch);
        for (pitch, (start, velocity)) in active {
            let duration = Tick((end.0 - start.0).max(MIN_DURATION_TICKS));
            self.notes.push(CapturedNote {
                start,
                duration,
                pitch,
                velocity,
                release_velocity: 64,
            });
        }
    }

    /// Converts what was played into a `MidiClip` ready to insert on `track` at `start_beat`.
    /// Compatibility wrapper for consumers still using the default 4/4 meter.
    pub fn to_clip(
        &mut self,
        name: impl Into<String>,
        track: usize,
        start_beat: f64,
        instrument: InstrumentId,
        now_ns: u64,
        bpm: f64,
    ) -> Option<MidiClip> {
        self.to_clip_with_meter(
            name,
            track,
            start_beat,
            instrument,
            now_ns,
            bpm,
            Meter::default(),
        )
    }

    /// Returns the captured notes with timestamps normalized from `Tick(0)`,
    /// preserving relative rhythm, durations, and velocities of chords or melodies.
    pub fn normalized_notes(&mut self, now_ns: u64, bpm: f64) -> Vec<CapturedNote> {
        self.flush_active(now_ns, self.capture_bpm.unwrap_or(bpm));
        if self.notes.is_empty() {
            return Vec::new();
        }
        let min_start = self.notes.iter().map(|n| n.start.0).min().unwrap_or(0);
        let mut sorted = self.notes.clone();
        sorted.sort_by_key(|n| (n.start.0, n.pitch));
        for note in &mut sorted {
            note.start = Tick((note.start.0 - min_start).max(0));
            note.duration = Tick(note.duration.0.max(1));
        }
        sorted
    }

    /// Normalizes the start to the first note and rounds the length up to the active meter.
    pub fn to_clip_with_meter(
        &mut self,
        name: impl Into<String>,
        track: usize,
        start_beat: f64,
        instrument: InstrumentId,
        now_ns: u64,
        bpm: f64,
        meter: Meter,
    ) -> Option<MidiClip> {
        self.build_clip(
            name, track, start_beat, instrument, now_ns, bpm, meter, false,
        )
    }

    /// If played with Play/Metronome active (`origin_beat`), aligns the clip to the bar start
    /// preserving the exact beat and real offbeats; if played while stopped, normalizes to `Tick(0)`.
    pub fn to_clip_aligned(
        &mut self,
        name: impl Into<String>,
        track: usize,
        fallback_start_beat: f64,
        instrument: InstrumentId,
        now_ns: u64,
        bpm: f64,
        meter: Meter,
    ) -> Option<MidiClip> {
        self.build_clip(
            name,
            track,
            fallback_start_beat,
            instrument,
            now_ns,
            bpm,
            meter,
            true,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn build_clip(
        &mut self,
        name: impl Into<String>,
        track: usize,
        fallback_start_beat: f64,
        instrument: InstrumentId,
        now_ns: u64,
        bpm: f64,
        meter: Meter,
        align_to_transport: bool,
    ) -> Option<MidiClip> {
        self.flush_active(now_ns, self.capture_bpm.unwrap_or(bpm));
        if self.notes.is_empty() && self.controls.is_empty() {
            return None;
        }
        let min_note = self.notes.iter().map(|n| n.start.0).min();
        let min_ctrl = self.controls.iter().map(|c| c.at.0).min();
        let min_start = match (min_note, min_ctrl) {
            (Some(a), Some(b)) => a.min(b),
            (Some(a), None) => a,
            (None, Some(b)) => b,
            (None, None) => 0,
        };
        let bar_ticks = meter.ticks_per_bar();
        let loop_anchor = self
            .take_loop
            .zip(self.origin_beat)
            .filter(|&((a, b), beat)| align_to_transport && beat >= a && beat < b);
        let (clip_start_beat, shift_ticks) = if let Some(((a, _), beat)) = loop_anchor {
            (a, ((beat - a) * PPQ as f64).round() as i64)
        } else if align_to_transport && let Some(origin_beat) = self.origin_beat {
            let first_beat = (origin_beat + min_start as f64 / PPQ as f64).max(0.0);
            let bar_beats = bar_ticks as f64 / PPQ as f64;
            let bar_start = (first_beat / bar_beats).floor().max(0.0) * bar_beats;
            let lead_in = ((first_beat - bar_start) * PPQ as f64).round().max(0.0) as i64;
            (bar_start, lead_in - min_start)
        } else {
            (fallback_start_beat, -min_start)
        };
        let max_note_end = self
            .notes
            .iter()
            .map(|n| (n.start.0 + shift_ticks).max(0) + n.duration.0)
            .max()
            .unwrap_or(0);
        let max_ctrl_end = self
            .controls
            .iter()
            .map(|c| (c.at.0 + shift_ticks).max(0) + 1)
            .max()
            .unwrap_or(0);
        let max_end = max_note_end.max(max_ctrl_end).max(PPQ);
        let loop_ticks = loop_anchor.map(|((a, b), _)| ((b - a) * PPQ as f64).round() as i64);
        let captured = self
            .stopped_at
            .zip(self.origin_ns)
            .map_or(max_end, |(end, start)| {
                ns_to_tick(end.saturating_sub(start), self.capture_bpm.unwrap_or(bpm)).0
                    + shift_ticks
            })
            .max(max_end);
        let length_ticks = if let Some(period) = loop_ticks {
            captured.max(period)
        } else {
            ((max_end + bar_ticks - 1) / bar_ticks).max(1) * bar_ticks
        };
        let mut pattern = Pattern::new(Tick(length_ticks)).ok()?;
        let mut sorted: Vec<_> = self.notes.iter().enumerate().collect();
        sorted.sort_by_key(|(_, n)| (n.start.0, n.pitch));
        for (index, note) in sorted {
            let start = Tick((note.start.0 + shift_ticks).max(0));
            let duration = Tick(note.duration.0.min(length_ticks - start.0).max(1));
            if let Ok(id) = pattern.add_note(instrument, start, duration, note.pitch, note.velocity)
            {
                self.members.apply(index, &mut pattern, id);
                let _ = pattern.set_note_property(
                    id,
                    super::note_expression::NoteProperty::ReleaseVelocity,
                    i16::from(note.release_velocity),
                );
            }
        }
        for ctrl in &self.controls {
            let at = Tick((ctrl.at.0 + shift_ticks).clamp(0, length_ticks - 1));
            let _ = pattern.set_control(ctrl.lane, at, ctrl.value);
        }
        let mut clip = MidiClip::new(name, track, clip_start_beat, pattern);
        if let Some(period) = loop_ticks
            && let Some(takes) = super::takes::Takes::new(
                period as f64 / PPQ as f64,
                captured as f64 / PPQ as f64,
                0.,
            )
        {
            let complete = takes.last_complete().unwrap_or(0);
            let last = clip
                .notes()
                .iter()
                .map(|n| n.start.0 / period)
                .chain(
                    self.controls
                        .iter()
                        .map(|c| (c.at.0 + shift_ticks) / period),
                )
                .filter(|&i| i <= complete as i64)
                .max()
                .unwrap_or(complete as i64);
            clip.props.takes = Some(takes);
            clip.trim_start = takes.start(last as usize);
            clip.trim_len = Some(takes.period);
        }
        Some(clip)
    }
}

fn ns_to_tick(elapsed_ns: u64, bpm: f64) -> Tick {
    let seconds = elapsed_ns as f64 / 1_000_000_000.0;
    let beats = seconds * (bpm / 60.0);
    Tick((beats * PPQ as f64).round() as i64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::musical::time::DEFAULT_BPM;

    #[test]
    fn normalized_notes_preserves_chords_and_relative_timing() {
        let mut capture = MidiCapture::new();
        let bpm = DEFAULT_BPM;
        let beat_ns = 500_000_000_u64; // 120 BPM => 0.5s per quarter note
        // Chord 1: C4-E4-G4 at t = 1s..1.5s
        for p in [60, 64, 67] {
            capture.record(
                MidiMessage::NoteOn {
                    note: p,
                    velocity: 96,
                },
                2 * beat_ns,
                bpm,
            );
        }
        for p in [60, 64, 67] {
            capture.record(MidiMessage::NoteOff { note: p }, 3 * beat_ns, bpm);
        }
        // Chord 2: F4-A4-C5 at t = 2s..2.5s (1 quarter note after the first ends)
        for p in [65, 69, 72] {
            capture.record(
                MidiMessage::NoteOn {
                    note: p,
                    velocity: 104,
                },
                4 * beat_ns,
                bpm,
            );
        }
        for p in [65, 69, 72] {
            capture.record(MidiMessage::NoteOff { note: p }, 5 * beat_ns, bpm);
        }
        let notes = capture.normalized_notes(6 * beat_ns, bpm);
        assert_eq!(notes.len(), 6);
        assert_eq!(notes[0].start, Tick(0));
        assert_eq!(notes[0].pitch, 60);
        assert_eq!(notes[0].duration, Tick(PPQ));
        assert_eq!(notes[3].start, Tick(2 * PPQ));
        assert_eq!(notes[3].pitch, 65);
        assert_eq!(notes[3].velocity, 104);
    }

    #[test]
    fn captured_notes_build_normalized_midi_clip_with_bar_aligned_length() {
        let mut capture = MidiCapture::new();
        let inst = InstrumentId(1);
        // 120 BPM -> 1 quarter note = 0.5 s = 500_000_000 ns = 960 ticks
        capture.record(
            MidiMessage::NoteOn {
                note: 60,
                velocity: 100,
            },
            1_000_000_000,
            DEFAULT_BPM,
        );
        capture.record(
            MidiMessage::NoteOff { note: 60 },
            1_500_000_000,
            DEFAULT_BPM,
        );
        capture.record(
            MidiMessage::NoteOn {
                note: 64,
                velocity: 110,
            },
            1_500_000_000,
            DEFAULT_BPM,
        );
        capture.record(
            MidiMessage::NoteOff { note: 64 },
            2_000_000_000,
            DEFAULT_BPM,
        );

        let clip = capture
            .to_clip("MIDI Take", 2, 4.0, inst, 2_000_000_000, DEFAULT_BPM)
            .expect("should create the clip");
        assert_eq!(clip.track, 2);
        assert_eq!(clip.start_beat, 4.0);
        assert_eq!(clip.duration_beats(), 4.0);
        assert_eq!(clip.notes().len(), 2);
        assert_eq!(clip.notes()[0].pitch, 60);
        assert_eq!(clip.notes()[0].start, Tick(0));
        assert_eq!(clip.notes()[0].duration, Tick(PPQ));
        assert_eq!(clip.notes()[1].pitch, 64);
        assert_eq!(clip.notes()[1].start, Tick(PPQ));
    }

    #[test]
    fn retrospective_capture_resets_after_long_silence_when_not_recording() {
        let mut capture = MidiCapture::new();
        capture.record(
            MidiMessage::NoteOn {
                note: 60,
                velocity: 90,
            },
            0,
            DEFAULT_BPM,
        );
        capture.record(MidiMessage::NoteOff { note: 60 }, 200_000_000, DEFAULT_BPM);
        assert_eq!(capture.note_count(), 1);

        // More than 6 seconds later while not in explicit recording mode:
        capture.record(
            MidiMessage::NoteOn {
                note: 72,
                velocity: 95,
            },
            10_000_000_000,
            DEFAULT_BPM,
        );
        capture.record(
            MidiMessage::NoteOff { note: 72 },
            10_300_000_000,
            DEFAULT_BPM,
        );
        let clip = capture
            .to_clip(
                "New phrase",
                0,
                0.0,
                InstrumentId(1),
                10_300_000_000,
                DEFAULT_BPM,
            )
            .unwrap();
        assert_eq!(clip.notes().len(), 1);
        assert_eq!(clip.notes()[0].pitch, 72);
    }

    #[test]
    fn looped_midi_clip_tiles_notes_across_stretched_length() {
        let mut pattern = Pattern::new(Tick(PPQ * 4)).unwrap();
        pattern
            .add_note(InstrumentId(1), Tick(0), Tick(PPQ), 60, 100)
            .unwrap();
        let mut clip = MidiClip::new("Loop", 0, 0.0, pattern);
        clip.props.looped = true;
        clip.trim_len = Some(12.0); // 3 bars (3 cycles of 4 beats)
        assert_eq!(clip.duration_beats(), 12.0);
        let tiled = clip.playback_pattern();
        let starts: Vec<i64> = tiled.notes().iter().map(|n| n.start.0).collect();
        assert_eq!(starts, vec![0, PPQ * 4, PPQ * 8]);
    }

    #[test]
    fn midi_capture_records_cc_and_pitch_bend_alongside_notes() {
        use crate::musical::automation::ControlLane;
        let mut capture = MidiCapture::new();
        let inst = InstrumentId(1);
        capture.start_recording();
        capture.record(
            MidiMessage::NoteOn {
                note: 60,
                velocity: 100,
            },
            1_000_000_000,
            DEFAULT_BPM,
        );
        capture.record(
            MidiMessage::ControlChange { cc: 1, value: 64 },
            1_250_000_000,
            DEFAULT_BPM,
        );
        capture.record(
            MidiMessage::PitchBend { bend: 4096 },
            1_500_000_000,
            DEFAULT_BPM,
        );
        capture.record(
            MidiMessage::ControlChange { cc: 64, value: 127 },
            1_750_000_000,
            DEFAULT_BPM,
        );
        capture.record(
            MidiMessage::NoteOff { note: 60 },
            2_000_000_000,
            DEFAULT_BPM,
        );
        capture.stop_recording(2_000_000_000, DEFAULT_BPM);

        assert!(capture.has_events());
        assert_eq!(capture.control_count(), 3);
        let clip = capture
            .to_clip("CC+Bend", 0, 0.0, inst, 2_000_000_000, DEFAULT_BPM)
            .expect("should create clip with notes and controls");
        let pts = clip.pattern.controls().points();
        assert_eq!(pts.len(), 3);
        assert!(
            pts.iter()
                .any(|p| p.lane == ControlLane::Cc(1) && p.value == 64)
        );
        assert!(
            pts.iter()
                .any(|p| p.lane == ControlLane::PitchBend && p.value == 4096)
        );
        assert!(
            pts.iter()
                .any(|p| p.lane == ControlLane::Cc(64) && p.value == 127)
        );
    }

    #[test]
    fn takes_after_count_in_preserve_a_silent_first_pass() {
        let mut c = MidiCapture::new();
        c.start_recording();
        c.set_take_loop(Some((8., 12.)));
        c.anchor_take(8., 2_000_000_000, 120.);
        // The first note arrives half a beat into the second lap.
        c.anchor_take(8.5, 4_250_000_000, 120.);
        c.record(
            MidiMessage::NoteOn {
                note: 62,
                velocity: 77,
            },
            4_250_000_000,
            120.,
        );
        c.record(MidiMessage::NoteOff { note: 62 }, 4_500_000_000, 120.);
        c.stop_recording(6_050_000_000, 120.);
        let clip = c
            .to_clip_aligned(
                "takes",
                0,
                0.,
                InstrumentId(1),
                6_050_000_000,
                120.,
                Meter::default(),
            )
            .unwrap();
        assert_eq!(clip.props.takes.unwrap().count(), 3);
        assert_eq!(
            (clip.start_beat, clip.trim_start, clip.trim_len),
            (8., 4., Some(4.))
        );
        assert_eq!(clip.playback_pattern().notes()[0].start.0, PPQ / 2);
    }

    #[test]
    fn takes_midi_keeps_rests_and_does_not_replace_last_pass_with_partial() {
        let mut c = MidiCapture::new();
        c.start_recording();
        c.set_take_loop(Some((8., 12.)));
        c.set_transport_anchor(8.5, 0, 120.);
        for (i, note) in [60, 64, 67].into_iter().enumerate() {
            let ns = i as u64 * 2_000_000_000;
            c.record(MidiMessage::NoteOn { note, velocity: 90 }, ns, 120.);
            c.record(MidiMessage::NoteOff { note }, ns + 100_000_000, 120.);
        }
        c.stop_recording(4_250_000_000, 120.);
        let clip = c
            .to_clip_aligned(
                "loop",
                0,
                0.,
                InstrumentId(1),
                5_000_000_000,
                120.,
                Meter::default(),
            )
            .unwrap();
        assert_eq!(
            (clip.start_beat, clip.trim_start, clip.trim_len),
            (8., 4., Some(4.))
        );
        assert_eq!(clip.props.takes.unwrap().count(), 3);
        assert_eq!(clip.notes().len(), 3);
        let played = clip.playback_pattern();
        assert_eq!(played.notes().len(), 1);
        assert_eq!(played.notes()[0].start.0, PPQ / 2);
    }

    #[test]
    fn transport_anchored_capture_preserves_offbeat_and_restrike() {
        let mut capture = MidiCapture::new();
        let inst = InstrumentId(1);
        let beat_ns = 500_000_000_u64; // 120 BPM => 0.5s per quarter note
        // User enters on an offbeat: beat 5.5 (bar 2, beat 1.5)
        capture.set_transport_anchor(5.5, 1_000_000_000, DEFAULT_BPM);
        capture.record(
            MidiMessage::NoteOn {
                note: 60,
                velocity: 100,
            },
            1_000_000_000,
            DEFAULT_BPM,
        );
        // Fast re-strike of the same note without an intermediate NoteOff (e.g. sustain pedal):
        capture.record(
            MidiMessage::NoteOn {
                note: 60,
                velocity: 112,
            },
            1_000_000_000 + beat_ns / 2,
            DEFAULT_BPM,
        );
        capture.record(
            MidiMessage::NoteOff { note: 60 },
            1_000_000_000 + beat_ns,
            DEFAULT_BPM,
        );
        let clip = capture
            .to_clip_aligned(
                "Offbeat",
                0,
                0.0,
                inst,
                1_000_000_000 + beat_ns,
                DEFAULT_BPM,
                Meter::default(),
            )
            .expect("should create the aligned clip");
        assert_eq!(clip.start_beat, 4.0);
        assert_eq!(clip.notes().len(), 2);
        assert_eq!(clip.notes()[0].start, Tick(PPQ + PPQ / 2));
        assert_eq!(clip.notes()[0].duration, Tick(PPQ / 2));
        assert_eq!(clip.notes()[1].start, Tick(2 * PPQ));
        assert_eq!(clip.notes()[1].velocity, 112);
    }

    #[test]
    fn non_destructive_arp_reads_source_chords_without_mutating_pattern() {
        let mut pat = Pattern::new(Tick(4 * PPQ)).unwrap();
        let inst = InstrumentId(1);
        for pitch in [60u8, 63, 67] {
            pat.add_note(inst, Tick(0), Tick(4 * PPQ), pitch, 100)
                .unwrap();
        }
        let original_notes = pat.notes().to_vec();
        let mut clip = MidiClip::new("Chords", 0, 0.0, pat);
        let mut spec = ArpSpec::default();
        spec.rate = super::super::arp::ArpRate::Quarter;
        clip.arp = Some(spec);

        let playback = clip.playback_pattern();
        assert_eq!(clip.notes(), original_notes.as_slice());
        let played_pitches: Vec<u8> = playback.notes().iter().map(|n| n.pitch).collect();
        assert_eq!(played_pitches, vec![60, 63, 67, 72]);

        clip.arp = None;
        let bypassed = clip.playback_pattern();
        assert_eq!(bypassed.notes().len(), 3);
        assert_eq!(clip.notes(), original_notes.as_slice());
    }
}
