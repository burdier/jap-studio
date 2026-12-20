//! Lightweight editing guides use the engraving's anchors, including time over rests.
use super::super::grid_background::{label, rectangle};
use crate::ui::{DesignSystem, piano_roll::score::Page};
use elevate::musical::{notation::staff_step, pitch::note_name, time::Meter};
use gpui::{App, Bounds, Pixels, Window, point, px};

pub(super) struct Guides<'a> {
    pub page: &'a Page,
    pub bounds: Bounds<Pixels>,
    pub meter: Meter,
    pub first: i64,
    pub ds: &'a DesignSystem,
}

impl Guides<'_> {
    pub fn ruler(&self, window: &mut Window, cx: &mut App) {
        let (rect, scale) = self.page.layout(self.bounds);
        let top = self.bounds.top();
        let show = Page::has_ruler(self.bounds);
        let bar = self.meter.ticks_per_bar();
        let beat = self.meter.ticks_per_beat();
        let mut last_label = None;
        if show {
            rectangle(
                window,
                self.bounds.left(),
                top,
                f32::from(self.bounds.size.width),
                22.,
                (self.ds.panel_dark << 8) | 0xcf,
            );
            rectangle(
                window,
                self.bounds.left(),
                top + px(21.),
                f32::from(self.bounds.size.width),
                1.,
                (self.ds.border << 8) | 0xba,
            );
            label(
                window,
                cx,
                &self.meter.label(),
                point(rect.left() + px(3.), top + px(3.)),
                self.ds.muted,
                11.,
            );
        }
        for local in (0..self.page.span).step_by(beat as usize) {
            let bar_start = local % bar == 0;
            let x = rect.left() + px(self.page.x(local as f32) * scale);
            let y = if show { top + px(22.) } else { top };
            rectangle(
                window,
                x,
                y,
                1.,
                f32::from(self.bounds.bottom() - y),
                (self.ds.muted << 8) | if bar_start { 0x40 } else { 0x1b },
            );
            if !show {
                continue;
            }
            let color = if bar_start {
                self.ds.accent
            } else {
                self.ds.muted
            };
            let h = if bar_start { 9. } else { 5. };
            rectangle(window, x, top + px(22. - h), 1., h, (color << 8) | 0xb0);
            if last_label.is_some_and(|left| x < left + px(36.)) {
                continue;
            }
            let text = format!(
                "{}.{}",
                (self.first + local) / bar + 1,
                (local % bar) / beat + 1
            );
            label(
                window,
                cx,
                &text,
                point(x + px(4.), top + px(3.)),
                color,
                11.,
            );
            last_label = Some(x);
        }
    }

    pub fn cursor(
        &self,
        window: &mut Window,
        cx: &mut App,
        tick: i64,
        pitch: u8,
        flat: bool,
        (baseline, bottom): (f32, i32),
    ) {
        let (rect, scale) = self.page.layout(self.bounds);
        let x = rect.left() + px(self.page.x((tick - self.first) as f32) * scale);
        let rows = staff_step(pitch, flat) - bottom;
        let line = |step: i32| rect.top() + px((baseline - step as f32 * 0.5) * scale);
        rectangle(
            window,
            x,
            self.bounds.top(),
            1.,
            f32::from(self.bounds.size.height),
            (self.ds.accent << 8) | 0x80,
        );
        // Ledger lines extend from the nearest outside line to the ghost note.
        for step in (rows.min(0)..=rows.max(8)).filter(|s| s % 2 == 0 && !(0..=8).contains(s)) {
            rectangle(
                window,
                x - px(scale),
                line(step),
                scale * 2.,
                1.5,
                (self.ds.accent << 8) | 0xc0,
            );
        }
        let name = if flat {
            let names = [
                "C", "D♭", "D", "E♭", "E", "F", "G♭", "G", "A♭", "A", "B♭", "B",
            ];
            format!(
                "{}{}",
                names[(pitch % 12) as usize],
                i32::from(pitch / 12) - 1
            )
        } else {
            note_name(pitch)
        };
        let left = (x + px(scale * 0.95)).min(self.bounds.right() - px(42.));
        let y = (line(rows) - px(20.)).max(self.bounds.top() + px(3.));
        label(window, cx, &name, point(left, y), self.ds.accent, 12.);
    }
}
