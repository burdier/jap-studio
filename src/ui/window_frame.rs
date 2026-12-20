//! Main and detached windows share the same frame and input ownership.
use gpui::{
    App, Bounds, Decorations, Pixels, SharedString, TitlebarOptions, Window, WindowBounds,
    WindowDecorations, WindowOptions, px, size,
};

pub(super) fn options(
    title: impl Into<SharedString>,
    width: f32,
    height: f32,
    cx: &App,
) -> WindowOptions {
    let bounds = Bounds::centered(None, size(px(width), px(height)), cx);
    frame_options(std::env::consts::OS, title.into(), bounds)
}

fn frame_options(os: &str, title: SharedString, bounds: Bounds<Pixels>) -> WindowOptions {
    let custom = os == "linux";
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        // A missing titlebar also hides the native buttons on macOS and Windows.
        titlebar: Some(TitlebarOptions {
            title: Some(title),
            appears_transparent: custom,
            ..Default::default()
        }),
        window_decorations: custom.then_some(WindowDecorations::Client),
        app_id: Some("hay-daw".into()),
        ..Default::default()
    }
}

pub(super) fn draws_controls(window: &Window) -> bool {
    // A Linux compositor can still supply its own frame.
    cfg!(target_os = "linux") && matches!(window.window_decorations(), Decorations::Client { .. })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_windows_keep_the_caption_and_system_actions() {
        for os in ["macos", "windows"] {
            for name in [
                "Jap Studio",
                "Jap Studio · Piano roll",
                "Jap Studio · Mixer",
            ] {
                let opts = frame_options(os, name.into(), Bounds::default());
                let bar = opts.titlebar.expect("native titlebar");
                assert_eq!(bar.title.as_deref(), Some(name));
                assert!(!bar.appears_transparent);
                assert!(bar.traffic_light_position.is_none());
                assert!(!opts.app_owns_titlebar_drag);
                assert!(opts.is_movable && opts.is_resizable && opts.is_minimizable);
                assert_eq!(opts.kind, gpui::WindowKind::Normal);
                assert_ne!(opts.window_decorations, Some(WindowDecorations::Client));
            }
        }
    }

    #[test]
    fn linux_keeps_its_compositor_request() {
        let opts = frame_options("linux", "Jap Studio".into(), Bounds::default());
        assert_eq!(opts.window_decorations, Some(WindowDecorations::Client));
        assert!(opts.titlebar.unwrap().appears_transparent);
    }
}
