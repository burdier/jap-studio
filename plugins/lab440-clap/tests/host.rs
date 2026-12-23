//! Independent dynamic load. Run after building the cdylib with
//! LAB440_CLAP=/path/to/Lab440.clap cargo test -p lab440-clap --test host -- --ignored
//! Optional LAB440_VECTORS points to exported MIDI event lists + stereo f32 LE references.
#![cfg(unix)]
#[path = "../src/abi.rs"]
#[allow(dead_code)]
mod abi;
use abi::*;
use lab440_engine::{Engine, PARAMS, PRESETS};
use std::{
    ffi::{CStr, CString, c_char, c_void},
    path::Path,
    ptr,
    sync::atomic::{AtomicUsize, Ordering},
};

#[cfg_attr(target_os = "linux", link(name = "dl"))]
unsafe extern "C" {
    fn dlopen(path: *const c_char, mode: i32) -> *mut c_void;
    fn dlsym(handle: *mut c_void, name: *const c_char) -> *const c_void;
    fn dlclose(handle: *mut c_void) -> i32;
}

static CALLBACKS: AtomicUsize = AtomicUsize::new(0);
extern "C" fn callback(_: *const Host) {
    CALLBACKS.fetch_add(1, Ordering::Relaxed);
}

#[test]
#[ignore = "requires the built CLAP artifact"]
fn load_and_play() {
    let path = CString::new(std::env::var("LAB440_CLAP").expect("LAB440_CLAP path")).unwrap();
    let host = Host {
        version: [1, 2, 0],
        data: ptr::null_mut(),
        name: c"Jap test host".as_ptr(),
        vendor: c"Sevenpitch".as_ptr(),
        url: c"".as_ptr(),
        host_version: c"1".as_ptr(),
        get_extension: None,
        request_restart: None,
        request_process: None,
        request_callback: Some(callback),
    };
    unsafe {
        let handle = dlopen(path.as_ptr(), 2);
        assert!(!handle.is_null());
        let entry = dlsym(handle, c"clap_entry".as_ptr())
            .cast::<Entry>()
            .as_ref()
            .unwrap();
        assert_eq!(entry.version[0], 1);
        assert!((entry.init)(path.as_ptr()));
        let factory = (entry.get_factory)(c"clap.plugin-factory".as_ptr())
            .cast::<Factory>()
            .as_ref()
            .unwrap();
        assert_eq!((factory.count)(factory), 1);
        let desc = (factory.descriptor)(factory, 0).as_ref().unwrap();
        assert_eq!(CStr::from_ptr(desc.id), c"dev.sevenpitch.lab440");
        assert!((factory.create)(factory, &host, c"invalid".as_ptr()).is_null());
        let create = || {
            let plugin = (factory.create)(factory, &host, desc.id).as_ref().unwrap();
            assert!((plugin.init)(plugin));
            plugin
        };
        let plugin = create();
        let audio = ext::<Ports<AudioPort>>(plugin, c"clap.audio-ports");
        let notes = ext::<Ports<NotePort>>(plugin, c"clap.note-ports");
        assert_eq!((audio.count)(plugin, false), 1);
        assert_eq!((audio.count)(plugin, true), 0);
        let mut port = std::mem::MaybeUninit::uninit();
        assert!((audio.get)(plugin, 0, false, port.as_mut_ptr()));
        assert_eq!(port.assume_init().channels, 2);
        assert_eq!((notes.count)(plugin, true), 1);
        test_state(plugin);
        assert!((plugin.activate)(plugin, 48000., 1, 1024));
        assert!((plugin.start_processing)(plugin));
        compare(
            plugin,
            &[
                (17, [144, 60, 114]),
                (401, [144, 67, 98]),
                (901, [128, 60, 0]),
                (1711, [128, 67, 0]),
            ],
            None,
            256,
        );
        (plugin.stop_processing)(plugin);
        (plugin.deactivate)(plugin);
        (plugin.destroy)(plugin);
        if let Some(folder) = std::env::var_os("LAB440_VECTORS") {
            let dir = Path::new(&folder);
            for (name, source, rate, block) in [
                ("chords", "chords", 48000, 256),
                ("feinA", "feinA", 48000, 256),
                ("feinB", "feinB", 48000, 256),
                ("rageA", "feinA", 48000, 256),
                ("rageB", "feinB", 48000, 256),
                ("brisa", "chords", 48000, 127),
                ("mpe", "mpe", 48000, 255),
                ("cd", "44100/feinA", 44100, 128),
                ("hires", "96000/feinB", 96000, 512),
            ] {
                let plugin = create();
                assert!((plugin.activate)(plugin, rate as f64, 1, block as u32));
                if name.starts_with("rage") {
                    let mut state = lab440_engine::State::default();
                    state.set(0, 0.);
                    for line in std::fs::read_to_string(dir.join("rage.params"))
                        .unwrap()
                        .lines()
                    {
                        let (id, val) = line.split_once(' ').unwrap();
                        state.set(id.parse().unwrap(), val.parse().unwrap());
                    }
                    let data = state.encode();
                    let mut slice = data.as_slice();
                    let state = ext::<StateExt>(plugin, c"clap.state");
                    assert!((state.load)(
                        plugin,
                        &InputStream {
                            ctx: ptr::from_mut(&mut slice).cast(),
                            read
                        }
                    ));
                } else if name == "brisa" || name == "mpe" {
                    let (param, value) = if name == "mpe" {
                        (271, 1.)
                    } else {
                        (
                            0,
                            PRESETS
                                .iter()
                                .position(|s| s.ends_with("808 Brisa"))
                                .unwrap() as f64,
                        )
                    };
                    let event = Value {
                        header: Header {
                            kind: 5,
                            size: size_of::<Value>() as u32,
                            ..Default::default()
                        },
                        param,
                        cookie: ptr::null_mut(),
                        note_id: -1,
                        port: -1,
                        channel: -1,
                        key: -1,
                        value,
                    };
                    let mut list = vec![ptr::addr_of!(event.header)];
                    (ext::<Params>(plugin, c"clap.params").flush)(
                        plugin,
                        &input(&mut list),
                        ptr::null(),
                    );
                }
                assert!((plugin.start_processing)(plugin));
                let events = std::fs::read_to_string(dir.join(format!("{source}.events")))
                    .unwrap()
                    .lines()
                    .map(|line| {
                        let mut fields = line.split_whitespace();
                        let frame = fields.next().unwrap().parse::<usize>().unwrap();
                        (
                            frame,
                            std::array::from_fn(|_| fields.next().unwrap().parse::<u8>().unwrap()),
                        )
                    })
                    .collect::<Vec<_>>();
                let reference = std::fs::read(dir.join(format!("{name}.f32"))).unwrap();
                let frames = rate * 15 / 2;
                assert_eq!(reference.len(), frames * 8);
                compare(plugin, &events, Some(&reference), block);
                println!(
                    "CLAP exact match: {name} ({frames} stereo frames, {} events)",
                    events.len()
                );
                (plugin.stop_processing)(plugin);
                (plugin.deactivate)(plugin);
                (plugin.destroy)(plugin);
            }
        }
        (entry.deinit)();
        assert_eq!(dlclose(handle), 0);
    }
}

fn ext<'a, T>(p: &'a Plugin, id: &CStr) -> &'a T {
    unsafe {
        (p.get_extension)(p, id.as_ptr())
            .cast::<T>()
            .as_ref()
            .unwrap()
    }
}

type EventList = Vec<*const Header>;
unsafe extern "C" fn size(list: *const Input) -> u32 {
    unsafe { (&*(*list).ctx.cast::<EventList>()).len() as u32 }
}
unsafe extern "C" fn get(list: *const Input, i: u32) -> *const Header {
    unsafe { (&*(*list).ctx.cast::<EventList>())[i as usize] }
}
fn input(list: &mut EventList) -> Input {
    Input {
        ctx: ptr::from_mut(list).cast(),
        size,
        get,
    }
}

fn compare(p: &Plugin, events: &[(usize, [u8; 3])], reference: Option<&[u8]>, block: usize) {
    let mut engine = Engine::new(48000);
    engine.set_tempo(148.);
    let transport = Transport {
        flags: 1,
        tempo: 148.,
        ..Default::default()
    };
    let mut next = 0;
    let mut peak = 0f32;
    let frames = reference.map_or(4096, |r| r.len() / 8);
    for at in (0..frames).step_by(block) {
        let n = block.min(frames - at);
        let mut left = [f32::NAN; 512];
        let mut right = left;
        let mut expected_left = left;
        let mut expected_right = right;
        let mut midi = Vec::new();
        let mut pos = 0;
        while next < events.len() && events[next].0 < at + n {
            let (offset, data) = events[next];
            let time = offset - at;
            if reference.is_none() {
                if time > pos {
                    engine.render(
                        &mut expected_left[pos..time],
                        &mut expected_right[pos..time],
                    );
                }
                engine.midi(data[0], data[1], data[2]);
            }
            midi.push(Midi {
                header: Header {
                    time: time as u32,
                    kind: 10,
                    size: size_of::<Midi>() as u32,
                    ..Default::default()
                },
                port: 0,
                data,
            });
            pos = time;
            next += 1;
        }
        let mut list: EventList = midi.iter().map(|m| ptr::addr_of!(m.header)).collect();
        // Exercise in-block automation between the two chords' attacks and releases.
        let automation = Value {
            header: Header {
                time: 91,
                kind: 5,
                size: size_of::<Value>() as u32,
                ..Default::default()
            },
            param: PARAMS[1].id,
            cookie: ptr::null_mut(),
            note_id: -1,
            port: -1,
            channel: -1,
            key: -1,
            value: 0.31,
        };
        if reference.is_none() {
            if at == 512 {
                assert!(list.is_empty());
                engine.render(&mut expected_left[..91], &mut expected_right[..91]);
                engine.set_param(automation.param, automation.value);
                list.push(ptr::addr_of!(automation.header));
                pos = 91;
            }
            engine.render(&mut expected_left[pos..n], &mut expected_right[pos..n]);
        }
        let mut planes = [left.as_mut_ptr(), right.as_mut_ptr()];
        let mut buffer = Buffer {
            data32: planes.as_mut_ptr(),
            data64: ptr::null_mut(),
            channels: 2,
            latency: 0,
            constant_mask: 0,
        };
        let process = Process {
            steady_time: at as i64,
            frames: n as u32,
            transport: &transport,
            inputs: ptr::null(),
            outputs: &mut buffer,
            num_inputs: 0,
            num_outputs: 1,
            events: &input(&mut list),
            out_events: ptr::null(),
        };
        assert_eq!(unsafe { (p.process)(p, &process) }, 1);
        for i in 0..n {
            for (j, (sample, expected)) in
                [(left[i], expected_left[i]), (right[i], expected_right[i])]
                    .into_iter()
                    .enumerate()
            {
                let start = (at + i) * 8 + j * 4;
                let target = reference.map_or(expected, |r| {
                    f32::from_le_bytes(r[start..start + 4].try_into().unwrap())
                });
                assert!(sample.is_finite());
                assert_eq!(
                    sample.to_bits(),
                    target.to_bits(),
                    "frame {} channel {j}",
                    at + i
                );
                peak = peak.max(sample.abs());
            }
        }
    }
    assert_eq!(next, events.len());
    assert!(peak > 0.001);
}
unsafe extern "C" fn write(stream: *const OutputStream, src: *const c_void, size: u64) -> i64 {
    let n = size.min(7) as usize;
    let bytes = unsafe { &mut *(*stream).ctx.cast::<Vec<u8>>() };
    bytes.extend_from_slice(unsafe { std::slice::from_raw_parts(src.cast(), n) });
    n as i64
}
unsafe extern "C" fn read(stream: *const InputStream, dst: *mut c_void, size: u64) -> i64 {
    let bytes = unsafe { &mut *(*stream).ctx.cast::<&[u8]>() };
    let n = bytes.len().min(size as usize).min(9);
    unsafe { ptr::copy_nonoverlapping(bytes.as_ptr(), dst.cast(), n) };
    *bytes = &bytes[n..];
    n as i64
}
fn test_state(plugin: &Plugin) {
    let state = ext::<StateExt>(plugin, c"clap.state");
    let params = ext::<Params>(plugin, c"clap.params");
    unsafe {
        assert_eq!((params.count)(plugin) as usize, PARAMS.len());
        for (index, param) in PARAMS.iter().enumerate() {
            let mut info = std::mem::MaybeUninit::uninit();
            assert!((params.info)(plugin, index as u32, info.as_mut_ptr()));
            let info = info.assume_init();
            assert_eq!(info.id, param.id);
            assert!(info.min <= info.default && info.default <= info.max);
            let mut value = f64::NAN;
            assert!((params.value)(plugin, info.id, &mut value));
            assert_eq!(value, info.default);
            let mut text = [0; 256];
            assert!((params.text)(
                plugin,
                info.id,
                value,
                text.as_mut_ptr(),
                256
            ));
            let mut roundtrip = f64::NAN;
            assert!((params.parse)(
                plugin,
                info.id,
                text.as_ptr(),
                &mut roundtrip
            ));
            assert!((value - roundtrip).abs() < 0.00001, "{}", param.name);
        }
        let mut bytes = Vec::<u8>::new();
        assert!((state.save)(
            plugin,
            &OutputStream {
                ctx: ptr::from_mut(&mut bytes).cast(),
                write
            }
        ));
        let program = || {
            let mut x = 0.;
            assert!((params.value)(plugin, 0, &mut x));
            x
        };
        let initial = program();
        let value = (initial + 1.) % PRESETS.len() as f64;
        let event = Value {
            header: Header {
                kind: 5,
                size: size_of::<Value>() as u32,
                ..Default::default()
            },
            param: 0,
            cookie: ptr::null_mut(),
            note_id: -1,
            port: -1,
            channel: -1,
            key: -1,
            value,
        };
        let mut list = vec![ptr::addr_of!(event.header)];
        (params.flush)(plugin, &input(&mut list), ptr::null());
        assert_eq!(program(), value);
        assert!(CALLBACKS.load(Ordering::Relaxed) > 0);
        (plugin.on_main_thread)(plugin);
        let mut text = [0; 256];
        assert!((params.text)(plugin, 0, value, text.as_mut_ptr(), 256));
        assert_eq!(
            CStr::from_ptr(text.as_ptr()).to_str().unwrap(),
            PRESETS[value as usize]
        );
        let restore = |mut b: &[u8]| {
            (state.load)(
                plugin,
                &InputStream {
                    ctx: ptr::from_mut(&mut b).cast(),
                    read,
                },
            )
        };
        assert!(!restore(&bytes[..5]));
        assert_eq!(program(), value);
        assert!(!restore(&bytes[..bytes.len() - 1]));
        let mut old = bytes[..lab440_engine::LEGACY_STATE_SIZE].to_vec();
        old[4] = 1;
        assert!(restore(&old));
        assert_eq!(program(), initial);
        assert!(restore(&bytes));
        assert_eq!(program(), initial);
    }
}
