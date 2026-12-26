//! Reusable UI components. They have no knowledge of instruments or `DawApp`:
//! they receive data and return events via callbacks.
pub(super) mod bar_grid;
pub(super) mod button;
pub(super) mod color_picker;
pub(super) mod context_menu;
pub(super) mod curve_overlay;
pub(super) mod device_layout;
pub(super) mod fader;
pub(super) mod frequency;
pub(super) mod fx_knob;
pub(super) mod keyboard;
pub(super) mod knob;
pub(super) mod meter;
pub(super) mod modal;
pub(super) mod parameter_field;
pub(super) mod patch_strip;
pub(super) mod sample_wave;
pub(super) mod scrollbar;
pub(super) mod select;
pub(super) mod slider;
pub(super) mod snap_guide;
pub(super) mod spectrum;
pub(super) mod splitter;
pub(super) mod tree;
pub(super) mod window_frame;
