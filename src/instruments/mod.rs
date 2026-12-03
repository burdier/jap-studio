//! GPUI-independent instruments. The UI only sends notes and queries state.
//! SoundFont piano and sfizz sampler; both share the event player.

pub(crate) mod piano;
pub(crate) mod piano_params;
pub(crate) mod sampler;
pub(crate) mod synth;
pub(crate) mod vst;

pub(crate) use piano::Piano;
