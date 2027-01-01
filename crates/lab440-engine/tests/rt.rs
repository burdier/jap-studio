//! Guard the audio thread, including the first block, automation and release.
use lab440_engine::{Engine, State, devices::lab440 as lab};
use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
};

thread_local! {
    // Other host and helper threads are allowed to prepare resources.
    static TRACKING: Cell<Option<usize>> = const { Cell::new(None) };
}
fn touch() {
    let _ = TRACKING.try_with(|n| {
        if let Some(i) = n.get() {
            n.set(Some(i + 1));
        }
    });
}
struct Checked;
#[global_allocator]
static ALLOC: Checked = Checked;

// SAFETY: all pointers and layouts are forwarded unchanged to System.
// The thread-local counter has const initialization and no destructor.
unsafe impl GlobalAlloc for Checked {
    unsafe fn alloc(&self, size: Layout) -> *mut u8 {
        touch();
        unsafe { System.alloc(size) }
    }
    unsafe fn dealloc(&self, p: *mut u8, size: Layout) {
        touch();
        unsafe { System.dealloc(p, size) }
    }
}

#[test]
fn midi_render_and_patch_changes_reuse_prepared_buffers() {
    let mut e = Engine::new(48_000);
    let mut left = [0.; 256];
    let mut right = left;
    TRACKING.set(Some(0));
    let mut audible = false;
    for n in 0..4 {
        e.set_tempo(148.);
        if n > 0 {
            e.set_param(0, n as f64 / 4.);
        }
        if n % 2 == 1 {
            for id in lab::DELAY_MIX..=lab::SINE_BLEND {
                e.set_param(id.into(), 0.53);
            }
        }
        e.set_param(lab::CUTOFF.into(), 0.72);
        // Cover every width, including the two- and three-copy worker paths.
        e.set_param(lab::UNISON.into(), n as f64 / 3.);
        for key in [36, 43, 48, 59, 62, 66] {
            e.midi(0x90, key, 97);
        }
        for i in 0..8 {
            e.midi(0xe0, 0, 64 + i);
            e.render(&mut left, &mut right);
            audible |= left.iter().any(|v| *v != 0.);
        }
        let saved = e.state().encode();
        e.set_state(State::decode(&saved).expect("encoded factory patch"));
        e.midi(0xb0, 123, 0);
        e.render(&mut left[..113], &mut right[..113]);
        e.reset();
    }
    assert_eq!(TRACKING.replace(None), Some(0));
    assert!(audible);
}

#[test]
fn choir_breaths_and_vibrato_reuse_prepared_storage() {
    use lab440_engine::{audio::synth::NativeSynthEngine, devices::synth::choir};
    let mut p = choir::preset(2);
    p.voice.sub_level = 0.35;
    let mut e = NativeSynthEngine::new(p, 16000);
    let mut left = [0.; 256];
    let mut right = left;
    TRACKING.set(Some(0));
    e.note_on(57, 85, 0.);
    for block in 0..460 {
        match block {
            200 => e.midi(0xb0, 1, 100),
            380 => e.note_off(57),
            _ => {}
        }
        e.render(&mut left, &mut right);
    }
    assert_eq!(TRACKING.replace(None), Some(0));
}

#[test]
fn guitar_performance_uses_only_prepared_memory() {
    use lab440_engine::{audio::synth::NativeSynthEngine, devices::synth::guitar as g};
    let mut e = NativeSynthEngine::new(g::preset(), 48000);
    let mut l = [0.; 256];
    let mut r = l;
    TRACKING.with(|n| n.set(Some(0)));
    e.control_param(g::PLAY, 1.);
    for i in 0..940 {
        match i {
            120 => e.control_param_normalized(g::CAPO, 0.75),
            240 => e.control_param(g::NYLON, 1.),
            360 => e.control_param(g::FUNK, 1.),
            500 => e.midi(0x90, 62, 110),
            510 => e.midi(0x80, 62, 0),
            610 => e.control_param(g::STRUM, 2.),
            _ => {}
        }
        e.render(&mut l, &mut r);
    }
    e.panic();
    let count = TRACKING.with(|n| n.take());
    assert_eq!(count, Some(0));
}
