//! Keep MIDI and plugin input responsive without scheduling a graphics frame
//! for each poll. Only the UI is paced here. Audio uses its own sample clock.
use super::DawApp;
use gpui::{Context, Window};
use std::time::{Duration, Instant};

#[derive(Default)]
pub(super) struct Repaint {
    deadline: Option<Instant>,
    pub(super) input_only: bool,
}

impl Repaint {
    pub(super) fn request<T: 'static>(
        &mut self,
        window: &mut Window,
        cx: &Context<T>,
        deadline: Instant,
        state: fn(&mut T) -> &mut Self,
        poll: fn(&mut T, &mut Context<T>) -> bool,
    ) {
        // A user event can draw before our deadline. Never queue two chains
        // of callbacks or delay an already scheduled redraw.
        if let Some(due) = &mut self.deadline {
            *due = (*due).min(deadline);
            return;
        }
        self.deadline = Some(deadline);
        if deadline <= Instant::now() {
            cx.on_next_frame(window, move |view, _, cx| {
                state(view).deadline = None;
                cx.notify();
            });
            return;
        }
        // On Linux even a chain of callbacks that skip notify can keep the
        // swapchain presenting. Wake the event loop without requesting a frame.
        cx.spawn(async move |this, cx| {
            let mut due = deadline;
            loop {
                let remaining = due.saturating_duration_since(Instant::now());
                if !remaining.is_zero() {
                    cx.background_executor()
                        .timer(remaining.min(Duration::from_millis(8)))
                        .await;
                }
                let next = this.update(cx, |view, cx| {
                    let due = state(view).deadline?;
                    if !poll(view, cx) {
                        if Instant::now() < due {
                            return Some(due);
                        }
                        if state(view).input_only {
                            let next = Instant::now() + Duration::from_millis(125);
                            state(view).deadline = Some(next);
                            return Some(next);
                        }
                    }
                    state(view).deadline = None;
                    cx.notify();
                    None
                });
                match next {
                    Ok(Some(at)) => due = at,
                    _ => break,
                }
            }
        })
        .detach();
    }
}

impl DawApp {
    pub(super) fn poll_frame_input(&mut self, _cx: &mut Context<Self>) -> bool {
        let midi = self.poll_live_midi();
        self.sync_vst_editors()
            || midi
            || self.audio_feedback.last_incident != crate::audio::safety::MONITORS.incident()
    }

    pub(super) fn repaint_delay(&self, window: &Window, moving: bool) -> Duration {
        if self.is_any_recording()
            || self.recording_waiting_count_in
            || self.drum_note_repeat.is_active()
        {
            return Duration::ZERO;
        }
        if !moving {
            return Duration::from_millis(125);
        }
        if !window.is_window_active() {
            return Duration::from_millis(60);
        }
        if self
            .active_panel_instrument()
            .is_some_and(|id| self.is_lab440(id))
        {
            // A 30 ms timer races the second 60 Hz refresh, alternating
            // between two and three vsyncs. Pace passive playback at 1/30 s.
            // Real gestures, recording and incoming MIDI run independently.
            if self.is_gesture_active() {
                return Duration::ZERO;
            }
            if cfg!(target_os = "linux") && self.player.is_some() {
                return Duration::from_secs_f64(1. / 30.);
            }
            return Duration::from_millis(30);
        }
        Duration::ZERO
    }
}
