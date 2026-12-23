//! Linux VST3 ABI check. Build the cdylib, then point LAB440_VST3 at the
//! resulting .so and run cargo test -p lab440-vst3 --release --test host.
#![cfg(target_os = "linux")]
#![allow(non_snake_case)]
use lab440_engine::{Engine, PARAMS, PRESETS, State};
use std::{
    ffi::{CString, c_char, c_void},
    mem,
    path::Path,
    ptr,
};
use vst3::{
    Class, ComPtr, ComWrapper, Interface,
    Steinberg::{Vst::*, *},
};

#[path = "../../../src/audio/vst3/events.rs"]
mod events;
#[path = "../../../src/audio/vst3/editor/stream.rs"]
mod stream;

#[link(name = "dl")]
unsafe extern "C" {
    fn dlopen(name: *const c_char, flags: i32) -> *mut c_void;
    fn dlsym(lib: *mut c_void, name: *const c_char) -> *mut c_void;
    fn dlclose(lib: *mut c_void) -> i32;
}

struct Points(ParamID, Vec<(i32, f64)>);
impl Class for Points {
    type Interfaces = (IParamValueQueue,);
}
impl IParamValueQueueTrait for Points {
    unsafe fn getParameterId(&self) -> ParamID {
        self.0
    }
    unsafe fn getPointCount(&self) -> i32 {
        self.1.len() as i32
    }
    unsafe fn getPoint(&self, i: i32, at: *mut i32, x: *mut f64) -> tresult {
        let Some(&(pos, v)) = self.1.get(i as usize) else {
            return kInvalidArgument;
        };
        unsafe {
            at.write(pos);
            x.write(v)
        };
        kResultOk
    }
    unsafe fn addPoint(&self, _: i32, _: f64, _: *mut i32) -> tresult {
        kNotImplemented
    }
}

struct Changes(Vec<ComPtr<IParamValueQueue>>);
impl Class for Changes {
    type Interfaces = (IParameterChanges,);
}
impl IParameterChangesTrait for Changes {
    unsafe fn getParameterCount(&self) -> i32 {
        self.0.len() as i32
    }
    unsafe fn getParameterData(&self, index: i32) -> *mut IParamValueQueue {
        self.0
            .get(index as usize)
            .map_or(ptr::null_mut(), |q| q.as_ptr())
    }
    unsafe fn addParameterData(&self, _: *const u32, _: *mut i32) -> *mut IParamValueQueue {
        ptr::null_mut()
    }
}

fn instance<T: Interface>(factory: &ComPtr<IPluginFactory>, id: TUID) -> ComPtr<T> {
    unsafe {
        let mut out = ptr::null_mut();
        assert_eq!(
            factory.createInstance(id.as_ptr(), T::IID.as_ptr().cast(), &mut out),
            kResultOk
        );
        ComPtr::from_raw(out.cast::<T>()).unwrap()
    }
}

fn as_stream(bytes: Vec<u8>) -> ComPtr<IBStream> {
    ComWrapper::new(stream::Stream::from_bytes(bytes))
        .to_com_ptr()
        .unwrap()
}

fn snapshot(component: &ComPtr<IComponent>) -> Vec<u8> {
    let s = ComWrapper::new(stream::Stream::default());
    let io = s.to_com_ptr::<IBStream>().unwrap();
    assert_eq!(unsafe { component.getState(io.as_ptr()) }, kResultOk);
    s.take_bytes()
}

type Msg = (usize, u8, u8, u8);

fn render(
    factory: &ComPtr<IPluginFactory>,
    patch: State,
    source: &[Msg],
    rate: u32,
    block: usize,
    frames: usize,
) -> Vec<u8> {
    unsafe {
        let mut info: PClassInfo2 = mem::zeroed();
        assert_eq!(
            factory
                .cast::<IPluginFactory2>()
                .unwrap()
                .getClassInfo2(0, &mut info),
            kResultOk
        );
        assert_eq!(
            std::ffi::CStr::from_ptr(info.subCategories.as_ptr()),
            c"Instrument|Synth"
        );
        let component = instance::<IComponent>(factory, info.cid);
        assert_eq!(component.initialize(ptr::null_mut()), kResultOk);
        let mut id = [0; 16];
        assert_eq!(component.getControllerClassId(&mut id), kResultOk);
        let editor = instance::<IEditController>(factory, id);
        assert_eq!(editor.initialize(ptr::null_mut()), kResultOk);
        let mapping = editor.cast::<IMidiMapping>().unwrap();
        let processor = component.cast::<IAudioProcessor>().unwrap();
        assert_eq!(component.getBusCount(0, 0), 0);
        assert_eq!(component.getBusCount(1, 0), 1);
        assert_eq!(component.getBusCount(0, 1), 1);
        assert_eq!(
            processor.setBusArrangements(ptr::null_mut(), 0, &mut { SpeakerArr::kStereo }, 1),
            kResultTrue
        );
        let mut param: ParameterInfo = mem::zeroed();
        assert_eq!(editor.getParameterInfo(0, &mut param), kResultOk);
        assert_eq!(param.stepCount as usize + 1, PRESETS.len());
        let mut display = [0; 128];
        assert_eq!(editor.getParamStringByValue(0, 1., &mut display), kResultOk);
        assert_eq!(
            String::from_utf16_lossy(&display).trim_end_matches('\0'),
            *PRESETS.last().unwrap()
        );
        let bytes = patch.encode().to_vec();
        assert_ne!(
            component.setState(as_stream(vec![0; 3]).as_ptr()),
            kResultOk
        );
        let mut old = bytes[..lab440_engine::LEGACY_STATE_SIZE].to_vec();
        old[4] = 1;
        assert_eq!(
            component.setState(as_stream(old.clone()).as_ptr()),
            kResultOk
        );
        assert_eq!(editor.setComponentState(as_stream(old).as_ptr()), kResultOk);
        assert_eq!(editor.getParamNormalized(0), patch.get(0));
        assert_eq!(editor.getParamNormalized(339), 0.); // no delay send in v1
        assert_eq!(
            component.setState(as_stream(bytes.clone()).as_ptr()),
            kResultOk
        );
        assert_eq!(
            editor.setComponentState(as_stream(bytes.clone()).as_ptr()),
            kResultOk
        );
        assert_eq!(snapshot(&component), bytes);
        assert_eq!(editor.getParamNormalized(0), patch.get(0));
        let mut setup = ProcessSetup {
            sampleRate: rate as f64,
            maxSamplesPerBlock: block as i32,
            symbolicSampleSize: 0,
            processMode: 0,
        };
        assert_eq!(processor.setupProcessing(&mut setup), kResultOk);
        assert_eq!(component.setActive(1), kResultOk);
        assert_eq!(processor.setProcessing(1), kResultOk);
        let mut ctx: ProcessContext = mem::zeroed();
        ctx.state = ProcessContext_::StatesAndFlags_::kTempoValid;
        ctx.tempo = 148.;
        ctx.sampleRate = rate as f64;
        let mut source = source.iter().copied().peekable();
        let mut output = Vec::with_capacity(frames * 8);
        let events = ComWrapper::new(events::Events::new());
        let ev = events.to_com_ptr::<IEventList>().unwrap();
        for start in (0..frames).step_by(block) {
            let n = (frames - start).min(block);
            let mut points: Vec<Points> = Vec::new();
            events.clear();
            while let Some((pos, status, a, b)) = source.next_if(|m| m.0 < start + n) {
                let offset = (pos - start) as i32;
                let ch = status & 15;
                match status & 0xf0 {
                    0x80 | 0x90 | 0xa0 => {
                        let mut e = events::note(ch, a, b, status & 0xf0 == 0x90);
                        e.sampleOffset = offset;
                        if status & 0xf0 == 0xa0 {
                            e.r#type = 3;
                            e.__field0.polyPressure = PolyPressureEvent {
                                channel: ch.into(),
                                pitch: a.into(),
                                pressure: b as f32 / 127.,
                                noteId: -1,
                            };
                        }
                        assert!(events.push(e));
                    }
                    kind => {
                        let (cc, value) = match kind {
                            0xb0 => (a as i16, b as f64 / 127.),
                            0xd0 => (128, a as f64 / 127.),
                            0xe0 => (129, (a as u16 | ((b as u16) << 7)) as f64 / 16383.),
                            _ => panic!("unsupported status {status}"),
                        };
                        let mut id = 0;
                        assert_eq!(
                            mapping.getMidiControllerAssignment(0, ch.into(), cc, &mut id),
                            kResultOk
                        );
                        if let Some(q) = points.iter_mut().find(|p| p.0 == id) {
                            q.1.push((offset, value));
                        } else {
                            points.push(Points(id, vec![(offset, value)]));
                        }
                    }
                }
            }
            let changes = ComWrapper::new(Changes(
                points
                    .into_iter()
                    .map(|q| ComWrapper::new(q).to_com_ptr().unwrap())
                    .collect(),
            ))
            .to_com_ptr::<IParameterChanges>()
            .unwrap();
            let (mut l, mut r) = (vec![f32::NAN; n], vec![f32::NAN; n]);
            let mut channels = [l.as_mut_ptr(), r.as_mut_ptr()];
            let mut bus = AudioBusBuffers {
                numChannels: 2,
                silenceFlags: 3,
                __field0: AudioBusBuffers__type0 {
                    channelBuffers32: channels.as_mut_ptr(),
                },
            };
            let mut data: ProcessData = mem::zeroed();
            data.numOutputs = 1;
            data.outputs = &mut bus;
            data.numSamples = n as i32;
            data.inputEvents = ev.as_ptr();
            data.inputParameterChanges = changes.as_ptr();
            ctx.projectTimeSamples = start as i64;
            data.processContext = &mut ctx;
            assert_eq!(processor.process(&mut data), kResultOk);
            for (x, y) in l.into_iter().zip(r) {
                assert!(x.is_finite() && y.is_finite());
                output.extend(x.to_le_bytes());
                output.extend(y.to_le_bytes());
            }
        }
        // Flush an edit with zero frames and no bus array, then recall the patch.
        assert_eq!(snapshot(&component), bytes);
        let change = ComWrapper::new(Points(PARAMS[1].id, vec![(0, 0.123)]))
            .to_com_ptr()
            .unwrap();
        let changes = ComWrapper::new(Changes(vec![change]))
            .to_com_ptr::<IParameterChanges>()
            .unwrap();
        let mut flush: ProcessData = mem::zeroed();
        flush.inputParameterChanges = changes.as_ptr();
        assert_eq!(processor.process(&mut flush), kResultOk);
        assert_ne!(snapshot(&component), bytes);
        let mut old = bytes[..lab440_engine::LEGACY_STATE_SIZE].to_vec();
        old[4] = 1;
        assert_eq!(
            component.setState(as_stream(old.clone()).as_ptr()),
            kResultOk
        );
        assert_eq!(editor.setComponentState(as_stream(old).as_ptr()), kResultOk);
        assert_eq!(editor.getParamNormalized(0), patch.get(0));
        assert_eq!(editor.getParamNormalized(339), 0.); // no delay send in v1
        assert_eq!(
            component.setState(as_stream(bytes.clone()).as_ptr()),
            kResultOk
        );
        assert_eq!(snapshot(&component), bytes);
        assert_eq!(processor.setProcessing(0), kResultOk);
        assert_eq!(component.setActive(0), kResultOk);
        assert_eq!(component.terminate(), kResultOk);
        assert_eq!(editor.terminate(), kResultOk);
        assert!(output.iter().any(|&x| x != 0));
        output
    }
}

fn compare(name: &str, output: &[u8], expected: &[u8]) {
    assert_eq!(output.len(), expected.len());
    if let Some(pos) = output.iter().zip(expected).position(|(a, b)| a != b) {
        panic!("{name} first different frame {}", pos / 8);
    }
    eprintln!("{name}: {} stereo frames identical", output.len() / 8);
}

fn golden(factory: &ComPtr<IPluginFactory>, dir: &Path) {
    for (name, score, rate, block) in [
        ("feinA", "feinA", 48000, 256),
        ("feinB", "feinB", 48000, 256),
        ("chords", "chords", 48000, 256),
        ("cd", "44100/feinA", 44100, 128),
        ("hires", "96000/feinB", 96000, 512),
        ("brisa", "chords", 48000, 127),
        ("mpe", "mpe", 48000, 255),
        ("rageA", "feinA", 48000, 256),
        ("rageB", "feinB", 48000, 256),
    ] {
        let mut patch = State::default();
        if name == "brisa" {
            let idx = PRESETS
                .iter()
                .position(|p| p.ends_with("808 Brisa"))
                .unwrap();
            patch.set(0, idx as f64 / (PRESETS.len() - 1) as f64);
        } else if name == "mpe" {
            patch.set(271, 1.);
        } else if name.starts_with("rage") {
            patch.set(0, 0.);
            for line in std::fs::read_to_string(dir.join("rage.params"))
                .unwrap()
                .lines()
            {
                let (id, x) = line.split_once(' ').unwrap();
                patch.set(id.parse().unwrap(), x.parse().unwrap());
            }
        }
        let src = std::fs::read_to_string(dir.join(format!("{score}.events"))).unwrap();
        let events: Vec<Msg> = src
            .lines()
            .map(|line| {
                let mut p = line.split_whitespace();
                (
                    p.next().unwrap().parse().unwrap(),
                    p.next().unwrap().parse().unwrap(),
                    p.next().unwrap().parse().unwrap(),
                    p.next().unwrap().parse().unwrap(),
                )
            })
            .collect();
        let expected = std::fs::read(dir.join(format!("{name}.f32"))).unwrap();
        compare(
            name,
            &render(factory, patch, &events, rate, block, expected.len() / 8),
            &expected,
        );
    }
}

#[test]
fn load_synth_and_compare() {
    let Some(path) = std::env::var_os("LAB440_VST3").or_else(|| {
        let so = std::env::current_exe()
            .ok()?
            .with_file_name("liblab440_vst3.so");
        so.is_file().then(|| so.into_os_string())
    }) else {
        eprintln!("Set LAB440_VST3 to the built shared object to run the ABI comparison.");
        return;
    };
    let path = CString::new(path.as_encoded_bytes()).unwrap();
    unsafe {
        let lib = dlopen(path.as_ptr(), 2);
        assert!(!lib.is_null(), "could not load {path:?}");
        let symbol = |name: &std::ffi::CStr| {
            let p = dlsym(lib, name.as_ptr());
            assert!(!p.is_null());
            p
        };
        let entry: unsafe extern "C" fn(*mut c_void) -> bool =
            mem::transmute(symbol(c"ModuleEntry"));
        let factory: unsafe extern "C" fn() -> *mut IPluginFactory =
            mem::transmute(symbol(c"GetPluginFactory"));
        let exit: unsafe extern "C" fn() -> bool = mem::transmute(symbol(c"ModuleExit"));
        assert!(entry(lib));
        let factory = ComPtr::from_raw(factory()).unwrap();
        let msgs = [(37, 144, 61, 100), (172, 224, 123, 54), (320, 128, 61, 0)];
        let output = render(&factory, State::default(), &msgs, 48_000, 512, 512);
        let mut engine = Engine::new(48000);
        engine.set_tempo(148.);
        let mut l = [0.; 512];
        let mut r = l;
        let mut at = 0;
        for (i, status, a, b) in msgs {
            engine.render(&mut l[at..i], &mut r[at..i]);
            engine.midi(status, a, b);
            at = i;
        }
        engine.render(&mut l[at..], &mut r[at..]);
        let expected: Vec<u8> = l
            .into_iter()
            .zip(r)
            .flat_map(|(x, y)| [x, y])
            .flat_map(f32::to_le_bytes)
            .collect();
        compare("offsets", &output, &expected);
        if let Some(dir) = std::env::var_os("LAB440_GOLDEN_DIR") {
            golden(&factory, Path::new(&dir));
        }
        drop(factory);
        assert!(exit());
        assert_eq!(dlclose(lib), 0);
    }
}
