//! Snap guide shared by Arrangement and piano roll.
//! Intent: the target line appears and intensifies as you approach it.
//! Capture: the edge turns accent-colored and flashes once; on release, another flash confirms.
//! Rendering only; musical position is decided by the gesture controller.
use crate::ui::{
    DesignSystem,
    time_grid::{TimeGrid, magnet::MagnetHit, musical::beat_label},
};
use elevate::musical::time::Meter;
use gpui::{App, Bounds, Pixels, TextRun, Window, fill, point, px, rgb, rgba, size};
use std::time::{Duration, Instant};

const FLASH: Duration = Duration::from_millis(340);

#[derive(Clone, Default)]
pub(in crate::ui) struct SnapGuide {
    /// Current edge of the dragged block (start of the clip or notes).
    edge: Option<f64>,
    hit: Option<MagnetHit>,
    flash: Option<(f64, Instant)>,
}

impl SnapGuide {
    /// Updates during dragging; flashes only when entering a new line.
    pub fn track(&mut self, edge: f64, hit: Option<MagnetHit>) {
        if let Some(hit) = hit.filter(|hit| hit.captured) {
            let already = self
                .hit
                .is_some_and(|previous| previous.captured && previous.target == hit.target);
            if !already {
                self.flash = Some((hit.target, Instant::now()));
            }
        }
        self.edge = Some(edge);
        self.hit = hit;
    }

    /// End of gesture: confirms the final position (if any) and dismisses the guide.
    pub fn land(&mut self, beat: Option<f64>) {
        self.edge = None;
        self.hit = None;
        if let Some(beat) = beat {
            self.flash = Some((beat, Instant::now()));
        }
    }

    /// End of gesture without musical change: if snapped, confirms that line.
    pub fn release(&mut self) {
        let captured = self.hit.filter(|hit| hit.captured).map(|hit| hit.target);
        self.land(captured);
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// Requests frames only while the flash lasts.
    pub fn animating(&self) -> bool {
        self.flash.is_some_and(|(_, at)| at.elapsed() < FLASH)
    }

    pub fn paint(
        &self,
        axis: TimeGrid,
        area: Bounds<Pixels>,
        meter: Meter,
        design: &DesignSystem,
        window: &mut Window,
        cx: &mut App,
    ) {
        let x_at = |beat: f64| area.left() + px(axis.x_at(beat).round() as f32);
        let visible = |x: Pixels| x >= area.left() - px(16.0) && x <= area.right() + px(16.0);
        let column = |x: Pixels, width: f32, color: u32, window: &mut Window| {
            window.paint_quad(fill(
                Bounds::new(
                    point(x - px(width / 2.0), area.top()),
                    size(px(width), area.size.height),
                ),
                rgba(color),
            ));
        };
        let accent = design.accent;
        // Flash: ring that expands and fades from the reached line.
        if let Some((beat, at)) = self.flash {
            let t = at.elapsed().as_secs_f32() / FLASH.as_secs_f32();
            let x = x_at(beat);
            if t < 1.0 && visible(x) {
                let fade = (1.0 - t) * (1.0 - t);
                column(
                    x,
                    3.0 + 22.0 * t,
                    (accent << 8) | (fade * 70.0) as u32,
                    window,
                );
                column(
                    x,
                    2.0 + 6.0 * t,
                    (accent << 8) | (fade * 150.0) as u32,
                    window,
                );
            }
        }
        let Some(edge) = self.edge else {
            return;
        };
        let captured = self.hit.is_some_and(|hit| hit.captured);
        // Intent: target line brightens according to proximity.
        if let Some(hit) = self.hit.filter(|hit| !hit.captured) {
            let x = x_at(hit.target);
            if visible(x) {
                let alpha = 40.0 + 150.0 * hit.proximity;
                column(x, 1.0, (accent << 8) | alpha as u32, window);
                let cap = 4.0 + 6.0 * hit.proximity;
                for y in [area.top(), area.bottom() - px(2.0)] {
                    window.paint_quad(fill(
                        Bounds::new(point(x - px(cap / 2.0), y), size(px(cap), px(2.0))),
                        rgba((accent << 8) | alpha as u32),
                    ));
                }
            }
        }
        // Current edge: makes clear where the block starts while dragging.
        let x = x_at(edge);
        if !visible(x) {
            return;
        }
        if captured {
            column(x, 7.0, (accent << 8) | 0x38, window);
            column(x, 2.0, (accent << 8) | 0xff, window);
        } else {
            column(x, 1.0, (design.text << 8) | 0xb0, window);
        }
        let text = beat_label(edge, meter);
        let (background, foreground) = if captured {
            (accent, design.panel_dark)
        } else {
            (design.panel, design.text)
        };
        let run = TextRun {
            len: text.len(),
            font: window.text_style().font(),
            color: rgb(foreground).into(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let font = px(design.font_size_xs);
        let line = window
            .text_system()
            .shape_line(text.into(), font, &[run], None);
        let origin = point(x + px(4.0), area.top() + px(3.0));
        window.paint_quad(
            fill(
                Bounds::new(origin, size(line.width + px(8.0), font + px(5.0))),
                rgb(background),
            )
            .corner_radii(px(3.0)),
        );
        if let Err(error) = line.paint(
            origin + point(px(4.0), px(2.0)),
            font + px(1.0),
            gpui::TextAlign::Left,
            None,
            window,
            cx,
        ) {
            eprintln!("Could not draw snap guide: {error}");
        }
    }
}
