//! Jap's native synthesis engine. No device, window system or host ABI required.
pub mod audio {
    pub mod synth;
}
pub mod devices {
    pub mod lab440;
    pub mod synth;
}
pub mod primitives {
    pub mod lab440 {
        use crate::devices::lab440::LabPatch;
        pub mod character;
        pub mod drive;
        pub mod ensemble;
        pub mod ladder;
        pub mod oscillator;
    }
}
mod plugin;
pub use plugin::*;
pub mod editor;
