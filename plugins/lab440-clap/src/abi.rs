//! C layouts for the CLAP 1.2 core and the extensions this synth implements.
//! Field order follows https://github.com/free-audio/clap/tree/main/include/clap.
//! Plugin and host pointers only live for the lifetime specified by CLAP.
use std::ffi::{c_char, c_void};

#[repr(C)]
pub struct Entry {
    pub version: [u32; 3],
    pub init: unsafe extern "C" fn(*const c_char) -> bool,
    pub deinit: extern "C" fn(),
    pub get_factory: unsafe extern "C" fn(*const c_char) -> *const c_void,
}

#[repr(C)]
pub struct Factory {
    pub count: extern "C" fn(*const Self) -> u32,
    pub descriptor: extern "C" fn(*const Self, u32) -> *const Descriptor,
    pub create: unsafe extern "C" fn(*const Self, *const Host, *const c_char) -> *const Plugin,
}

#[repr(C)]
pub struct Descriptor {
    pub version: [u32; 3],
    pub id: *const c_char,
    pub name: *const c_char,
    pub vendor: *const c_char,
    pub url: *const c_char,
    pub manual_url: *const c_char,
    pub support_url: *const c_char,
    pub plugin_version: *const c_char,
    pub description: *const c_char,
    pub features: *const *const c_char,
}

#[repr(C)]
pub struct Host {
    pub version: [u32; 3],
    pub data: *mut c_void,
    pub name: *const c_char,
    pub vendor: *const c_char,
    pub url: *const c_char,
    pub host_version: *const c_char,
    pub get_extension: Option<unsafe extern "C" fn(*const Self, *const c_char) -> *const c_void>,
    pub request_restart: Option<unsafe extern "C" fn(*const Self)>,
    pub request_process: Option<unsafe extern "C" fn(*const Self)>,
    pub request_callback: Option<unsafe extern "C" fn(*const Self)>,
}

#[repr(C)]
pub struct Plugin {
    pub desc: *const Descriptor,
    pub data: *mut c_void,
    pub init: unsafe extern "C" fn(&Self) -> bool,
    pub destroy: unsafe extern "C" fn(*const Self),
    pub activate: unsafe extern "C" fn(&Self, f64, u32, u32) -> bool,
    pub deactivate: unsafe extern "C" fn(&Self),
    pub start_processing: unsafe extern "C" fn(&Self) -> bool,
    pub stop_processing: unsafe extern "C" fn(&Self),
    pub reset: unsafe extern "C" fn(&Self),
    pub process: unsafe extern "C" fn(&Self, *const Process) -> i32,
    pub get_extension: unsafe extern "C" fn(&Self, *const c_char) -> *const c_void,
    pub on_main_thread: unsafe extern "C" fn(&Self),
}

#[repr(C)]
pub struct AudioPort {
    pub id: u32,
    pub name: [c_char; 256],
    pub flags: u32,
    pub channels: u32,
    pub port_type: *const c_char,
    pub in_place_pair: u32,
}

#[repr(C)]
pub struct NotePort {
    pub id: u32,
    pub dialects: u32,
    pub preferred: u32,
    pub name: [c_char; 256],
}

#[repr(C)]
pub struct Ports<Port> {
    pub count: extern "C" fn(&Plugin, bool) -> u32,
    pub get: unsafe extern "C" fn(&Plugin, u32, bool, *mut Port) -> bool,
}

#[repr(C)]
pub struct ParamInfo {
    pub id: u32,
    pub flags: u32,
    pub cookie: *mut c_void,
    pub name: [c_char; 256],
    pub module: [c_char; 1024],
    pub min: f64,
    pub max: f64,
    pub default: f64,
}

#[repr(C)]
pub struct Params {
    pub count: extern "C" fn(&Plugin) -> u32,
    pub info: unsafe extern "C" fn(&Plugin, u32, *mut ParamInfo) -> bool,
    pub value: unsafe extern "C" fn(&Plugin, u32, *mut f64) -> bool,
    pub text: unsafe extern "C" fn(&Plugin, u32, f64, *mut c_char, u32) -> bool,
    pub parse: unsafe extern "C" fn(&Plugin, u32, *const c_char, *mut f64) -> bool,
    pub flush: unsafe extern "C" fn(&Plugin, *const Input, *const c_void),
}

#[repr(C)]
pub struct HostParams {
    pub rescan: Option<unsafe extern "C" fn(*const Host, u32)>,
    pub clear: Option<unsafe extern "C" fn(*const Host, u32, u32)>,
    pub request_flush: Option<unsafe extern "C" fn(*const Host)>,
}

#[repr(C)]
pub struct StateExt {
    pub save: unsafe extern "C" fn(&Plugin, *const OutputStream) -> bool,
    pub load: unsafe extern "C" fn(&Plugin, *const InputStream) -> bool,
}
#[repr(C)]
pub struct OutputStream {
    pub ctx: *mut c_void,
    pub write: unsafe extern "C" fn(*const Self, *const c_void, u64) -> i64,
}
#[repr(C)]
pub struct InputStream {
    pub ctx: *mut c_void,
    pub read: unsafe extern "C" fn(*const Self, *mut c_void, u64) -> i64,
}

#[repr(C)]
pub struct Process {
    pub steady_time: i64,
    pub frames: u32,
    pub transport: *const Transport,
    pub inputs: *const Buffer,
    pub outputs: *mut Buffer,
    pub num_inputs: u32,
    pub num_outputs: u32,
    pub events: *const Input,
    pub out_events: *const c_void,
}

#[repr(C)]
pub struct Buffer {
    pub data32: *mut *mut f32,
    pub data64: *mut *mut f64,
    pub channels: u32,
    pub latency: u32,
    pub constant_mask: u64,
}

#[repr(C)]
pub struct Input {
    pub ctx: *mut c_void,
    pub size: unsafe extern "C" fn(*const Self) -> u32,
    pub get: unsafe extern "C" fn(*const Self, u32) -> *const Header,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Header {
    pub size: u32,
    pub time: u32,
    pub space: u16,
    pub kind: u16,
    pub flags: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Note {
    pub header: Header,
    pub note_id: i32,
    pub port: i16,
    pub channel: i16,
    pub key: i16,
    pub velocity: f64,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Midi {
    pub header: Header,
    pub port: u16,
    pub data: [u8; 3],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Value {
    pub header: Header,
    pub param: u32,
    pub cookie: *mut c_void,
    pub note_id: i32,
    pub port: i16,
    pub channel: i16,
    pub key: i16,
    pub value: f64,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Transport {
    pub header: Header,
    pub flags: u32,
    pub song_pos_beats: i64,
    pub song_pos_seconds: i64,
    pub tempo: f64,
    pub tempo_inc: f64,
    pub loops: [i64; 4],
    pub bar_start: i64,
    pub bar_number: i32,
    pub tsig_num: u16,
    pub tsig_denom: u16,
}
