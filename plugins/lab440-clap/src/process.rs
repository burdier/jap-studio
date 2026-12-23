//! Sample-accurate event dispatch. There is no per-block allocation or mutex.
use super::{Instance, Processor, abi::*, params};
use std::sync::atomic::Ordering;

const PROCESS_ERROR: i32 = 0;
const PROCESS_CONTINUE: i32 = 1;
const VALUE: u16 = 5;
const TRANSPORT: u16 = 9;
const MIDI: u16 = 10;

pub(super) unsafe extern "C" fn process(plugin: &Plugin, process: *const Process) -> i32 {
    let Some(p) = (unsafe { process.as_ref() }) else {
        return PROCESS_ERROR;
    };
    let instance = plugin.instance();
    if p.num_outputs != 1 || p.outputs.is_null() || !unsafe { (*instance.processor.get()).running }
    {
        return PROCESS_ERROR;
    }
    let buffer = unsafe { &mut *p.outputs };
    if buffer.channels != 2 || buffer.data32.is_null() {
        return PROCESS_ERROR;
    }
    let (left, right) = unsafe { (*buffer.data32, *buffer.data32.add(1)) };
    if left.is_null() || right.is_null() || left == right {
        return PROCESS_ERROR;
    }
    buffer.constant_mask = 0;
    // A single stereo port, no in-place processing and 32-bit samples per
    // the port descriptor. The host owns these planes until process returns.
    let mut output = unsafe {
        Output {
            left: std::slice::from_raw_parts_mut(left, p.frames as usize),
            right: std::slice::from_raw_parts_mut(right, p.frames as usize),
            transport: p.transport.as_ref(),
            position: 0,
        }
    };
    run(instance, p.events, p.out_events, Some(&mut output));
    PROCESS_CONTINUE
}

pub(super) struct Output<'a> {
    left: &'a mut [f32],
    right: &'a mut [f32],
    transport: Option<&'a Transport>,
    position: usize,
}
impl Output<'_> {
    fn render_to(&mut self, audio: &mut Processor, frame: usize) {
        let end = frame.min(self.left.len());
        if self.position < end
            && let Some(engine) = &mut audio.engine
        {
            engine.render(
                &mut self.left[self.position..end],
                &mut self.right[self.position..end],
            );
            self.position = end;
        }
    }
}
fn tempo(audio: &mut Processor, t: &Transport) {
    if let Some(engine) = &mut audio.engine
        && t.flags & 1 != 0
        && t.tempo.is_finite()
        && t.tempo > 0.0
    {
        engine.set_tempo(t.tempo as f32);
    }
}
fn note(audio: &mut Processor, e: &Note) {
    let Some(engine) = &mut audio.engine else {
        return;
    };
    if !(-1..=0).contains(&e.port) {
        return;
    }
    if e.header.kind != 0 && e.key == -1 && e.channel == -1 && e.note_id == -1 {
        engine.midi(0xb0, 123, 0);
        return;
    }
    if !(0..16).contains(&e.channel) || !(0..128).contains(&e.key) || !e.velocity.is_finite() {
        return;
    }
    let (command, velocity) = if e.header.kind == 0 {
        (0x90, (e.velocity * 127.).round().clamp(1., 127.) as u8)
    } else {
        (0x80, 0)
    };
    engine.midi(command | e.channel as u8, e.key as u8, velocity);
}

pub(super) fn run(
    instance: &Instance,
    input: *const Input,
    out_events: *const std::ffi::c_void,
    mut output: Option<&mut Output<'_>>,
) {
    // CLAP excludes concurrent process/flush/reset calls. The owner swaps
    // patches with the main thread before touching the first event.
    let audio = unsafe { &mut *instance.processor.get() };
    audio.sync(&instance.to_audio);
    if let Some(t) = output.as_ref().and_then(|o| o.transport) {
        tempo(audio, t)
    }
    let mut changed = std::mem::take(&mut audio.received);
    let mut program = false;
    if changed {
        program = audio.patch.edits[0];

        audio.patch.edits.fill(false);
    }
    if let Some(list) = unsafe { input.as_ref() } {
        let count = unsafe { (list.size)(list) };
        for i in 0..count {
            let ptr = unsafe { (list.get)(list, i) };
            if ptr.is_null() {
                continue;
            }
            let header = unsafe { ptr.read_unaligned() };
            if header.space != 0 {
                continue;
            }
            let size = header.size as usize;
            if let Some(out) = &mut output {
                if header.time as usize > out.left.len() {
                    continue;
                }
                out.render_to(audio, header.time as usize);
            }
            // Each known kind uses its own minimum size. Unknown extensions
            // may contain arbitrary bytes and are never read as a core event.
            match header.kind {
                VALUE if size >= size_of::<Value>() => {
                    let v = unsafe { ptr.cast::<Value>().read_unaligned() };
                    let Some(value) = params::normalized(v.param, v.value) else {
                        continue;
                    };
                    if let Some(engine) = &mut audio.engine {
                        engine.set_param(v.param, value);
                    } else {
                        audio.patch.state.set(v.param, value);
                    }
                    changed = true;
                    program |= v.param == 0;
                }
                MIDI if output.is_some() && size >= size_of::<Midi>() => {
                    let m = unsafe { ptr.cast::<Midi>().read_unaligned() };
                    let [status, a, b] = m.data;
                    if m.port == 0
                        && (0x80..0xf0).contains(&status)
                        && a < 128
                        && b < 128
                        && let Some(engine) = &mut audio.engine
                    {
                        engine.midi(status, a, b);
                    }
                }
                TRANSPORT if output.is_some() && size >= size_of::<Transport>() => {
                    tempo(audio, &unsafe { ptr.cast::<Transport>().read_unaligned() });
                }
                // Some hosts emit unaddressed native key events even on MIDI ports.
                0..=2 if output.is_some() && size >= size_of::<Note>() => {
                    note(audio, &unsafe { ptr.cast::<Note>().read_unaligned() });
                }
                _ => {}
            }
        }
    }
    if let Some(out) = output {
        out.render_to(audio, out.left.len());
    }
    if changed {
        if let Some(engine) = &audio.engine {
            audio.patch.state = engine.state();
        }
        instance.to_main.send(audio.patch);
    }
    let retry =
        !audio.outgoing.drain(out_events) && !instance.retry_edits.swap(true, Ordering::AcqRel);
    if (program && !instance.rescan.swap(true, Ordering::AcqRel)) || retry {
        let host = unsafe { &*instance.host };
        if let Some(callback) = host.request_callback {
            unsafe { callback(host) }
        }
    }
}
