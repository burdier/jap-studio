//! Stereo VST3 instrument host; native Linux or yabridge wrapper.
//! Exclusive ownership: non-RT preparation, process in the callback, teardown
//! after stopping the stream. COM objects are released before unloading the module.
mod buffers;
pub(crate) use buffers::{Aux, Bus, Channel};
mod context;
pub(crate) use context::TransportContext;
mod editor;
mod events;
pub(crate) use editor::{EditorHandle, EditorMidiKey, PendingState, PluginState, VstParamInfo};
pub(crate) mod environment;
mod host;
pub(crate) mod installer;
mod lifecycle;
mod message;
mod module;
mod note_pitch;
mod parameters;
mod process;
pub(crate) mod scan;
mod shared;
use lifecycle::check;
pub(crate) use shared::{InstrumentVoice, SharedInstrument};

use events::Events;
use parameters::Changes;
use vst3::{ComPtr, ComWrapper, Steinberg::Vst::*};

pub(crate) struct VstEngine {
    processor: Option<ComPtr<IAudioProcessor>>,
    pub editor: EditorHandle,
    edits: rtrb::Consumer<editor::Edit>,
    applied_edit: std::sync::Arc<std::sync::atomic::AtomicU64>,
    events: ComWrapper<Events>,
    events_interface: ComPtr<IEventList>,
    changes: ComWrapper<Changes>,
    changes_interface: ComPtr<IParameterChanges>,
    feedback: ComWrapper<Changes>,
    feedback_interface: ComPtr<IParameterChanges>,
    to_controller: rtrb::Producer<(u32, f64)>,
    mapping: [[Option<u32>; 130]; 16],
    mpe_pitch: bool,
    mpe_voices: [Option<note_pitch::MpeVoice>; 15],
    held: [[bool; 128]; 16],
    live_keys: [u128; 16],
    live_pedals: u16,
    pub name: String,
    pub class_id: String,
    pub failed: bool,
    export_latency: Option<u32>,
    rate: f64,
    frame: i64,
    buffers: buffers::Buffers,
}
// Only the processor is transferred to the audio stream. The controller and its editor
// remain on the owning thread; parameter changes cross over an SPSC queue.
unsafe impl Send for VstEngine {}

impl Drop for VstEngine {
    fn drop(&mut self) {
        // Release the RT reference BEFORE allowing the owning thread to unload the module.
        self.processor.take();
        self.editor.shutdown();
    }
}
