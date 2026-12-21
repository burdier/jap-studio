//! Tempo and time signature editing shared by transport and grids.
use super::DawApp;
use elevate::musical::time::{DEFAULT_BPM, Meter, Tempo};
use gpui::{Context, MouseMoveEvent, Pixels, Window};

const STUDIO_METERS: [(u8, u8); 7] = [(4, 4), (3, 4), (2, 4), (6, 8), (5, 4), (7, 8), (12, 8)];
const TAP_TIMEOUT_SECS: f64 = 2.2;
const TAP_WINDOW: usize = 8;

#[derive(Clone, Copy, Debug)]
pub(crate) struct TempoDrag {
    pub start_y: Pixels,
    pub initial_bpm: f64,
    pub moved: bool,
}

impl DawApp {
    pub(super) fn set_tempo(&mut self, bpm: f64) {
        if self.midi_capture.is_recording() {
            self.status_message = "Stop MIDI recording before changing tempo".into();
            return;
        }
        match Tempo::new(bpm) {
            Ok(tempo) => {
                self.timeline.tempo = tempo;
                let bpm_f32 = bpm as f32;
                for effect in self.lua_components.instances.values() {
                    effect.set_bpm(bpm_f32);
                }
                let dragging = self.timeline.tempo_drag.is_some_and(|d| d.moved);
                if !dragging {
                    self.rewarp_audio_clips_for_tempo(bpm);
                }
                if let Some(player) = &mut self.player {
                    if let Err(err) = player.set_bpm(bpm, self.audio_loop) {
                        self.status_message = err;
                        return;
                    }
                    self.publish_clip_edit();
                }
                self.sync_mpc_note_repeat_bpm();
                self.status_message = format!("Tempo: {bpm:.2} BPM");
            }
            Err(error) => self.status_message = error.to_string(),
        }
    }

    pub(super) fn step_tempo(&mut self, delta: f64) {
        let next = ((self.timeline.tempo.bpm() + delta).clamp(1.0, 1000.0) * 100.0).round() / 100.0;
        self.set_tempo(next);
    }

    pub(super) fn reset_tempo(&mut self) {
        self.set_tempo(DEFAULT_BPM);
    }

    pub(super) fn tap_tempo(&mut self) {
        let now = std::time::Instant::now();
        if let Some(&last) = self.tap_tempo.last()
            && now.duration_since(last).as_secs_f64() > TAP_TIMEOUT_SECS
        {
            self.tap_tempo.clear();
        }
        self.tap_tempo.push(now);
        if self.tap_tempo.len() > TAP_WINDOW {
            let excess = self.tap_tempo.len() - TAP_WINDOW;
            self.tap_tempo.drain(0..excess);
        }
        if let Some(bpm) = tap_tempo_bpm(&self.tap_tempo) {
            self.set_tempo(bpm);
            self.status_message = format!("TAP ({} taps): {bpm:.1} BPM", self.tap_tempo.len());
        } else {
            self.status_message = "TAP · keep tapping in rhythm…".into();
        }
    }

    pub(super) fn reset_tap_tempo(&mut self) {
        self.tap_tempo.clear();
        self.status_message = "Tap Tempo reset".into();
    }

    pub(super) fn tap_tempo_active(&self) -> bool {
        self.tap_tempo
            .last()
            .is_some_and(|last| last.elapsed().as_secs_f64() <= TAP_TIMEOUT_SECS)
    }

    pub(super) fn begin_tempo_drag(&mut self, start_y: Pixels) {
        self.timeline.tempo_drag = Some(TempoDrag {
            start_y,
            initial_bpm: self.timeline.tempo.bpm(),
            moved: false,
        });
    }

    pub(super) fn update_tempo_drag(&mut self, event: &MouseMoveEvent) -> bool {
        let Some(mut drag) = self.timeline.tempo_drag else {
            return false;
        };
        if !event.dragging() {
            if drag.moved {
                let bpm = self.timeline.tempo.bpm();
                self.rewarp_audio_clips_for_tempo(bpm);
            }
            self.timeline.tempo_drag = None;
            return true;
        }
        let dy = f32::from(drag.start_y - event.position.y);
        if !drag.moved && dy.abs() < 3.0 {
            return false;
        }
        drag.moved = true;
        self.timeline.tempo_drag = Some(drag);
        let delta = if event.modifiers.shift {
            f64::from(dy) * 0.02
        } else {
            f64::from((dy / 4.0).round())
        };
        let next = ((drag.initial_bpm + delta).clamp(1.0, 1000.0) * 100.0).round() / 100.0;
        if (next - self.timeline.tempo.bpm()).abs() >= 0.005 {
            self.set_tempo(next);
        }
        true
    }

    pub(super) fn end_tempo_drag(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(drag) = self.timeline.tempo_drag.take() else {
            return false;
        };
        if drag.moved {
            let bpm = self.timeline.tempo.bpm();
            self.rewarp_audio_clips_for_tempo(bpm);
        } else {
            self.open_tempo_form(window, cx);
        }
        true
    }

    pub(super) fn open_tempo_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(entry) = elevate::catalog::find("action.tempo.set")
            && let Some(spec) = entry.action.parameters()
        {
            self.open_action_form(entry, spec, window, cx);
        }
    }

    pub(super) fn open_meter_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(entry) = elevate::catalog::find("action.meter.set")
            && let Some(spec) = entry.action.parameters()
        {
            self.open_action_form(entry, spec, window, cx);
        }
    }

    pub(super) fn cycle_meter(&mut self, forward: bool) {
        let current = (
            self.timeline.meter.numerator(),
            self.timeline.meter.denominator(),
        );
        let idx = STUDIO_METERS
            .iter()
            .position(|&pair| pair == current)
            .unwrap_or(0);
        let next_idx = if forward {
            (idx + 1) % STUDIO_METERS.len()
        } else {
            (idx + STUDIO_METERS.len() - 1) % STUDIO_METERS.len()
        };
        let (n, d) = STUDIO_METERS[next_idx];
        self.set_meter(n, d);
    }

    pub(super) fn set_meter(&mut self, numerator: u8, denominator: u8) {
        if self.midi_capture.is_recording() {
            self.status_message = "Stop MIDI recording before changing the time signature".into();
            return;
        }
        match Meter::new(numerator, denominator) {
            Ok(meter) => {
                self.timeline.meter = meter;
                for pattern in &mut self.pattern_editor.session.patterns {
                    pattern.meter = meter;
                }
                self.publish_routing_edit();
                self.status_message = format!("Time signature: {}", meter.label());
            }
            Err(error) => self.status_message = error.to_string(),
        }
    }

    pub(in crate::ui) fn open_insert_time_form(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(entry) = elevate::catalog::find("action.time.insert")
            && let Some(spec) = entry.action.parameters()
        {
            self.open_action_form(entry, spec, window, cx);
        }
    }

    pub(in crate::ui) fn insert_arrangement_bars(&mut self, bars: f64) {
        if !bars.is_finite() || bars <= 0.0 || bars > 1024.0 {
            self.status_message = "Bars to insert must be between 0 and 1024".into();
            return;
        }
        self.center_view = super::CenterView::Arrangement;
        let bpb = self.timeline.meter.beats_per_bar();
        let start = self.timeline.edit_beat();
        let len = bars * bpb;
        self.timeline.end_clip_drag();
        self.timeline.insert_silence(start, len);
        self.finish_time_insert("Insert time");
        let pos = self
            .timeline
            .meter
            .position_label(elevate::musical::time::Tick(
                super::timeline::beats_to_ticks(start),
            ));
        let bars_label = format_bars_label(bars);
        let plural = if (bars - 1.0).abs() < 1e-6 { "" } else { "s" };
        self.status_message = format!(
            "Inserted {bars_label} bar{plural} (+{len:.2} beats) before cursor {pos} · Undo: Ctrl+Z"
        );
    }

    pub(in crate::ui) fn finish_time_insert(&mut self, label: &str) {
        if self.audio_loop.is_some()
            && let Some(region) = self.timeline.navigation.loop_region
        {
            let range = super::timeline::loop_beats(region);
            self.audio_loop = Some(range);
            if let Some(player) = self.player.as_mut() {
                let _ = player.set_loop(Some(range));
            }
        }
        if let Some(opened_id) = self.piano_roll.opened_clip.as_ref().map(|clip| clip.id)
            && let Some(updated) = self
                .timeline
                .midi_clips()
                .find(|clip| clip.id == opened_id)
                .cloned()
        {
            self.piano_roll.opened_clip = Some(updated);
        }
        self.sync_roll_cursor_from_timeline();
        self.publish_clip_edit();
        self.publish_all_automation();
        self.commit_history_now(label);
        self.refresh_project_dirty();
    }

    pub(super) fn execute_timing_command(&mut self, cmd: &str) -> bool {
        let mut parts = cmd.split_whitespace();
        match parts.next().map(str::to_ascii_lowercase).as_deref() {
            Some("tempo" | "tempo.set") => {
                match (
                    parts.next().and_then(|v| v.replace(',', ".").parse().ok()),
                    parts.next(),
                ) {
                    (Some(bpm), None) => self.set_tempo(bpm),
                    _ => self.status_message = "Usage: tempo 120".into(),
                }
                true
            }
            Some("meter" | "meter.set") => {
                let first = parts.next();
                let pair = if let Some((n, d)) = first.and_then(|v| v.split_once('/')) {
                    Some((n.to_owned(), d.to_owned()))
                } else if let Some(n) = first {
                    parts.next().map(|d| (n.to_owned(), d.to_owned()))
                } else {
                    None
                };
                match (pair, parts.next()) {
                    (Some((n, d)), None) => match (n.parse(), d.parse()) {
                        (Ok(n), Ok(d)) => self.set_meter(n, d),
                        _ => self.status_message = "Usage: meter 6/8".into(),
                    },
                    _ => self.status_message = "Usage: meter 6/8".into(),
                }
                true
            }
            Some("tap" | "tempo.tap") => {
                self.tap_tempo();
                true
            }
            Some(
                "time.insert" | "insert.silence" | "insert_silence" | "insert.time" | "insert_time"
                | "time.silence",
            ) => {
                match (
                    parts
                        .next()
                        .and_then(|v| v.replace(',', ".").parse::<f64>().ok()),
                    parts.next(),
                ) {
                    (Some(bars), None) if bars.is_finite() && bars > 0.0 && bars <= 1024.0 => {
                        self.insert_arrangement_bars(bars);
                    }
                    _ => {
                        self.status_message =
                            "Usage: time.insert <bars> (e.g. time.insert 4)".into()
                    }
                }
                true
            }
            _ => false,
        }
    }
}

pub(in crate::ui) fn format_bars_label(bars: f64) -> String {
    format!("{bars:.4}")
        .trim_end_matches('0')
        .trim_end_matches('.')
        .to_string()
}

fn tap_tempo_bpm(taps: &[std::time::Instant]) -> Option<f64> {
    if taps.len() < 2 {
        return None;
    }
    let span = taps.last()?.duration_since(*taps.first()?).as_secs_f64();
    if span <= 0.05 {
        return None;
    }
    let avg = span / (taps.len() - 1) as f64;
    Some(((60.0 / avg).clamp(30.0, 300.0) * 10.0).round() / 10.0)
}

#[cfg(test)]
mod tests {
    use super::tap_tempo_bpm;
    use std::time::{Duration, Instant};

    #[test]
    fn tap_tempo_averages_quarter_note_intervals_accurately() {
        let t0 = Instant::now();
        assert_eq!(tap_tempo_bpm(&[t0]), None);
        // 500 ms between taps = exactly 120.0 BPM.
        let taps = [
            t0,
            t0 + Duration::from_millis(500),
            t0 + Duration::from_millis(1000),
            t0 + Duration::from_millis(1500),
        ];
        assert_eq!(tap_tempo_bpm(&taps), Some(120.0));
        // 468.75 ms ≈ 128.0 BPM.
        let fast = [t0, t0 + Duration::from_micros(468_750)];
        assert_eq!(tap_tempo_bpm(&fast), Some(128.0));
    }
}
