//! Project and Drums Latex mixer boards. Both display channels of the active audio.
mod channel;
mod fader;

use self::channel::{Channel, ChannelSend, ChannelSwitches, MasterLufs};
use crate::{
    audio::ChannelMeter,
    ui::{DawApp, mixer::MixerTarget},
};
use elevate::musical::{drums::DrumMix, track::UNITY_LEVEL};
use gpui::{Context, Div, FontWeight, MouseButton, Stateful, div, prelude::*, px, rgb};

impl DawApp {
    pub(in crate::ui) fn render_mixer(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let return_buses: Vec<(elevate::musical::track::TrackId, String, String)> = self
            .tracks
            .iter()
            .filter(|track| track.is_return())
            .map(|track| {
                let full = track.name.to_string();
                let short = full
                    .strip_prefix("Return ")
                    .or_else(|| full.strip_prefix("return "))
                    .unwrap_or(&full)
                    .to_string();
                (track.id, short, full)
            })
            .collect();
        let channels = self
            .tracks
            .iter()
            .enumerate()
            .map(|(index, track)| Channel {
                target: MixerTarget::Track(track.id),
                name: self.track_title(index),
                color: if track.is_return() {
                    self.ds.cyan
                } else {
                    self.ds.track_color(index)
                },
                selected: self.track_selected(index),
                is_return: track.is_return(),
                sends: if track.is_return() {
                    Vec::new()
                } else {
                    return_buses
                        .iter()
                        .map(|(ret_id, short, full)| ChannelSend {
                            target: *ret_id,
                            label: short.clone(),
                            full_name: full.clone(),
                            amount: track.send_amount(*ret_id),
                        })
                        .collect()
                },
                level: self.track_levels[index] as f32 / 100.0,
                unity: UNITY_LEVEL as f32 / 100.0,
                pan: Some(self.track_pans[index]),
                switches: ChannelSwitches::Mix {
                    muted: track.muted,
                    solo: track.solo,
                },
                meter: Some(
                    self.player
                        .as_ref()
                        .map_or_default(|player| player.track_meter(track.id)),
                ),
                spectrum_fx: crate::ui::fx::analyzers::nodes(&track.chain)
                    .into_iter()
                    .find(|(_, enabled)| *enabled)
                    .map(|(node, _)| node.id),
                fx_inserts: channel_fx_inserts(track.chain.nodes()),
                master_lufs: None,
            });
        let utility = self.utility.state();
        let master = self
            .player
            .as_ref()
            .map(|player| player.master_telemetry())
            .unwrap_or_default();
        self.render_mix_board(
            "project-mixer",
            channels,
            Channel {
                target: MixerTarget::Master,
                name: "Master".into(),
                color: self.ds.cyan,
                selected: false,
                is_return: false,
                sends: Vec::new(),
                level: utility.gain / 2.0,
                unity: 0.5,
                pan: None,
                switches: ChannelSwitches::Utility {
                    bypassed: utility.bypassed,
                },
                meter: Some(ChannelMeter {
                    peak: master.peak,
                    rms: master.rms,
                    hold: master.true_peak_hold[0].max(master.true_peak_hold[1]),
                }),
                spectrum_fx: None,
                fx_inserts: channel_fx_inserts(self.master_chain.nodes()),
                master_lufs: Some(MasterLufs {
                    momentary: master.momentary,
                    short_term: master.short_term,
                    integrated: master.integrated,
                }),
            },
            cx,
        )
    }

    pub(in crate::ui) fn render_drum_mixer(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let kit = &self.pattern_editor.session.kit;
        let colors = [
            self.ds.accent,
            self.ds.orange,
            self.ds.cyan,
            self.ds.warning,
        ];
        let channels = kit.pieces.iter().enumerate().map(|(index, piece)| {
            drum_channel(
                MixerTarget::Piece(piece.id),
                piece.name.clone(),
                colors[index % colors.len()],
                index == self.pattern_editor.cursor_lane,
                &piece.mix,
                self.player
                    .as_ref()
                    .map_or(0.0, |player| player.drum_piece_peak(piece.id)),
            )
        });
        self.render_mix_board(
            "kit-mixer",
            channels,
            drum_channel(
                MixerTarget::Drums,
                "Drums".into(),
                self.ds.cyan,
                false,
                &kit.bus,
                self.player
                    .as_ref()
                    .map_or(0.0, |player| player.drum_bus_peak()),
            ),
            cx,
        )
    }

    fn render_mix_board(
        &self,
        id: &'static str,
        channels: impl Iterator<Item = Channel>,
        bus: Channel,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let ds = &self.ds;
        div()
            .id(id)
            .flex_1()
            .min_h_0()
            .min_w_0()
            .flex()
            .flex_col()
            .overflow_hidden()
            .bg(rgb(ds.gutter_color()))
            .when_some(self.render_mixer_status_strip(cx), |board, strip| {
                board.child(strip)
            })
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .min_w_0()
                    .flex()
                    .overflow_hidden()
                    .child(
                        div()
                            .id("mixer-strips")
                            .flex()
                            .flex_1()
                            .h_full()
                            .min_w_0()
                            .overflow_x_scroll()
                            .overflow_y_scroll()
                            .gap(px(2.0))
                            .children(
                                channels.map(|channel| self.render_mixer_channel(channel, cx)),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .h_full()
                            .pl(px(4.0))
                            .flex_shrink_0()
                            .child(self.render_mixer_channel(bus, cx)),
                    ),
            )
    }

    fn render_mixer_status_strip(&self, cx: &mut Context<Self>) -> Option<Div> {
        let ds = &self.ds;
        let soloed = self.soloed_count();
        let muted = self.muted_count();
        let hold = self.master_true_peak_hold();
        let clipped = hold >= 1.0;
        if soloed == 0 && muted == 0 && !clipped {
            return None;
        }
        Some(
            div()
                .flex()
                .items_center()
                .gap_2()
                .px_2()
                .py_1()
                .flex_shrink_0()
                .bg(rgb(ds.panel))
                .border_b_1()
                .border_color(rgb(ds.border))
                .when(soloed > 0, |bar| {
                    bar.child(
                        mixer_clear_pill(ds, format!("Unsolo all ({soloed})"), ds.warning)
                            .id("mixer-unsolo-all")
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _, _, cx| {
                                    this.clear_all_solo();
                                    cx.stop_propagation();
                                    cx.notify();
                                }),
                            ),
                    )
                })
                .when(muted > 0, |bar| {
                    bar.child(
                        mixer_clear_pill(ds, format!("Unmute all ({muted})"), ds.danger)
                            .id("mixer-unmute-all")
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _, _, cx| {
                                    this.clear_all_mute();
                                    cx.stop_propagation();
                                    cx.notify();
                                }),
                            ),
                    )
                })
                .when(clipped, |bar| {
                    bar.child(
                        mixer_clear_pill(
                            ds,
                            format!("Master CLIP {:+.1} dBTP · Reset", 20.0 * hold.log10()),
                            ds.danger,
                        )
                        .id("mixer-reset-clip")
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                this.reset_master_peak();
                                cx.stop_propagation();
                                cx.notify();
                            }),
                        ),
                    )
                }),
        )
    }
}

fn mixer_clear_pill(ds: &crate::ui::DesignSystem, label: String, color: u32) -> Div {
    div()
        .h(px(20.0))
        .px(px(8.0))
        .flex()
        .items_center()
        .rounded(px(ds.radius_sm))
        .bg(rgb(ds.panel_dark))
        .border_1()
        .border_color(rgb(color))
        .cursor_pointer()
        .text_xs()
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgb(color))
        .hover(move |s| s.bg(rgb(ds.panel_hover)))
        .child(label)
}

fn drum_channel(
    target: MixerTarget,
    name: String,
    color: u32,
    selected: bool,
    mix: &DrumMix,
    peak: f32,
) -> Channel {
    Channel {
        target,
        name,
        color,
        selected,
        is_return: false,
        sends: Vec::new(),
        level: mix.fader.level as f32 / 100.0,
        unity: UNITY_LEVEL as f32 / 100.0,
        pan: Some(mix.fader.pan),
        switches: ChannelSwitches::Mix {
            muted: mix.muted,
            solo: mix.solo,
        },
        meter: Some(ChannelMeter {
            peak: [peak, peak],
            rms: [peak * 0.7, peak * 0.7],
            hold: peak,
        }),
        spectrum_fx: None,
        fx_inserts: Vec::new(),
        master_lufs: None,
    }
}

fn channel_fx_inserts(nodes: &[elevate::musical::fx::FxNode]) -> Vec<channel::ChannelFxInsert> {
    nodes
        .iter()
        .map(|node| channel::ChannelFxInsert {
            id: node.id,
            name: node.name.clone(),
            enabled: node.enabled,
        })
        .collect()
}
