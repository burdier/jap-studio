//! Waveform, selection and navigation use source-frame coordinates throughout.
use super::*;
use gpui::relative;

impl DawApp {
    pub(super) fn sample_wave(
        &self,
        c: &AudioClip,
        cursor: Option<usize>,
        cx: &mut Context<Self>,
    ) -> Div {
        let e = &self.timeline.sample_editor;
        let ds = &self.ds;
        let rate = f64::from(c.file.sample_rate).max(1.0);
        let (a, b) = e.span(c, e.selection);
        let (va, vb) = e.span(c, e.zoom);
        let has_selection = e.selection.is_some();
        let tool = e.tool;
        let chord_cuts = e.chord_draft(c).map(|d| d.cuts.clone()).unwrap_or_default();
        let chord_count = chord_cuts.len().saturating_sub(1);
        let hover_frame = e.hover_frame;
        let tab = e.tab;
        let file = c.file.clone();
        let bounds = e.bounds.clone();
        let accent = ds.accent;
        let signal = ds.cyan;
        let warning = ds.warning;
        let orange = ds.orange;
        let mpc_slice_frames = if tab == AudioPage::Chop {
            e.waveform.chop_cuts(&c.file)
        } else {
            Default::default()
        };
        let grid = ds.grid;
        let cursor_color = ds.text;
        let surface_bg = ds.arrangement_surface();
        let header_bg = ds.arrangement_header();
        let border_col = ds.frame_border();

        let (lo, hi) = e.visible(c);
        let data = e.waveform.for_file(&c.file);
        let channels = if data.as_ref().is_some_and(|map| !map.mono) {
            2
        } else {
            1
        };
        let marks = (f32::from(bounds.get().size.width) / 112.)
            .floor()
            .clamp(2., 16.) as usize;
        let time_ruler = div()
            .flex()
            .h(px(21.))
            .flex_shrink_0()
            .bg(rgb(header_bg))
            .border_b_1()
            .border_color(rgb(border_col))
            .items_center()
            .font_family("monospace")
            .text_size(px(10.))
            .text_color(rgb(ds.muted))
            .child(div().w(px(34.)).text_center().child("dB"))
            .child(
                div()
                    .flex_1()
                    .relative()
                    .h_full()
                    .overflow_hidden()
                    .children((0..=marks).map(|i| {
                        let at = (vb - va) * i / marks;
                        let tick = if vb - va < (rate / 100.) as usize {
                            format!("{} smp", va - lo + at)
                        } else {
                            clock(va - lo + at, rate)
                        };
                        div()
                            .absolute()
                            .top(px(3.))
                            .when_else(
                                i == marks,
                                |v| v.right(px(4.)),
                                |v| v.left(relative(i as f32 / marks as f32)).pl(px(4.)),
                            )
                            .child(tick)
                    })),
            );
        let db_scale = div()
            .w(px(34.))
            .flex_shrink_0()
            .flex()
            .flex_col()
            .bg(rgb(header_bg))
            .text_size(px(10.))
            .text_color(rgb(ds.muted))
            .children((0..channels).map(|lane| {
                let channel = if channels == 1 {
                    "M"
                } else if lane == 0 {
                    "L"
                } else {
                    "R"
                };
                div()
                    .flex_1()
                    .min_h_0()
                    .relative()
                    .overflow_hidden()
                    .border_b_1()
                    .border_color(rgb(border_col))
                    .child(
                        div()
                            .absolute()
                            .top(px(1.))
                            .w_full()
                            .text_center()
                            .child("0"),
                    )
                    .child(
                        div()
                            .absolute()
                            .top(relative(0.5))
                            .mt(px(-7.))
                            .w_full()
                            .text_center()
                            .text_color(rgb(signal))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .child(channel),
                    )
                    .child(
                        div()
                            .absolute()
                            .bottom(px(1.))
                            .w_full()
                            .text_center()
                            .child("0"),
                    )
                    .when(
                        f32::from(bounds.get().size.height) / channels as f32 > 100.,
                        |v| {
                            v.children([0.25, 0.75].into_iter().map(|y| {
                                div()
                                    .absolute()
                                    .top(relative(y))
                                    .mt(px(-7.))
                                    .w_full()
                                    .text_center()
                                    .child("−6")
                            }))
                        },
                    )
            }));

        let wave_canvas = div()
            .id("sample-editor-wave")
            .flex_1()
            .h_full()
            .bg(rgb(surface_bg))
            .cursor(match tool {
                SampleTool::Select => gpui::CursorStyle::IBeam,
                SampleTool::Scissors => gpui::CursorStyle::Crosshair,
            })
            .child(
                canvas(
                    move |rect, _, _| bounds.set(rect),
                    move |rect, _, win, _| {
                        let width = f32::from(rect.size.width).max(1.) as usize;
                        let height = f32::from(rect.size.height);
                        let scale = width as f64 / vb.saturating_sub(va).max(1) as f64;
                        let xpos = |frame: usize| {
                            ((frame as f64 - va as f64) * scale).clamp(0., width as f64) as f32
                        };
                        let paint =
                            |win: &mut gpui::Window, x: f32, y: f32, w: f32, h: f32, col: u32| {
                                if w > 0.0 && h > 0.0 {
                                    win.paint_quad(fill(
                                        Bounds::new(
                                            point(rect.left() + px(x), rect.top() + px(y)),
                                            size(px(w), px(h)),
                                        ),
                                        rgba(col),
                                    ))
                                }
                            };

                        for i in 1..marks {
                            let x = width as f32 * i as f32 / marks as f32;
                            paint(win, x, 0., 1., height, (grid << 8) | 0x78);
                        }
                        let lane_height = height / channels as f32;
                        for lane in 0..channels {
                            let top = lane as f32 * lane_height;
                            paint(win, 0., top, width as f32, 1., (border_col << 8) | 0xff);
                            for (y, alpha) in [(0.25, 0x48), (0.5, 0xb0), (0.75, 0x48)] {
                                paint(
                                    win,
                                    0.,
                                    top + y * lane_height,
                                    width as f32,
                                    1.,
                                    (grid << 8) | alpha,
                                );
                            }
                        }
                        let span = vb - va;
                        if let Some(data) = &data
                            && span > 0
                        {
                            let mut previous = [0.; 2];
                            for x in 0..width {
                                let start = va + span * x / width;
                                let end = (va + span * (x + 1) / width).max(start + 1).min(vb);
                                let levels = data.levels(&file.frames, start, end);
                                for lane in 0..channels {
                                    let center = (lane as f32 + 0.5) * lane_height;
                                    let y = |v: f32| center - v.clamp(-1., 1.) * lane_height * 0.49;
                                    if span <= width {
                                        // Join signed samples, including DC, instead of drawing
                                        // a vertical stick to zero for each single frame.
                                        let t = x as f64 * span as f64 / width as f64;
                                        let p = file.frames[start][lane];
                                        let q = file.frames[(start + 1).min(vb - 1)][lane];
                                        let v = y(p + (q - p) * t.fract() as f32);
                                        let last = if x == 0 { v } else { previous[lane] };
                                        paint(
                                            win,
                                            x as f32,
                                            v.min(last),
                                            1.,
                                            (v - last).abs() + 1.,
                                            (signal << 8) | 0xff,
                                        );
                                        previous[lane] = v;
                                        if span <= width / 6
                                            && (x == 0
                                                || (x - 1) * span / width != x * span / width)
                                        {
                                            paint(
                                                win,
                                                x as f32 - 1.,
                                                y(p) - 1.5,
                                                3.,
                                                3.,
                                                (signal << 8) | 0xff,
                                            );
                                        }
                                        continue;
                                    }
                                    let peak = levels[lane];
                                    let rms = (peak.energy / (end - start) as f32).sqrt();
                                    let high = y(peak.max);
                                    let low = y(peak.min);
                                    paint(
                                        win,
                                        x as f32,
                                        high,
                                        1.,
                                        (low - high).max(1.),
                                        (signal << 8) | 0x94,
                                    );
                                    let upper = y(rms).max(high);
                                    let lower = y(-rms).min(low);
                                    paint(
                                        win,
                                        x as f32,
                                        upper,
                                        1.,
                                        (lower - upper).max(1.),
                                        (signal << 8) | 0xff,
                                    );
                                }
                            }
                        }
                        // Dim everything outside the selection + edges with handles
                        if has_selection {
                            let sx0 = xpos(a);
                            let sx1 = xpos(b);
                            paint(win, 0., 0., sx0, height, 0x00000058);
                            paint(
                                win,
                                sx1,
                                0.,
                                (width as f32 - sx1).max(0.),
                                height,
                                0x00000058,
                            );
                            paint(win, sx0, 0., sx1 - sx0, height, (accent << 8) | 0x20);
                            for frame in [a, b].into_iter().filter(|f| (va..=vb).contains(f)) {
                                let x = xpos(frame);
                                let ex = x.min(width.saturating_sub(2) as f32);
                                paint(win, ex, 0., 1.5, height, (accent << 8) | 0xe5);
                                paint(win, (ex - 3.).max(0.), 0., 7., 5., (accent << 8) | 0xff);
                            }
                        }

                        // Hover guide (amber for Scissors / subtle for Select)
                        if let Some(frame) = hover_frame.filter(|f| (va..=vb).contains(f)) {
                            let hx = xpos(frame);
                            match tool {
                                SampleTool::Scissors => {
                                    paint(win, hx, 0., 1.5, height, (warning << 8) | 0xee);
                                    paint(
                                        win,
                                        (hx - 4.).max(0.),
                                        0.,
                                        9.,
                                        6.,
                                        (warning << 8) | 0xff,
                                    );
                                }
                                SampleTool::Select => {
                                    paint(win, hx, 0., 1.0, height, (cursor_color << 8) | 0x38);
                                }
                            }
                        }

                        for &frame in chord_cuts
                            .iter()
                            .skip(1)
                            .take(chord_count.saturating_sub(1))
                        {
                            if (va..=vb).contains(&frame) {
                                let x = xpos(frame);
                                paint(win, x, 0., 1.5, height, (warning << 8) | 0xc0);
                                paint(win, x - 3., 0., 7., 6., (warning << 8) | 0xff);
                            }
                        }
                        // MPC Chop slice markers when the MPC tab is open
                        for &frame in mpc_slice_frames.iter() {
                            if (va..=vb).contains(&frame) {
                                let x = xpos(frame);
                                paint(win, x, 0., 1.5, height, (orange << 8) | 0xdc);
                                paint(win, (x - 3.).max(0.), 0., 7., 5., (orange << 8) | 0xff);
                            }
                        }
                        // Audition playhead cursor
                        if let Some(frame) = cursor.filter(|f| (va..=vb).contains(f)) {
                            let cx_pos = xpos(frame);
                            paint(win, cx_pos, 0., 1.5, height, (cursor_color << 8) | 0xff);
                            paint(
                                win,
                                (cx_pos - 3.).max(0.),
                                0.,
                                7.,
                                4.,
                                (cursor_color << 8) | 0xff,
                            );
                        }
                    },
                )
                .size_full(),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, ev: &gpui::MouseDownEvent, _, cx| {
                    if let Some(p) = this.sample_position(ev.position.x) {
                        if chord_count > 0 {
                            let e = &mut this.timeline.sample_editor;
                            let tolerance = (8. * (vb - va) as f32
                                / f32::from(e.bounds.get().size.width).max(1.))
                                as usize;
                            if let Some(d) = &mut e.chords {
                                d.dragging = (1..d.cuts.len() - 1)
                                    .min_by_key(|i| d.cuts[*i].abs_diff(p))
                                    .filter(|i| d.cuts[*i].abs_diff(p) <= tolerance);
                            }
                        } else if this.timeline.sample_editor.tool == SampleTool::Scissors {
                            this.split_sample_at_frame(p);
                        } else {
                            let e = &mut this.timeline.sample_editor;
                            if ev.click_count == 2 {
                                e.selection = None;
                                e.anchor = None;
                            } else {
                                let width = f32::from(e.bounds.get().size.width).max(1.);
                                let tolerance = (6. * (vb - va) as f32 / width).ceil() as usize;
                                let other_edge = if has_selection
                                    && p.abs_diff(a).min(p.abs_diff(b)) <= tolerance
                                {
                                    Some(if p.abs_diff(a) <= p.abs_diff(b) { b } else { a })
                                } else {
                                    None
                                };
                                if other_edge.is_none() {
                                    e.selection = None;
                                }
                                e.anchor = Some(other_edge.unwrap_or(p));
                            }
                        }
                        cx.stop_propagation();
                        cx.notify();
                    }
                }),
            )
            .on_mouse_move(cx.listener(move |this, ev: &gpui::MouseMoveEvent, _, cx| {
                let pos = this.sample_position(ev.position.x);
                let prev = this.timeline.sample_editor.hover_frame;
                this.timeline.sample_editor.hover_frame = pos;
                let mut dirty = pos != prev;
                if chord_count > 0 {
                    let e = &mut this.timeline.sample_editor;
                    if ev.dragging()
                        && let Some(d) = &mut e.chords
                        && let Some(i) = d.dragging
                        && let Some(p) = pos
                    {
                        let value = p.clamp(d.cuts[i - 1] + 1, d.cuts[i + 1] - 1);
                        if d.cuts[i] != value {
                            d.cuts[i] = value;
                            e.silence();
                            dirty = true;
                        }
                    }
                } else if ev.dragging()
                    && this.timeline.sample_editor.tool == SampleTool::Select
                    && let (Some(a), Some(b)) = (this.timeline.sample_editor.anchor, pos)
                    && a != b
                {
                    this.timeline.sample_editor.selection = Some((a.min(b), a.max(b)));
                    dirty = true;
                }
                if dirty {
                    cx.notify();
                }
            }))
            .on_scroll(cx.listener(|this, ev: &gpui::ScrollEvent, _, cx| {
                let dy = match ev.delta {
                    ScrollDelta::Lines(p) => p.y,
                    ScrollDelta::Pixels(p) => f32::from(p.y) / 24.0,
                };
                if dy.abs() > 0.01 {
                    let factor = if dy > 0.0 { 0.72 } else { 1.38 };
                    let anchor = this.sample_position(ev.position.x);
                    this.zoom_sample_by(factor, anchor);
                    cx.stop_propagation();
                    cx.notify();
                }
            }));

        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .overflow_hidden()
            .child(time_ruler)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .child(db_scale)
                    .child(wave_canvas),
            )
            .child(self.sample_overview(c, (lo, hi), (va, vb), cx))
    }

    fn sample_overview(
        &self,
        c: &AudioClip,
        (lo, hi): (usize, usize),
        (va, vb): (usize, usize),
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let e = &self.timeline.sample_editor;
        let bounds = e.overview.clone();
        let data = e.waveform.for_file(&c.file);
        let file = c.file.clone();
        let accent = self.ds.accent;
        let muted = self.ds.muted;
        div()
            .h(px(27.))
            .ml(px(34.))
            .flex_shrink_0()
            .bg(rgb(self.ds.arrangement_header()))
            .id("sample-overview")
            .cursor_pointer()
            .overflow_hidden()
            .child(
                canvas(
                    move |rect, _, _| bounds.set(rect),
                    move |rect, _, win, _| {
                        let Some(data) = &data else { return };
                        let span = hi - lo;
                        if span == 0 {
                            return;
                        }
                        let w = f32::from(rect.size.width).max(1.) as usize;
                        let h = f32::from(rect.size.height);
                        let mut bar = |x: f32, y: f32, width: f32, height: f32, color: u32| {
                            win.paint_quad(fill(
                                Bounds::new(
                                    point(rect.left() + px(x), rect.top() + px(y)),
                                    size(px(width), px(height)),
                                ),
                                rgba(color),
                            ));
                        };
                        for x in 0..w {
                            let start = lo + x * span / w;
                            let end = (lo + (x + 1) * span / w).max(start + 1).min(hi);
                            let [l, r] = data.levels(&file.frames, start, end);
                            let level = l.max.max(r.max).max(-l.min).max(-r.min).min(1.) * h * 0.44;
                            bar(
                                x as f32,
                                h / 2. - level,
                                1.,
                                (level * 2.).max(1.),
                                (muted << 8) | 0xa8,
                            );
                        }
                        let start = (va - lo) as f32 / span as f32 * w as f32;
                        let width = ((vb - va) as f32 / span as f32 * w as f32).max(2.);
                        bar(start, 0., width, h, (accent << 8) | 0x28);
                        bar(start, 0., width, 1., (accent << 8) | 0xe0);
                        bar(start, 0., 2., h, (accent << 8) | 0xff);
                        bar(start + width - 2., 0., 2., h, (accent << 8) | 0xff);
                    },
                )
                .size_full(),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, ev: &gpui::MouseDownEvent, _, cx| {
                    if ev.click_count == 2 {
                        this.timeline.sample_editor.zoom = None;
                    } else {
                        if va == lo && vb == hi {
                            this.zoom_sample_by(0.25, None);
                        }
                        this.move_sample_view(ev.position.x);
                    }
                    this.timeline.sample_editor.navigating = true;
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .on_mouse_move(cx.listener(|this, ev: &gpui::MouseMoveEvent, _, cx| {
                if ev.dragging() && this.timeline.sample_editor.navigating {
                    this.move_sample_view(ev.position.x);
                    cx.notify();
                }
            }))
    }
}
