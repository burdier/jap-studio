//! Reopen the device without rebuilding the running score, voices, FX or clock.
//! Only the active stream owns the renderer. A replacement cannot start until
//! the previous callback has been destroyed and the controller calls play().
use super::PlaybackState;
use crate::audio::priority::{Priority, recovered};
use cpal::{
    Device, DeviceId, ErrorKind, SampleFormat, SizedSample, StreamConfig,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};
use rtrb::{Consumer, Producer, RingBuffer};
use std::{
    sync::{
        Arc,
        atomic::{AtomicU8, AtomicU32, Ordering},
        mpsc::{self, Receiver, TryRecvError},
    },
    time::{Duration, Instant},
};

const DELAYS_MS: [u64; 7] = [100, 250, 500, 1000, 2000, 3000, 3000];
const LIMIT: Duration = Duration::from_secs(12);
const RETRY: u8 = 1;
const FATAL: u8 = 2;

#[derive(Default)]
struct Health {
    fault: AtomicU8,
    buffers: AtomicU32,
}

fn retryable(kind: ErrorKind) -> bool {
    matches!(
        kind,
        ErrorKind::DeviceBusy
            | ErrorKind::DeviceNotAvailable
            | ErrorKind::HostUnavailable
            | ErrorKind::StreamInvalidated
            | ErrorKind::BackendError
    )
}

impl Health {
    fn report(&self, kind: ErrorKind, xruns: &AtomicU32) {
        if kind == ErrorKind::Xrun {
            xruns.fetch_add(1, Ordering::Relaxed);
        } else if !recovered(kind) {
            self.fault.fetch_max(
                if retryable(kind) { RETRY } else { FATAL },
                Ordering::Release,
            );
        }
    }
}

type Render = Box<dyn FnMut(&mut cpal::Data, bool) + Send>;

// A one-slot handoff, never polled, allocated or locked inside the DSP loop.
// CPAL may also drop the callback during a failed open, before play().
struct Lease<T> {
    value: Option<T>,
    back: Producer<T>,
}

impl<T> Lease<T> {
    fn new(value: T) -> (Self, Consumer<T>) {
        let (back, rx) = RingBuffer::new(1);
        (
            Self {
                value: Some(value),
                back,
            },
            rx,
        )
    }
    fn get(&mut self) -> Option<&mut T> {
        self.value.as_mut()
    }
}

impl<T> Drop for Lease<T> {
    fn drop(&mut self) {
        if let Some(value) = self.value.take() {
            let _ = self.back.push(value);
        }
    }
}

struct Running {
    stream: cpal::Stream,
    health: Arc<Health>,
}

fn open(
    device: &Device,
    config: StreamConfig,
    format: SampleFormat,
    mut lease: Lease<Render>,
    mut resumed: bool,
    state: Arc<PlaybackState>,
) -> Result<Running, cpal::Error> {
    let health = Arc::new(Health::default());
    let pulse = health.clone();
    let errors = health.clone();
    let mut priority = Priority::stream();
    let stream = device.build_output_stream_raw(
        config,
        format,
        move |data, _| {
            priority.entered();
            if data.len() == 0 {
                return;
            }
            if data.sample_format() != format {
                silence(data.sample_format(), data.bytes_mut());
                crate::audio::safety::MONITORS.trip(
                    crate::audio::safety::Source::Device,
                    crate::audio::safety::Fault::Format,
                );
                pulse.fault.store(FATAL, Ordering::Release);
                return;
            }
            if let Some(render) = lease.get() {
                render(data, std::mem::take(&mut resumed));
                pulse.buffers.fetch_add(1, Ordering::Relaxed);
            } else {
                silence(data.sample_format(), data.bytes_mut());
                pulse.fault.store(FATAL, Ordering::Release);
            }
        },
        move |err| errors.report(err.kind(), &state.device_xruns),
        None,
    )?;
    Ok(Running { stream, health })
}

struct Outage {
    deadline: Instant,
    next: Instant,
    attempts: usize,
    healthy_since: Option<Instant>,
    opening: Option<Receiver<Result<Running, cpal::Error>>>,
}

impl Outage {
    fn new(now: Instant) -> Self {
        Self {
            deadline: now + LIMIT,
            next: now,
            attempts: 0,
            healthy_since: None,
            opening: None,
        }
    }
    fn schedule(&mut self, now: Instant) -> Result<(), String> {
        let delay = DELAYS_MS
            .get(self.attempts)
            .ok_or("Audio interface still unavailable")?;
        self.healthy_since = None;
        self.next = now + Duration::from_millis(*delay);
        Ok(())
    }
}

pub(super) struct Output {
    active: Option<Running>,
    id: Option<DeviceId>,
    config: StreamConfig,
    format: SampleFormat,
    returned: Consumer<Render>,
    outage: Option<Outage>,
    last_count: u32,
    last_progress: Instant,
    timeout: Duration,
}

impl Output {
    pub fn new<T: SizedSample>(
        device: &Device,
        config: StreamConfig,
        state: Arc<PlaybackState>,
        mut render: impl FnMut(&mut [T], bool) + Send + 'static,
    ) -> Result<Self, String> {
        let callback: Render = Box::new(move |data, resumed| {
            if let Some(out) = data.as_slice_mut::<T>() {
                render(out, resumed);
            } else {
                silence(data.sample_format(), data.bytes_mut());
                crate::audio::safety::MONITORS.trip(
                    crate::audio::safety::Source::Device,
                    crate::audio::safety::Fault::Format,
                );
            }
        });
        let (lease, returned) = Lease::new(callback);
        let active =
            open(device, config, T::FORMAT, lease, false, state).map_err(|e| e.to_string())?;
        let timeout = match config.buffer_size {
            cpal::BufferSize::Fixed(n) => {
                Duration::from_secs_f64(8. * n as f64 / config.sample_rate.max(1) as f64)
            }
            _ => Duration::ZERO,
        }
        .max(Duration::from_secs(3));
        Ok(Self {
            active: Some(active),
            id: device.id().ok(),
            config,
            format: T::FORMAT,
            returned,
            outage: None,
            last_count: 0,
            last_progress: Instant::now(),
            timeout,
        })
    }

    pub fn play(&mut self) -> Result<(), String> {
        self.last_progress = Instant::now();
        self.active
            .as_ref()
            .ok_or("Audio output unavailable")?
            .stream
            .play()
            .map_err(|e| e.to_string())
    }

    pub fn reconnecting(&self) -> bool {
        self.outage
            .as_ref()
            .is_some_and(|outage| outage.healthy_since.is_none())
    }

    pub fn failed(&self) -> bool {
        self.active
            .as_ref()
            .is_some_and(|s| s.health.fault.load(Ordering::Acquire) == FATAL)
    }

    pub fn poll(
        &mut self,
        state: &Arc<PlaybackState>,
        can_resume: bool,
        now: Instant,
    ) -> Result<(), String> {
        if let Some(active) = &self.active {
            let count = active.health.buffers.load(Ordering::Relaxed);
            let fault = active.health.fault.load(Ordering::Acquire);
            if fault == FATAL {
                return Err("Audio output failed during playback".into());
            }
            if fault == 0 && count != self.last_count {
                self.last_count = count;
                self.last_progress = now;
                // A device that returns one callback then fails again must
                // not reset the retry budget on every short-lived connection.
                if let Some(outage) = &mut self.outage {
                    let since = *outage.healthy_since.get_or_insert(now);
                    if now.duration_since(since) >= Duration::from_secs(1) {
                        self.outage = None;
                    }
                }
                return Ok(());
            }
            if self.reconnecting() && self.outage.as_ref().is_some_and(|o| now >= o.deadline) {
                return Err("Audio interface did not return in time".into());
            }
            if fault == 0 && now.duration_since(self.last_progress) < self.timeout {
                return Ok(());
            }
            if !can_resume {
                return Err("Audio output interrupted".into());
            }
            // Closing joins the old callback before its renderer is transferred.
            self.active = None;
            self.outage
                .get_or_insert_with(|| Outage::new(now))
                .schedule(now)?;
        }
        let Some(outage) = &mut self.outage else {
            return Ok(());
        };
        if !can_resume || now >= outage.deadline {
            return Err("Audio interface did not return in time".into());
        }
        if let Some(rx) = &outage.opening {
            let result = match rx.try_recv() {
                Ok(result) => result,
                Err(TryRecvError::Empty) => return Ok(()),
                Err(TryRecvError::Disconnected) => return Err("Audio recovery interrupted".into()),
            };
            outage.opening = None;
            // Only this owner starts the stream. Stop drops the receiver, so
            // a late worker can never resume playback in a different project.
            match result.and_then(|s| s.stream.play().map(|_| s)) {
                Ok(stream) => {
                    self.last_count = 0;
                    self.last_progress = now;
                    self.active = Some(stream);
                }
                Err(e) if retryable(e.kind()) => outage.schedule(now)?,
                Err(e) => return Err(e.to_string()),
            }
            return Ok(());
        }
        if now < outage.next {
            return Ok(());
        }
        let id = self
            .id
            .clone()
            .ok_or("Could not identify the disconnected audio interface")?;
        let Ok(render) = self.returned.pop() else {
            return Ok(());
        };
        let (lease, returned) = Lease::new(render);
        self.returned = returned;
        let (tx, rx) = mpsc::sync_channel(1);
        let (config, format, state) = (self.config, self.format, state.clone());
        std::thread::Builder::new()
            .name("jap-output-recovery".into())
            .spawn(move || {
                let result = (|| {
                    let host = cpal::host_from_id(id.host())?;
                    let device = host
                        .device_by_id(&id)
                        .ok_or_else(|| cpal::Error::new(ErrorKind::DeviceNotAvailable))?;
                    open(&device, config, format, lease, true, state)
                })();
                let _ = tx.send(result);
            })
            .map_err(|e| e.to_string())?;
        outage.opening = Some(rx);
        outage.attempts += 1;
        Ok(())
    }
}

#[cfg(test)]
mod tests;

// An unsigned DAC treats all zero bits as full negative amplitude.
fn silence(format: SampleFormat, bytes: &mut [u8]) {
    fn fill<const N: usize>(bytes: &mut [u8], sample: [u8; N]) {
        for out in bytes.chunks_exact_mut(N) {
            out.copy_from_slice(&sample);
        }
    }
    match format {
        SampleFormat::U8 => bytes.fill(128),
        SampleFormat::U16 => fill(bytes, 32768u16.to_ne_bytes()),
        SampleFormat::U24 => fill(bytes, (1u32 << 23).to_ne_bytes()),
        SampleFormat::U32 => fill(bytes, (1u32 << 31).to_ne_bytes()),
        SampleFormat::U64 => fill(bytes, (1u64 << 63).to_ne_bytes()),
        SampleFormat::DsdU8 | SampleFormat::DsdU16 | SampleFormat::DsdU32 => bytes.fill(0x69),
        _ => bytes.fill(0),
    }
}
#[cfg(test)]
#[test]
fn recovery_silence_matches_unsigned_and_float_devices() {
    let mut bytes = [255u8; 16];
    silence(SampleFormat::U16, &mut bytes);
    assert_eq!(bytes, 32768u16.to_ne_bytes().repeat(8).as_slice());
    silence(SampleFormat::F32, &mut bytes);
    assert_eq!(bytes, [0; 16]);
}
