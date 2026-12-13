//! Log-frequency geometry shared by native analyzers, EQs and filters.
//! FFT energy is absolute dBFS. Transfer functions use relative gain around unity.
use super::curve_overlay::{CurveModel, CurvePath};
use gpui::{App, Bounds, Pixels, SharedString, TextRun, Window, point, px, rgb};

pub fn x(hz: f32) -> f32 {
    (hz.clamp(20., 20000.) / 20.).log10() / 3.
}
pub fn hz(x: f32) -> f32 {
    20. * 1000f32.powf(x.clamp(0., 1.))
}
pub fn gain_y(db: f32) -> f32 {
    (0.5 + db / 48.).clamp(0., 1.)
}
pub fn gain_db(y: f32) -> f32 {
    (y.clamp(0., 1.) - 0.5) * 48.
}
pub fn magnitude_y(mag: f32) -> f32 {
    gain_y(20. * mag.max(1e-6).log10())
}
pub fn grid_x() -> [f32; 8] {
    [50., 100., 200., 500., 1000., 2000., 5000., 10000.].map(x)
}
pub const GRID_Y: [f32; 3] = [0.25, 0.5, 0.75];
pub fn labels() -> Vec<SharedString> {
    ["20 Hz", "200", "2k", "20k"].map(Into::into).to_vec()
}

pub fn response() -> CurveModel {
    CurveModel {
        axes: Axes::Gain,
        grid_x: grid_x().into(),
        grid_y: GRID_Y.into(),
        baseline: Some(gain_y(0.)),
        x_labels: labels(),
        height_px: 124.,
        ..Default::default()
    }
}
#[derive(Clone, Debug)]
pub struct Trace {
    pub path: CurvePath,
    pub input: bool,
}

pub struct Overlay {
    pub traces: Vec<Trace>,
    pub response_visible: bool,
}

impl Overlay {
    pub fn apply(self, model: &mut CurveModel) {
        model.axes = Axes::Both;
        model.spectrum = self.traces;
        // The handles remain usable even when the response layer is hidden.
        if !self.response_visible {
            model.curves.clear();
        }
    }
}

pub fn trace(levels: &[f32], upper_hz: f32, color: u32, input: bool) -> Trace {
    // The FFT covers up to Nyquist. Never stretch a low-rate recording to 20 kHz.
    let step = x(upper_hz) / levels.len().max(1) as f32;
    let points = levels
        .iter()
        .enumerate()
        .map(|(i, &level)| ((i as f32 + 0.5) * step, level))
        .collect();
    Trace {
        input,
        path: CurvePath {
            points,
            color,
            stroke_px: if input { 1.25 } else { 1.6 },
            fill_alpha: if input { 0 } else { 52 },
        },
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub enum Axes {
    #[default]
    None,
    Gain,
    Signal,
    Both,
}

impl Axes {
    /// Keep short in-strip previews free of labels. The plot still spans the
    /// full width, so pointer coordinates and crossover handles stay aligned.
    pub fn paint(self, bounds: Bounds<Pixels>, color: u32, window: &mut Window, cx: &mut App) {
        if matches!(self, Self::None)
            || bounds.size.height < px(86.)
            || bounds.size.width < px(210.)
        {
            return;
        }
        let height = px(12.);
        for (right, labels) in [
            (false, ["+24 dB", "+12", "0", "−12", "−24"]),
            (true, ["0 dBFS", "−21", "−42", "−63", "−84"]),
        ] {
            if (right && matches!(self, Self::Gain)) || (!right && matches!(self, Self::Signal)) {
                continue;
            }
            for (i, text) in labels.into_iter().enumerate() {
                let run = TextRun {
                    len: text.len(),
                    font: window.text_style().font(),
                    color: rgb(color).into(),
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                };
                let line = window
                    .text_system()
                    .shape_line(text.into(), px(10.), &[run], None);
                let left = if right {
                    bounds.right() - line.width - px(4.)
                } else {
                    bounds.left() + px(4.)
                };
                let top = (bounds.top() + bounds.size.height * (i as f32 / 4.) - height * 0.5)
                    .clamp(bounds.top(), bounds.bottom() - height);
                let _ = line.paint(
                    point(left, top),
                    height,
                    gpui::TextAlign::Left,
                    None,
                    window,
                    cx,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn drag_and_plot_agree_at_decades_and_gain_marks() {
        for (i, f) in [20., 200., 2000., 20000.].into_iter().enumerate() {
            assert!((x(f) - i as f32 / 3.).abs() < 1e-5);
            assert!((hz(x(f)) - f).abs() < 0.02);
        }
        assert_eq!(magnitude_y(1.), 0.5);
        for db in [-24., -12., 0., 12., 24.] {
            assert_eq!(gain_db(gain_y(db)), db);
        }
    }
    #[test]
    fn low_rate_fft_stops_at_nyquist() {
        let t = trace(&[0.2; 64], 8000., 0, false);
        let last = hz(t.path.points.last().unwrap().0);
        assert!((7500.0..8000.).contains(&last));
    }
}
