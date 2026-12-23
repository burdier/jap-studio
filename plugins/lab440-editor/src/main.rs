//! No DAW, device, project or transport in this process. Build the same GPUI
//! views against a small parameter controller backed by the plugin's mailbox.
#[cfg(target_os = "linux")]
mod embed;
#[cfg(target_os = "linux")]
#[allow(dead_code, unused_imports)]
#[path = "../../../src/ui"]
mod ui {
    mod lab_controls;
    mod themes;
    mod components {
        pub mod button;
        pub mod curve_overlay;
        pub mod fader;
        pub mod frequency;
        pub mod knob;
        pub mod slider;
        pub mod tree;
    }
    mod fx {
        pub mod wires {
            pub mod gesture {
                pub type XY = (f32, f32);
                pub type Pair = (usize, usize);
            }
            pub mod rope;
        }
    }
    mod views {
        pub mod lab440;
        pub mod lab440_cables;
        pub mod lab440_circuit;
        pub mod lab440_inspector;
        pub mod lab440_lfo;
        pub mod lab440_matrix;
        pub mod lab_pages;
        pub mod synth_control {
            pub(super) use super::super::VoiceControl;
        }
    }
    include!("theme.rs");
    include!("controller.rs");
    include!("window.rs");
}
#[cfg(target_os = "linux")]
fn main() {
    ui::run()
}
#[cfg(not(target_os = "linux"))]
fn main() {}
