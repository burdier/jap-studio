//! Fundidos de instancia. Dibujo y gestos comparten las coordenadas de la onda.
use super::{DesignSystem, Timeline, clip_frame, viewport::Viewport};
use crate::{
    audio::AudioClip,
    ui::{
        DawApp,
        components::curve_overlay::{CurvePath, paint::paint_curve},
        track_layout::TrackLayout,
    },
};
use elevate::musical::{clip::ClipId, sample_edit::ClipFade};
use gpui::{Bounds, Pixels, Point, Window, fill, point, px, rgb, size};

#[derive(Clone, Copy)]
pub(super) struct FadeDrag {
    pub(super) id: ClipId,
    side: usize,
    bend: bool,
}

struct Geometry {
    left: f64,
    width: f64,
    top: f32,
    height: f32,
    origin: f64,
    duration: f64,
}
impl Geometry {
    fn new(
        clip: &AudioClip,
        bpm: f64,
        vp: Viewport,
        bounds: Bounds<Pixels>,
        layout: &TrackLayout,
        ds: &DesignSystem,
    ) -> Option<Self> {
        let row = layout.clip_row(clip.track, clip.id)?;
        let left = vp.x_at(clip.start_beat);
        let width = vp.x_at(clip.end_beat(bpm)) - left;
        let inset = clip_frame::title_height(ds) + 5.;
        let height = row.height - inset - 7.;
        let duration = clip.length_seconds() * 1e6;
        (width >= 14. && height >= 5. && duration > 0.).then(|| Self {
            left: f64::from(bounds.left()) + left,
            width,
            top: f32::from(bounds.top()) + row.top + inset,
            height,
            origin: clip.trim_start * 1e6,
            duration,
        })
    }
    fn x(&self, us: f64) -> f64 {
        self.left + self.width * ((us - self.origin) / self.duration)
    }
    fn y(&self, gain: f32) -> f32 {
        self.top + self.height * (1. - gain)
    }
    fn handles(&self, fade: ClipFade, side: usize) -> [Option<(f32, f32)>; 2] {
        let first = self.x(fade.start_us as f64);
        let last = self.x(fade.end_us as f64);
        let right = self.left + self.width;
        let visible = fade.active() && first < right && last > self.left;
        let inset = 8.0_f64.min(self.width * 0.25);
        let end = if visible {
            if side == 0 { last } else { first }
        } else if side == 0 {
            self.left + inset
        } else {
            right - inset
        };
        let mid = (first + last) * 0.5;
        [
            Some((end.clamp(self.left + 4., right - 4.) as f32, self.top)),
            (visible && last - first >= 14. && mid >= self.left && mid <= right)
                .then(|| (mid as f32, self.y(ClipFade::curve(0.5, fade.tension())))),
        ]
    }
}

/// Ganancia efectiva de Fade In/Out para un instante `source_us` de la fuente del clip.
pub(super) fn gain_at_us(clip: &AudioClip, source_us: f64) -> f32 {
    let mut gain = 1.0_f32;
    for (side, fade) in clip.processing.edit.fades.into_iter().enumerate() {
        if !fade.active() {
            continue;
        }
        let span = (fade.end_us - fade.start_us) as f64;
        if span <= 0.0 {
            continue;
        }
        let t = ((source_us - fade.start_us as f64) / span) as f32;
        gain *= ClipFade::curve(if side == 1 { 1. - t } else { t }, fade.tension());
    }
    gain
}

pub(super) fn paint(
    clip: &AudioClip,
    bpm: f64,
    show_handles: bool,
    vp: Viewport,
    bounds: Bounds<Pixels>,
    layout: &TrackLayout,
    ds: &DesignSystem,
    window: &mut Window,
) {
    let Some(g) = Geometry::new(clip, bpm, vp, bounds, layout, ds) else {
        return;
    };
    for (side, fade) in clip.processing.edit.fades.into_iter().enumerate() {
        let first = g.x(fade.start_us as f64);
        let last = g.x(fade.end_us as f64);
        let left = first.max(g.left).max(f64::from(bounds.left()));
        let right = last.min(g.left + g.width).min(f64::from(bounds.right()));
        if fade.active() && right > left {
            let tension = fade.tension();
            let points = (0..=40)
                .map(|i| {
                    let nx = i as f32 / 40.;
                    let t =
                        ((left - first + (right - left) * f64::from(nx)) / (last - first)) as f32;
                    (
                        nx,
                        ClipFade::curve(if side == 1 { 1. - t } else { t }, tension),
                    )
                })
                .collect();
            let area = Bounds::new(
                point(px(left as f32), px(g.top)),
                size(px((right - left) as f32), px(g.height)),
            );
            paint_curve(
                area,
                &CurvePath {
                    points,
                    color: ds.accent,
                    stroke_px: if show_handles { 2.0 } else { 1.5 },
                    fill_alpha: if show_handles { 0x2a } else { 0x1e },
                },
                0.,
                window,
            );
        }
        if show_handles {
            for (i, handle) in g.handles(fade, side).into_iter().enumerate() {
                if let Some((x, y)) = handle {
                    for (r, color) in [
                        (5.2, ds.panel_dark),
                        (3.3, if i == 0 { ds.accent } else { ds.cyan }),
                    ] {
                        window.paint_quad(
                            fill(
                                Bounds::new(
                                    point(px(x - r), px(y - r)),
                                    size(px(2. * r), px(2. * r)),
                                ),
                                rgb(color),
                            )
                            .corner_radii(px(if i == 1 {
                                r
                            } else {
                                1.5
                            })),
                        );
                    }
                }
            }
        }
    }
}

/// Dibuja las curvas X de los crossfades activos sobre el tramo solapado en la pista.
pub(super) fn paint_crossfades<'a>(
    clips: impl Iterator<Item = &'a AudioClip> + Clone,
    bpm: f64,
    vp: Viewport,
    bounds: Bounds<Pixels>,
    layout: &TrackLayout,
    ds: &DesignSystem,
    window: &mut Window,
) {
    for to in clips.clone().filter(|c| !c.props.muted) {
        let Some(link) = to.processing.edit.crossfade else {
            continue;
        };
        for from in clips.clone().filter(|c| {
            !c.props.muted
                && c.track == to.track
                && c.id != to.id
                && c.crossfade_root() == link.from
        }) {
            let start_beat = from.start_beat.max(to.start_beat);
            let end_beat = from.end_beat(bpm).min(to.end_beat(bpm));
            if start_beat >= end_beat {
                continue;
            }
            let x0 = (f64::from(bounds.left()) + vp.x_at(start_beat)).max(f64::from(bounds.left()));
            let x1 = (f64::from(bounds.left()) + vp.x_at(end_beat)).min(f64::from(bounds.right()));
            if x1 - x0 < 4.0 {
                continue;
            }
            let Some(row_to) = layout.clip_row(to.track, to.id) else {
                continue;
            };
            let Some(row_from) = layout.clip_row(from.track, from.id) else {
                continue;
            };
            let inset = clip_frame::title_height(ds) + 4.0;
            let top = f32::from(bounds.top()) + row_from.top.min(row_to.top) + inset;
            let bottom = f32::from(bounds.top())
                + (row_from.top + row_from.height).max(row_to.top + row_to.height)
                - 5.0;
            let height = (bottom - top).max(8.0);
            let area = Bounds::new(
                point(px(x0 as f32), px(top)),
                size(px((x1 - x0) as f32), px(height)),
            );
            window.paint_quad(fill(area, gpui::rgba((ds.cyan << 8) | 0x16)));
            let pivot_frac = f32::from(link.center).clamp(1.0, 99.0) / 100.0;
            let sample_curve = |incoming: bool| -> Vec<(f32, f32)> {
                (0..=32)
                    .map(|i| {
                        let t = i as f32 / 32.0;
                        let x = if t <= pivot_frac {
                            0.5 * (t / pivot_frac)
                        } else {
                            1.0 - 0.5 * ((1.0 - t) / (1.0 - pivot_frac))
                        };
                        (t, if incoming { x } else { 1.0 - x })
                    })
                    .collect()
            };
            paint_curve(
                area,
                &CurvePath {
                    points: sample_curve(false),
                    color: ds.accent,
                    stroke_px: 1.7,
                    fill_alpha: 0x0,
                },
                0.0,
                window,
            );
            paint_curve(
                area,
                &CurvePath {
                    points: sample_curve(true),
                    color: ds.cyan,
                    stroke_px: 1.7,
                    fill_alpha: 0x0,
                },
                0.0,
                window,
            );
            let px_x = x0 + (x1 - x0) * f64::from(pivot_frac);
            let py = top + height * 0.5;
            window.paint_quad(
                fill(
                    Bounds::new(
                        point(px(px_x as f32 - 3.0), px(py - 3.0)),
                        size(px(6.0), px(6.0)),
                    ),
                    rgb(ds.cyan),
                )
                .corner_radii(px(3.0)),
            );
        }
    }
}
impl Timeline {
    pub(in crate::ui) fn dragging_fade(&self) -> bool {
        self.fade_drag.is_some()
    }

    pub(in crate::ui) fn hovering_fade_handle(&self, ds: &DesignSystem) -> bool {
        self.fade_drag.is_some()
            || self
                .probe
                .pointer
                .is_some_and(|p| self.fade_handle_at(p, ds).is_some())
    }

    pub(super) fn fade_handle_at(&self, at: Point<Pixels>, ds: &DesignSystem) -> Option<FadeDrag> {
        let id = self.clip_hover_at(at, ds.track_header_height)?.id;
        let clip = self
            .clip
            .iter()
            .chain(&self.other_audio_clips)
            .find(|c| c.id == id && !c.props.locked)?;
        let g = Geometry::new(
            clip,
            self.tempo.bpm(),
            self.viewport,
            self.lanes_bounds(),
            self.layout.as_ref()?,
            ds,
        )?;
        let mut nearest = None;
        let mut distance = f32::INFINITY;
        if f32::from(at.y) < g.top - 2.0 {
            return None;
        }
        for (side, fade) in clip.processing.edit.fades.into_iter().enumerate() {
            let max_d = if fade.active() {
                81.0
            } else if g.height < 28.0 {
                20.0
            } else {
                36.0
            };
            for (i, handle) in g.handles(fade, side).into_iter().enumerate() {
                if let Some((x, y)) = handle {
                    let d = (x - f32::from(at.x)).powi(2) + (y - f32::from(at.y)).powi(2);
                    if d <= max_d && d < distance {
                        distance = d;
                        nearest = Some(FadeDrag {
                            id,
                            side,
                            bend: i == 1,
                        });
                    }
                }
            }
        }
        nearest
    }
}
impl DawApp {
    pub(in crate::ui) fn begin_clip_fade(&mut self, at: Point<Pixels>, reset: bool) -> bool {
        let Some(drag) = self.timeline.fade_handle_at(at, &self.ds) else {
            return false;
        };
        if reset {
            if let Some(c) = self
                .timeline
                .clip
                .iter_mut()
                .chain(&mut self.timeline.other_audio_clips)
                .find(|c| c.id == drag.id)
            {
                let f = &mut c.processing.edit.fades[drag.side];
                if drag.bend {
                    f.bend = 0;
                } else {
                    *f = ClipFade::default();
                }
                let side = if drag.side == 0 {
                    "Fade In"
                } else {
                    "Fade Out"
                };
                self.status_message = if drag.bend {
                    format!("{side} · curva restablecida")
                } else {
                    format!("{side} eliminado")
                };
                self.publish_clip_edit();
                self.refresh_project_dirty();
            }
        } else {
            self.timeline.fade_drag = Some(drag);
        }
        true
    }
    pub(in crate::ui) fn move_clip_fade(&mut self, at: Point<Pixels>) -> bool {
        let tl = &mut self.timeline;
        let Some(drag) = tl.fade_drag else {
            return false;
        };
        let bounds = tl.lanes_bounds();
        let Some(clip) = tl
            .clip
            .iter_mut()
            .chain(&mut tl.other_audio_clips)
            .find(|c| c.id == drag.id && !c.props.locked)
        else {
            return true;
        };
        let Some(layout) = tl.layout.as_ref() else {
            return true;
        };
        let Some(g) = Geometry::new(clip, tl.tempo.bpm(), tl.viewport, bounds, layout, &self.ds)
        else {
            return true;
        };
        let other = clip.processing.edit.fades[1 - drag.side];
        let clip_origin_us = g.origin.round() as i64;
        let clip_end_us = (g.origin + g.duration).round() as i64;
        let f = &mut clip.processing.edit.fades[drag.side];
        let previous = *f;
        if drag.bend {
            let gain = (1. - (f32::from(at.y) - g.top) / g.height).clamp(1. / 17., 16. / 17.);
            f.bend = (25. * (gain / (1. - gain)).log2())
                .round()
                .clamp(-100., 100.) as i8;
        } else {
            let fraction = ((f64::from(at.x) - g.left) / g.width).clamp(0., 1.);
            let length = if drag.side == 0 {
                fraction
            } else {
                1. - fraction
            };
            if length * g.width <= 4. {
                *f = ClipFade::default();
            } else {
                let mut pivot = (g.origin + fraction * g.duration).round() as i64;
                if other.active() {
                    if drag.side == 0 {
                        pivot = pivot.min(other.start_us);
                    } else {
                        pivot = pivot.max(other.end_us);
                    }
                }
                let (first, last) = if drag.side == 0 {
                    (clip_origin_us, pivot.clamp(clip_origin_us, clip_end_us))
                } else {
                    (pivot.clamp(clip_origin_us, clip_end_us), clip_end_us)
                };
                if last <= first {
                    *f = ClipFade::default();
                } else {
                    f.start_us = first;
                    f.end_us = last;
                }
            }
        }
        if *f != previous {
            let side = if drag.side == 0 {
                "Fade In"
            } else {
                "Fade Out"
            };
            self.status_message = format!(
                "{side} · {:.1} ms · curva {:+}",
                (f.end_us - f.start_us) as f64 / 1000.,
                f.bend
            );
            self.publish_clip_edit();
            self.refresh_project_dirty();
        }
        true
    }
}
