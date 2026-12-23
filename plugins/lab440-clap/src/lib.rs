//! Lab 440 in a CLAP host. The synth itself lives in lab440-engine.
mod abi;
mod edits;
#[cfg(target_os = "linux")]
mod gui;
#[cfg(target_os = "linux")]
mod gui_abi;
mod params;
mod process;
mod state;
#[cfg(target_os = "linux")]
mod timer;

use abi::*;
use lab440_engine::{Engine, PARAMS, State};
use state::{Exchange, Snapshot};
use std::{
    cell::{Cell, UnsafeCell},
    ffi::{CStr, c_char, c_void},
    ptr,
    sync::atomic::{AtomicBool, Ordering},
};

const VERSION: [u32; 3] = [1, 2, 11];
const ID: &CStr = c"dev.sevenpitch.lab440";

struct Features([*const c_char; 4]);
// These tables only refer to immutable static strings.
unsafe impl Sync for Features {}
unsafe impl Sync for Descriptor {}
static FEATURES: Features = Features([
    c"instrument".as_ptr(),
    c"synthesizer".as_ptr(),
    c"stereo".as_ptr(),
    ptr::null(),
]);
static DESC: Descriptor = Descriptor {
    version: VERSION,
    id: ID.as_ptr(),
    name: c"Lab 440".as_ptr(),
    vendor: c"Sevenpitch".as_ptr(),
    url: c"https://sevenpitch.dev".as_ptr(),
    manual_url: c"".as_ptr(),
    support_url: c"https://github.com/burdier/jap-studio/issues".as_ptr(),
    plugin_version: concat!(env!("CARGO_PKG_VERSION"), "\0").as_ptr().cast(),
    description: c"Lab 440 polyphonic synthesizer from Jap Studio".as_ptr(),
    features: FEATURES.0.as_ptr(),
};

#[unsafe(no_mangle)]
pub static clap_entry: Entry = Entry {
    version: VERSION,
    init: init_entry,
    deinit,
    get_factory,
};
static FACTORY: Factory = Factory {
    count,
    descriptor,
    create,
};

extern "C" fn init_entry(_: *const c_char) -> bool {
    true
}
extern "C" fn deinit() {}
unsafe extern "C" fn get_factory(id: *const c_char) -> *const c_void {
    if !id.is_null() && unsafe { CStr::from_ptr(id) } == c"clap.plugin-factory" {
        ptr::addr_of!(FACTORY).cast()
    } else {
        ptr::null()
    }
}
extern "C" fn count(_: *const Factory) -> u32 {
    1
}
extern "C" fn descriptor(_: *const Factory, index: u32) -> *const Descriptor {
    if index == 0 { &DESC } else { ptr::null() }
}

struct Instance {
    host: *const Host,
    // Only used on the CLAP main thread.
    current: Cell<Snapshot>,
    #[cfg(target_os = "linux")]
    gui: std::cell::RefCell<gui::Session>,
    // CLAP serializes activate/deactivate, process, reset and params.flush.
    processor: UnsafeCell<Processor>,
    to_audio: Exchange,
    to_main: Exchange,
    retry_edits: AtomicBool,
    rescan: AtomicBool,
}
struct Processor {
    engine: Option<Engine>,
    patch: Snapshot,
    running: bool,
    received: bool,
    outgoing: edits::Outgoing,
}
impl Plugin {
    fn instance(&self) -> &Instance {
        // Allocated with the plugin, released only in destroy().
        unsafe { &*self.data.cast::<Instance>() }
    }
}
impl Processor {
    fn sync(&mut self, source: &Exchange) {
        if let Some(mut snapshot) = source.receive() {
            // While the editor is open the host may automate other controls.
            // Apply only edited parameters to the current audio-thread patch.
            if !snapshot.restore && !snapshot.edits[0] {
                let mut current = self.patch.state;
                for (p, edited) in PARAMS.iter().zip(snapshot.edits) {
                    if edited {
                        current.set(p.id, snapshot.state.get(p.id));
                    }
                }
                snapshot.state = current;
            }
            self.outgoing.update(&snapshot);
            snapshot.restore = false;
            self.received = true;
            self.patch = snapshot;
            if let Some(engine) = &mut self.engine {
                engine.set_state(snapshot.state);
            }
        }
    }
}

unsafe extern "C" fn create(
    _: *const Factory,
    host: *const Host,
    id: *const c_char,
) -> *const Plugin {
    if host.is_null()
        || id.is_null()
        || unsafe { (*host).version[0] } < 1
        || unsafe { CStr::from_ptr(id) } != ID
    {
        return ptr::null();
    }
    let patch = Snapshot {
        revision: 0,
        state: State::default(),
        edits: [false; PARAMS.len()],
        restore: false,
    };
    let data = Box::new(Instance {
        host,
        current: Cell::new(patch),
        #[cfg(target_os = "linux")]
        gui: std::cell::RefCell::default(),
        processor: UnsafeCell::new(Processor {
            engine: None,
            patch,
            running: false,
            received: false,
            outgoing: edits::Outgoing::default(),
        }),
        to_audio: Exchange::new(patch),
        to_main: Exchange::new(patch),
        retry_edits: AtomicBool::new(false),
        rescan: AtomicBool::new(false),
    });
    Box::into_raw(Box::new(Plugin {
        desc: &DESC,
        data: Box::into_raw(data).cast(),
        init,
        destroy,
        activate,
        deactivate,
        start_processing,
        stop_processing,
        reset,
        process: process::process,
        get_extension,
        on_main_thread,
    }))
}

extern "C" fn init(_: &Plugin) -> bool {
    true
}
unsafe extern "C" fn destroy(plugin: *const Plugin) {
    // CLAP destroys a deactivated plugin after all callbacks have returned.
    let plugin = unsafe { Box::from_raw(plugin.cast_mut()) };
    #[cfg(target_os = "linux")]
    gui::destroy(&plugin);
    drop(unsafe { Box::from_raw(plugin.data.cast::<Instance>()) });
}
extern "C" fn activate(plugin: &Plugin, rate: f64, min: u32, max: u32) -> bool {
    if !(8000.0..=384000.0).contains(&rate) || min == 0 || max < min {
        return false;
    }
    let instance = plugin.instance();
    let audio = unsafe { &mut *instance.processor.get() };
    if audio.engine.is_some() {
        return false;
    }
    audio.sync(&instance.to_audio);
    let mut engine = Engine::new(rate.round() as u32);
    engine.set_state(audio.patch.state);
    audio.engine = Some(engine);
    true
}
extern "C" fn deactivate(plugin: &Plugin) {
    let audio = unsafe { &mut *plugin.instance().processor.get() };
    audio.running = false;
    audio.engine = None;
}
extern "C" fn start_processing(plugin: &Plugin) -> bool {
    let audio = unsafe { &mut *plugin.instance().processor.get() };
    audio.running = audio.engine.is_some();
    audio.running
}
extern "C" fn stop_processing(plugin: &Plugin) {
    unsafe { (*plugin.instance().processor.get()).running = false };
}
extern "C" fn reset(plugin: &Plugin) {
    let audio = unsafe { &mut *plugin.instance().processor.get() };
    if let Some(engine) = &mut audio.engine {
        engine.reset();
    }
}
extern "C" fn on_main_thread(plugin: &Plugin) {
    let instance = plugin.instance();
    #[cfg(target_os = "linux")]
    gui::wake(instance);
    if instance.retry_edits.swap(false, Ordering::AcqRel) {
        instance.request_flush();
    }
    if instance.rescan.swap(false, Ordering::AcqRel) {
        instance.rescan_values();
    }
}
unsafe extern "C" fn get_extension(_: &Plugin, id: *const c_char) -> *const c_void {
    if id.is_null() {
        return ptr::null();
    }
    match unsafe { CStr::from_ptr(id) }.to_bytes() {
        #[cfg(target_os = "linux")]
        b"clap.gui" if lab440_engine::editor::Editor::available() => ptr::addr_of!(gui::GUI).cast(),
        #[cfg(target_os = "linux")]
        b"clap.timer-support" => ptr::addr_of!(gui::TIMERS).cast(),
        b"clap.audio-ports" => ptr::addr_of!(AUDIO).cast(),
        b"clap.note-ports" => ptr::addr_of!(NOTES).cast(),
        b"clap.params" => ptr::addr_of!(params::PARAM_EXT).cast(),
        b"clap.state" => ptr::addr_of!(state::STATE_EXT).cast(),
        _ => ptr::null(),
    }
}

static AUDIO: Ports<AudioPort> = Ports {
    count: audio_count,
    get: audio_port,
};
static NOTES: Ports<NotePort> = Ports {
    count: note_count,
    get: note_port,
};
extern "C" fn audio_count(_: &Plugin, input: bool) -> u32 {
    u32::from(!input)
}
extern "C" fn note_count(_: &Plugin, input: bool) -> u32 {
    u32::from(input)
}
fn name(text: &str) -> [c_char; 256] {
    let mut name = [0; 256];
    for (c, b) in name[..255].iter_mut().zip(text.bytes()) {
        *c = b as c_char;
    }
    name
}
unsafe extern "C" fn audio_port(_: &Plugin, index: u32, input: bool, port: *mut AudioPort) -> bool {
    if input || index != 0 || port.is_null() {
        return false;
    }
    unsafe {
        port.write(AudioPort {
            id: 0,
            name: name("Stereo out"),
            flags: 1,
            channels: 2,
            port_type: c"stereo".as_ptr(),
            in_place_pair: u32::MAX,
        })
    };
    true
}
unsafe extern "C" fn note_port(_: &Plugin, index: u32, input: bool, port: *mut NotePort) -> bool {
    if !input || index != 0 || port.is_null() {
        return false;
    }
    // MIDI 1 and MPE keep the same channel semantics as Jap's controller input.
    unsafe {
        port.write(NotePort {
            id: 0,
            dialects: 2 | 4,
            preferred: 2,
            name: name("MIDI / MPE"),
        })
    };
    true
}
