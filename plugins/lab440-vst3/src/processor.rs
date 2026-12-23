use super::*;
use lab440_engine::Engine;
use state::{Mailbox, read_state, write_state};
use std::cell::RefCell;

// VST3 serializes setup, activation and render. Controller and project state
// never borrow the synthesizer, even when the host saves during playback.
pub(crate) struct Processor {
    render: RefCell<Option<Render>>,
    mailbox: Mailbox,
}

struct Render {
    engine: Engine,
    dirty: bool,
}

impl Processor {
    pub fn new() -> Self {
        Self {
            render: RefCell::new(None),
            mailbox: Mailbox::default(),
        }
    }
}

impl Class for Processor {
    type Interfaces = (IComponent, IAudioProcessor, IProcessContextRequirements);
}

impl IPluginBaseTrait for Processor {
    unsafe fn initialize(&self, _: *mut FUnknown) -> tresult {
        kResultOk
    }
    unsafe fn terminate(&self) -> tresult {
        if let Ok(mut render) = self.render.try_borrow_mut() {
            *render = None;
        }
        kResultOk
    }
}

impl IComponentTrait for Processor {
    unsafe fn getControllerClassId(&self, id: *mut TUID) -> tresult {
        if id.is_null() {
            return kInvalidArgument;
        }
        unsafe { id.write(EDITOR) };
        kResultOk
    }

    unsafe fn setIoMode(&self, _: IoMode) -> tresult {
        kResultOk
    }

    unsafe fn getBusCount(&self, media: MediaType, dir: BusDirection) -> i32 {
        i32::from(
            (media == MediaTypes_::kEvent as i32 && dir == BusDirections_::kInput as i32)
                || (media == MediaTypes_::kAudio as i32 && dir == BusDirections_::kOutput as i32),
        )
    }

    unsafe fn getBusInfo(
        &self,
        media: MediaType,
        dir: BusDirection,
        index: i32,
        out: *mut BusInfo,
    ) -> tresult {
        if out.is_null() || index != 0 || unsafe { self.getBusCount(media, dir) } != 1 {
            return kInvalidArgument;
        }
        let mut info: BusInfo = unsafe { std::mem::zeroed() };
        info.mediaType = media;
        info.direction = dir;
        info.busType = BusTypes_::kMain as i32;
        info.flags = BusInfo_::BusFlags_::kDefaultActive as u32;
        let audio = media == MediaTypes_::kAudio as i32;
        info.channelCount = if audio { 2 } else { 16 };
        wide(&mut info.name, if audio { "Stereo Out" } else { "Notes" });
        unsafe { out.write(info) };
        kResultOk
    }

    unsafe fn getRoutingInfo(&self, _: *mut RoutingInfo, _: *mut RoutingInfo) -> tresult {
        kNotImplemented
    }

    unsafe fn activateBus(
        &self,
        media: MediaType,
        dir: BusDirection,
        index: i32,
        _: TBool,
    ) -> tresult {
        if index == 0 && unsafe { self.getBusCount(media, dir) } == 1 {
            kResultOk
        } else {
            kInvalidArgument
        }
    }

    unsafe fn setActive(&self, on: TBool) -> tresult {
        if on == 0 {
            return unsafe { self.setProcessing(0) };
        }
        kResultOk
    }

    unsafe fn setState(&self, stream: *mut IBStream) -> tresult {
        let Some(state) = (unsafe { read_state(stream) }) else {
            return kResultFalse;
        };
        self.mailbox.recall(state)
    }

    unsafe fn getState(&self, stream: *mut IBStream) -> tresult {
        let Some(state) = self.mailbox.current() else {
            return kResultFalse;
        };
        unsafe { write_state(stream, state) }
    }
}

impl IAudioProcessorTrait for Processor {
    unsafe fn setBusArrangements(
        &self,
        _: *mut SpeakerArrangement,
        ni: i32,
        output: *mut SpeakerArrangement,
        no: i32,
    ) -> tresult {
        if ni == 0 && no == 1 && !output.is_null() && unsafe { *output } == SpeakerArr::kStereo {
            kResultTrue
        } else {
            kResultFalse
        }
    }

    unsafe fn getBusArrangement(
        &self,
        dir: BusDirection,
        index: i32,
        out: *mut SpeakerArrangement,
    ) -> tresult {
        if dir != BusDirections_::kOutput as i32 || index != 0 || out.is_null() {
            return kInvalidArgument;
        }
        unsafe { out.write(SpeakerArr::kStereo) };
        kResultOk
    }

    unsafe fn canProcessSampleSize(&self, size: i32) -> tresult {
        if size == SymbolicSampleSizes_::kSample32 as i32 {
            kResultTrue
        } else {
            kResultFalse
        }
    }

    unsafe fn getLatencySamples(&self) -> u32 {
        0
    }

    unsafe fn setupProcessing(&self, setup: *mut ProcessSetup) -> tresult {
        let Some(setup) = (unsafe { setup.as_ref() }) else {
            return kInvalidArgument;
        };
        if unsafe { self.canProcessSampleSize(setup.symbolicSampleSize) } != kResultTrue
            || !(8_000.0..=384_000.0).contains(&setup.sampleRate)
            || setup.maxSamplesPerBlock <= 0
        {
            return kInvalidArgument;
        }
        let Ok(mut render) = self.render.try_borrow_mut() else {
            return kResultFalse;
        };
        let Some(state) = self.mailbox.current() else {
            return kResultFalse;
        };
        let mut engine = Engine::new(setup.sampleRate.round() as u32);
        engine.set_state(state);
        *render = Some(Render {
            engine,
            dirty: false,
        });
        kResultOk
    }

    unsafe fn setProcessing(&self, on: TBool) -> tresult {
        if on == 0 {
            let Ok(mut render) = self.render.try_borrow_mut() else {
                return kResultFalse;
            };
            if let Some(r) = render.as_mut() {
                r.engine.reset();
            }
        }
        kResultOk
    }

    unsafe fn process(&self, data: *mut ProcessData) -> tresult {
        let Some(data) = (unsafe { data.as_mut() }) else {
            return kInvalidArgument;
        };
        let Ok(mut render) = self.render.try_borrow_mut() else {
            return kResultFalse;
        };
        let Some(r) = render.as_mut() else {
            return kResultFalse;
        };
        if let Some(state) = self.mailbox.consume() {
            r.engine.set_state(state);
            r.dirty = false;
        }
        let status = unsafe { process::run(&mut r.engine, data, &mut r.dirty) };
        if r.dirty && self.mailbox.publish(r.engine.state()) {
            r.dirty = false;
        }
        status
    }

    unsafe fn getTailSamples(&self) -> u32 {
        kInfiniteTail
    }
}

impl IProcessContextRequirementsTrait for Processor {
    unsafe fn getProcessContextRequirements(&self) -> u32 {
        IProcessContextRequirements_::Flags_::kNeedTempo as u32
    }
}
