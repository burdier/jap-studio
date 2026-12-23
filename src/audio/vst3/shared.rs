//! A single VST3 instance switches between audition and Arrangement without duplicating state.
use super::{EditorHandle, TransportContext, VstEngine};
use std::{
    cell::UnsafeCell,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU8, Ordering},
    },
};

#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub(crate) enum Route {
    Preview = 0,
    Arrangement = 1,
}

pub(crate) struct SharedInstrument {
    engine: UnsafeCell<VstEngine>,
    busy: AtomicBool,
    route: AtomicU8,
    reset: AtomicBool,
    overflow: AtomicBool,
    failed: AtomicBool,
    live_tx: std::sync::Mutex<rtrb::Producer<(u8, u8, u8)>>,
    live_rx: UnsafeCell<rtrb::Consumer<(u8, u8, u8)>>,
    pub rate: u32,
    pub tail_frames: u64,
    pub class_id: String,
    pub editor: EditorHandle,
}

// Every processor access acquires `busy` via CAS; the two callbacks never
// execute the same COM object concurrently. The editor lives on its owning thread.
unsafe impl Send for SharedInstrument {}
unsafe impl Sync for SharedInstrument {}

impl SharedInstrument {
    pub fn new(engine: VstEngine, rate: u32) -> Arc<Self> {
        let (live_tx, live_rx) = rtrb::RingBuffer::new(512);
        let tail_frames = engine.tail_frames(rate);
        let class_id = engine.class_id.clone();
        Arc::new(Self {
            editor: engine.editor.clone(),
            engine: UnsafeCell::new(engine),
            busy: AtomicBool::new(false),
            route: AtomicU8::new(Route::Preview as u8),
            reset: AtomicBool::new(false),
            overflow: AtomicBool::new(false),
            failed: AtomicBool::new(false),
            live_tx: std::sync::Mutex::new(live_tx),
            live_rx: UnsafeCell::new(live_rx),
            rate,
            tail_frames,
            class_id,
        })
    }
    pub fn in_arrangement(&self) -> bool {
        self.route.load(Ordering::Acquire) == Route::Arrangement as u8
    }
    pub fn enter_arrangement(&self) -> Result<(), String> {
        self.route
            .compare_exchange(
                Route::Preview as u8,
                Route::Arrangement as u8,
                Ordering::AcqRel,
                Ordering::Acquire,
            )
            .map_err(|_| "VST3 instance is busy in another playback".to_string())?;
        // Same engine, same keys. A panic here erases notes played just before Space.
        Ok(())
    }
    pub fn leave_arrangement(&self) {
        self.reset.store(true, Ordering::Release);
        self.route.store(Route::Preview as u8, Ordering::Release);
    }
    pub fn queue_live_midi(&self, status: u8, a: u8, b: u8) -> bool {
        let sent = self
            .live_tx
            .try_lock()
            .is_ok_and(|mut queue| queue.push((status, a, b)).is_ok());
        if !sent
            && matches!(
                (status & 0xf0, a, b),
                (0x80, _, _) | (0x90, _, 0) | (0xb0, 64 | 120 | 123, _)
            )
        {
            self.overflow.store(true, Ordering::Release);
        }
        sent
    }
    fn with_engine(&self, route: Route, operation: impl FnOnce(&mut VstEngine)) {
        if self.route.load(Ordering::Acquire) != route as u8 {
            return;
        }
        if self
            .busy
            .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
            .is_err()
        {
            return;
        }
        if self.route.load(Ordering::Acquire) == route as u8 {
            let engine = unsafe { &mut *self.engine.get() };
            if self.reset.swap(false, Ordering::AcqRel) {
                engine.panic();
            }
            let live = unsafe { &mut *self.live_rx.get() };
            for _ in 0..512 {
                let Ok((status, a, b)) = live.pop() else {
                    break;
                };
                engine.live_midi(status, a, b);
            }
            if self.overflow.swap(false, Ordering::AcqRel) {
                engine.panic();
            }
            operation(engine);
            if engine.failed {
                self.failed.store(true, Ordering::Release);
            }
        }
        self.busy.store(false, Ordering::Release);
    }
    pub fn midi(&self, route: Route, status: u8, a: u8, b: u8) {
        self.with_engine(route, |engine| engine.midi(status, a, b));
    }
    pub fn panic(&self, route: Route) {
        self.with_engine(route, VstEngine::panic);
    }
    pub fn render(
        &self,
        route: Route,
        left: &mut [f32],
        right: &mut [f32],
        time: Option<TransportContext>,
    ) {
        self.render_params(route, left, right, time, &[]);
    }
    pub fn render_params(
        &self,
        route: Route,
        left: &mut [f32],
        right: &mut [f32],
        time: Option<TransportContext>,
        params: &[(u32, f64)],
    ) {
        left.fill(0.);
        right.fill(0.);
        self.with_engine(route, |engine| {
            engine.render_timed_params(left, right, time, params)
        });
    }
    pub fn failed(&self) -> bool {
        self.failed.load(Ordering::Acquire)
    }
}

pub(crate) struct InstrumentVoice {
    pub shared: Arc<SharedInstrument>,
    pub route: Route,
}
impl InstrumentVoice {
    pub fn preview(shared: Arc<SharedInstrument>) -> Self {
        Self {
            shared,
            route: Route::Preview,
        }
    }
    pub fn arrangement(shared: Arc<SharedInstrument>) -> Self {
        Self {
            shared,
            route: Route::Arrangement,
        }
    }
    pub fn midi(&self, status: u8, a: u8, b: u8) {
        self.shared.midi(self.route, status, a, b);
    }
    pub fn note_pitch_event(
        &self,
        event: elevate::musical::scheduler::ScheduledEvent,
        reserved: u16,
    ) -> bool {
        let mut handled = false;
        self.shared.with_engine(self.route, |engine| {
            handled = engine.note_pitch_event(event, reserved);
        });
        handled
    }
    pub fn panic(&self) {
        self.shared.panic(self.route);
    }
    pub fn render(&self, left: &mut [f32], right: &mut [f32], time: Option<TransportContext>) {
        self.shared.render(self.route, left, right, time);
    }
    pub fn render_params(
        &self,
        left: &mut [f32],
        right: &mut [f32],
        time: Option<TransportContext>,
        params: &[(u32, f64)],
    ) {
        self.shared
            .render_params(self.route, left, right, time, params);
    }
    pub fn failed(&self) -> bool {
        self.shared.failed()
    }
}

#[test]
#[ignore = "requires HAY_VST3_TEST_BUNDLE pointing at a pitched VST3 instrument"]
fn vst_keys_survive_space_on_both_sides_of_the_route_swap() {
    super::environment::configure().unwrap();
    let path = std::env::var_os("HAY_VST3_TEST_BUNDLE").unwrap();
    let vst = SharedInstrument::new(
        VstEngine::load_instrument_class(std::path::Path::new(&path), 48_000, None).unwrap(),
        48_000,
    );
    let mut left = [0.; 256];
    let mut right = [0.; 256];
    assert!(vst.queue_live_midi(0x90, 60, 90));
    vst.render(Route::Preview, &mut left, &mut right, None);
    // Another attack arrives before Play, but the preview callback hasn't read it.
    assert!(vst.queue_live_midi(0x90, 64, 80));
    vst.enter_arrangement().unwrap();
    vst.render(Route::Preview, &mut left, &mut right, None);
    assert!(left.iter().all(|&v| v == 0.));
    assert!(vst.queue_live_midi(0x90, 67, 110));
    vst.midi(Route::Arrangement, 0x80, 60, 0);
    let mut peak = 0.0_f32;
    for _ in 0..24 {
        vst.render(Route::Arrangement, &mut left, &mut right, None);
        for x in left.iter().chain(&right) {
            peak = peak.max(x.abs());
        }
    }
    assert!(peak > 0.0001 && !vst.failed(), "peak {peak}");
    let mut held = [false; 3];
    vst.with_engine(Route::Arrangement, |engine| {
        held = [60, 64, 67].map(|n| engine.held[0][n])
    });
    assert_eq!(held, [true; 3]);
    for key in [60, 64, 67] {
        assert!(vst.queue_live_midi(0x80, key, 0));
    }
    vst.with_engine(Route::Arrangement, |engine| {
        held = [60, 64, 67].map(|n| engine.held[0][n])
    });
    assert_eq!(held, [false; 3]);
    vst.leave_arrangement();
    let editor = vst.editor.clone();
    drop(vst);
    editor.wait_for_shutdown();
}
