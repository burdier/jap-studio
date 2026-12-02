//! Separadores (splitters) reutilizables con indicador visual de redimensionado entre módulos flotantes.
use crate::ui::DesignSystem;
use gpui::{CursorStyle, Div, div, prelude::*, px, rgb};

#[derive(Debug, Clone, Copy, PartialEq)]
pub(in crate::ui) enum SplitDrag {
    Tejer {
        start_x: f32,
        start_width: f32,
        max_width: f32,
    },
    Explorer {
        start_x: f32,
        start_width: f32,
    },
    TrackHeaders {
        start_x: f32,
        start_width: f32,
    },
    DrumWorkspace {
        start_x: f32,
        start_ratio: f32,
    },
    WorkspaceVertical {
        start_y: f32,
        start_ratio: f32,
    },
    TransportHeight {
        start_y: f32,
        start_height: f32,
    },
    TrackHeight {
        track_id: elevate::musical::track::TrackId,
        start_y: f32,
        start_height: f32,
    },
}

/// Divisor vertical (izquierda ↔ derecha) entre módulos flotantes con píldora indicadora.
pub(in crate::ui) fn vertical_splitter(ds: &DesignSystem, active: bool) -> Div {
    let pill_color = if active { ds.accent } else { ds.muted };
    let track_line = if active {
        ds.accent
    } else {
        ds.module_border()
    };
    div()
        .relative()
        .w(px(7.0))
        .h_full()
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .bg(rgb(ds.gutter_color()))
        .cursor(CursorStyle::ResizeLeftRight)
        .child(
            div()
                .w(px(1.0))
                .h_full()
                .bg(rgb(track_line))
                .opacity(if active { 0.85 } else { 0.45 }),
        )
        .child(
            div()
                .absolute()
                .w(px(3.0))
                .h(px(30.0))
                .rounded(px(2.0))
                .bg(rgb(pill_color)),
        )
}

/// Divisor horizontal compacto (arriba ↕ abajo, altura reducida) con píldora indicadora.
pub(in crate::ui) fn horizontal_splitter(ds: &DesignSystem, active: bool) -> Div {
    let pill_color = if active { ds.accent } else { ds.muted };
    let track_line = if active {
        ds.accent
    } else {
        ds.module_border()
    };
    div()
        .relative()
        .h(px(7.0))
        .w_full()
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .bg(rgb(ds.gutter_color()))
        .cursor(CursorStyle::ResizeUpDown)
        .child(
            div()
                .h(px(1.0))
                .w_full()
                .bg(rgb(track_line))
                .opacity(if active { 0.85 } else { 0.45 }),
        )
        .child(
            div()
                .absolute()
                .w(px(40.0))
                .h(px(3.0))
                .rounded(px(2.0))
                .bg(rgb(pill_color)),
        )
}
