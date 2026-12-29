use crate::ui::{DawApp, components::button::pill_button};
use elevate::{devices::sampler::chop::FIRST_KEY, musical::pitch::note_name};
use gpui::{Context, IntoElement, MouseButton, div, prelude::*, px, rgb};

#[derive(Clone, Copy)]
enum CandidateAction {
    Search,
    Step(isize),
    Swap,
    Restore,
    Midi,
}

impl DawApp {
    pub(super) fn candidate_view(
        &self,
        sliced: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let ds = &self.ds;
        let state = &self.sampler_ui.drums;
        let current = state.current(self);
        let ready = current && !state.result.files.is_empty();
        let waiting = current && state.searching();
        let enabled = self.sampler.asset.is_some() && !self.sampler_ui.busy;
        let pad = state.pad.min(self.sampler.params.active_cuts().count());
        let button = |id: &'static str,
                      label: &'static str,
                      active: bool,
                      usable: bool,
                      action: CandidateAction| {
            pill_button(ds, label, active, ds.cyan)
                .id(id)
                .when(!usable, |el| el.opacity(0.45).cursor_default())
                .when(usable, |el| {
                    el.on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |app, _, _, cx| {
                            match action {
                                CandidateAction::Search => app.find_drum_candidates(cx),
                                CandidateAction::Step(n) => app.listen_candidate(n, cx),
                                CandidateAction::Swap => app.swap_drum_pad(false, cx),
                                CandidateAction::Restore => app.swap_drum_pad(true, cx),
                                CandidateAction::Midi => app.chop_slices_to_midi(cx),
                            }
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    )
                })
        };
        let label = if waiting {
            "Cancel search"
        } else {
            "Drum candidate"
        };
        let info = if ready {
            let hit = &state.result.files[state.selected];
            format!(
                "{} / {}   {}   ·   {}   ·   {} analyzed",
                state.selected + 1,
                state.result.files.len(),
                hit.file_name().unwrap_or_default().to_string_lossy(),
                state.result.role,
                state.result.analyzed
            )
        } else if waiting {
            "Comparing hits in your libraries…".into()
        } else if current && !state.message.is_empty() {
            state.message.clone()
        } else if self.sampler.asset.is_none() {
            "Load a sample to find similar hits".into()
        } else if sliced {
            "Select a pad, then find similar hits in your library".into()
        } else {
            "Find similar hits for the trimmed range in your library".into()
        };
        div()
            .flex()
            .flex_shrink_0()
            .flex_wrap()
            .items_center()
            .px_2()
            .py_1()
            .gap_1()
            .bg(rgb(ds.panel))
            .when(sliced, |row| {
                row.child(div().text_color(rgb(ds.cyan)).child(format!(
                        "Pad {} · {}",
                        pad + 1,
                        note_name(
                            self.sampler
                                .params
                                .slices()
                                .map_or(FIRST_KEY, |c| c.first_key)
                                + pad as u8
                        )
                    )))
            })
            .child(button(
                "drum-prev",
                "‹",
                false,
                ready && enabled,
                CandidateAction::Step(-1),
            ))
            .child(button(
                "drum-match",
                label,
                waiting || ready,
                enabled,
                CandidateAction::Search,
            ))
            .child(button(
                "drum-next",
                "›",
                false,
                ready && enabled,
                CandidateAction::Step(1),
            ))
            .when(ready, |row| {
                row.child(button(
                    "drum-preview",
                    if state.listening() { "Stop" } else { "Listen" },
                    state.listening(),
                    enabled,
                    CandidateAction::Step(0),
                ))
                .child(button(
                    "drum-swap",
                    if sliced { "Swap pad" } else { "Replace range" },
                    false,
                    enabled,
                    CandidateAction::Swap,
                ))
            })
            .when(state.restore_source(self).is_some(), |row| {
                row.child(button(
                    "drum-original",
                    "Restore source",
                    false,
                    enabled,
                    CandidateAction::Restore,
                ))
            })
            .child(
                div()
                    .flex_1()
                    .min_w(px(112.))
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .text_color(rgb(if ready { ds.text } else { ds.muted }))
                    .child(info),
            )
            .when(sliced, |row| {
                row.child(button(
                    "chop-midi",
                    "Slices → MIDI",
                    false,
                    enabled,
                    CandidateAction::Midi,
                ))
            })
    }
}
