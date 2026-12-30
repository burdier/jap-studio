//! Single audio writer, non-blocking display reader. A packed sample holds
//! capacitor volts and the bipolar CV from the same frame of one voice.
use std::sync::{
    Arc,
    atomic::{AtomicU32, AtomicU64, Ordering},
};
const N: usize = 4096;
pub struct Trace {
    // Reuse the native instrument's existing audio-to-editor channel.
    guitar_phase: AtomicU32,
    guitar_frets: AtomicU32,
    samples: Box<[AtomicU32]>,
    meta: AtomicU64,
    rate: u32,
}
impl Trace {
    // One coherent six-string snapshot. Five bits per string, zero is idle.
    pub fn guitar_frets(&self) -> [Option<u8>; 6] {
        let bits = self.guitar_frets.load(Ordering::Relaxed);
        std::array::from_fn(|s| (((bits >> (5 * s)) & 31) as u8).checked_sub(1))
    }
    pub(super) fn set_guitar_frets(&self, frets: [Option<u8>; 6]) {
        let bits = frets.iter().enumerate().fold(0u32, |word, (s, f)| {
            word | (f.map_or(0, |v| u32::from(v) + 1) << (s * 5))
        });
        self.guitar_frets.store(bits, Ordering::Relaxed);
    }
    pub fn guitar_phase(&self) -> f32 {
        f32::from_bits(self.guitar_phase.load(Ordering::Relaxed))
    }
    pub(super) fn set_guitar_phase(&self, phase: f32) {
        self.guitar_phase.store(phase.to_bits(), Ordering::Relaxed);
    }

    pub fn read(&self, seconds: f64) -> Option<(Vec<[f32; 2]>, f64)> {
        let meta = self.meta.load(Ordering::Acquire);
        let count = ((meta >> 16) & 65535) as usize;
        if count < 2 {
            return None;
        }
        let dt = (meta >> 32) as f64 / self.rate as f64;
        let window = (seconds / dt).round().clamp(2., N as f64) as usize;
        let len = count.min(window);
        let start = (meta as usize & 65535) + N - len;
        let points = (0..len.min(700))
            .map(|i| {
                let pos = start + i * (len - 1) / (len.min(700) - 1);
                let pair = self.samples[pos % N].load(Ordering::Relaxed);
                [
                    pair as i16 as f32 / 16000.,
                    (pair >> 16) as i16 as f32 / 30000.,
                ]
            })
            .collect();
        Some((points, dt * (len - 1) as f64))
    }
}
pub(super) struct Probe {
    pub(super) trace: Arc<Trace>,
    head: usize,
    count: usize,
    stride: u32,
    skip: u32,
    age: u64,
}
impl Probe {
    pub(super) fn new(rate: u32) -> Self {
        Self {
            trace: Arc::new(Trace {
                guitar_phase: AtomicU32::new(0),
                guitar_frets: AtomicU32::new(0),
                samples: (0..N).map(|_| AtomicU32::new(0)).collect(),
                meta: AtomicU64::new(0),
                rate,
            }),
            head: 0,
            count: 0,
            stride: 1,
            skip: 0,
            age: 0,
        }
    }
    pub(super) fn reset(&mut self) {
        self.count = 0;
        self.skip = 0;
        self.trace.meta.store(0, Ordering::Release);
    }
    pub(super) fn begin(&mut self, age: u64, hz: f64) {
        // Rate CV can multiply frequency by sixteen. Keep multiple points
        // per excursion even at maximum modulation.
        let stride = (self.trace.rate as f64 / (hz * 384.).max(64.)).max(1.) as u32;
        if self.age != age || self.stride != stride {
            self.age = age;
            self.stride = stride;
            self.reset();
        }
    }
    pub(super) fn push(&mut self, [cap, cv]: [f32; 2]) {
        if self.skip > 0 {
            self.skip -= 1;
            return;
        }
        self.skip = self.stride - 1;
        let pair =
            (cap * 16000.) as i16 as u16 as u32 | (((cv * 30000.) as i16 as u16 as u32) << 16);
        self.trace.samples[self.head].store(pair, Ordering::Relaxed);
        self.head = (self.head + 1) % N;
        self.count = (self.count + 1).min(N);
    }
    pub(super) fn publish(&self) {
        self.trace.meta.store(
            self.head as u64 | (self.count as u64) << 16 | (self.stride as u64) << 32,
            Ordering::Release,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::super::NativeSynthEngine;
    use super::{N, Ordering, Probe};
    use crate::devices::lab440::{
        self as l,
        graph::{Input, Node},
        lfo,
    };
    #[test]
    fn lab440_scope_tracks_real_rate_cv_and_stops_with_its_route() {
        let mut params = l::preset(0);
        let mut g = l::LabPatch::from_params(&params).graph;
        g.connect(Node::Lfo, Input::Cutoff, 0.15).unwrap();
        g.connect(Node::Velocity, Input::Rate, 0.25).unwrap();
        l::matrix::store_graph(&mut params.lab, g);
        let mut e = NativeSynthEngine::new(params, 48000);
        let trace = e.lfo_trace();
        e.note_on(60, 127, 0.);
        let mut left = vec![0.; 48000];
        let mut right = left.clone();
        e.render(&mut left, &mut right);
        let (wave, span) = trace.read(1.).unwrap();
        let rises = wave
            .windows(2)
            .filter(|p| p[0][1] < 0. && p[1][1] >= 0.)
            .count();
        assert!((8..=9).contains(&rises), "{rises} {span}");
        assert!(wave.iter().all(|[cap, cv]| (cap - cv).abs() < 0.0002));
        e.control_param(lfo::C, 0.75);
        e.render(&mut left, &mut right);
        let (wave, _) = trace.read(1.).unwrap();
        let rises = wave
            .windows(2)
            .filter(|p| p[0][1] < 0. && p[1][1] >= 0.)
            .count();
        assert!((4..=5).contains(&rises));
        e.control_param(l::CUSTOM_GRAPH, 0.);
        e.render(&mut left[..64], &mut right[..64]);
        assert!(trace.read(1.).is_none());
    }

    #[test]
    fn checkpoint_preserves_wrapped_trace_and_hides_old_samples_after_reset() {
        let mut source = Probe::new(48000);
        let mut live = Probe::new(48000);
        let display = live.trace.clone();
        for i in 0..N - 2 {
            source.push([0., 0.]);
            live.push([1., 1.]);
        }
        live.publish();
        let old = display.samples[2].load(Ordering::Relaxed);
        // Changing voices resets the length but leaves the write head in place.
        source.begin(1, 125.);
        for value in [0.25, -0.25, 0.5, -0.5] {
            source.push([value, -value]);
        }
        source.publish();
        live.copy_from(&source);
        let (wave, _) = display.read(1.).unwrap();
        assert_eq!(
            wave,
            [[0.25, -0.25], [-0.25, 0.25], [0.5, -0.5], [-0.5, 0.5]]
        );
        assert_eq!(display.samples[2].load(Ordering::Relaxed), old);

        source.reset();
        live.copy_from(&source);
        assert!(display.read(1.).is_none());
        assert_eq!(display.samples[2].load(Ordering::Relaxed), old);
        for point in [[0.75, 0.], [-0.75, 0.]] {
            live.push(point);
        }
        live.publish();
        assert_eq!(display.read(1.).unwrap().0, [[0.75, 0.], [-0.75, 0.]]);
    }

    #[test]
    fn full_checkpoint_resumes_at_the_same_decimation_phase() {
        let mut source = Probe::new(48000);
        let mut live = Probe::new(48000);
        source.begin(1, 62.5);
        for i in 0..2 * N + 17 {
            source.push([(i % 31) as f32 / 32., 0.]);
        }
        source.publish();
        live.copy_from(&source);
        for probe in [&mut source, &mut live] {
            probe.begin(1, 62.5);
            probe.push([1., -1.]);
            probe.push([-1., 1.]);
            probe.publish();
        }
        assert_eq!(live.trace.read(1.).unwrap(), source.trace.read(1.).unwrap());
    }
}

// Preserve the public trace handle when a prepared block is accepted.
impl Probe {
    pub(super) fn copy_from(&mut self, source: &Self) {
        self.head = source.head;
        self.count = source.count;
        self.stride = source.stride;
        self.skip = source.skip;
        self.age = source.age;
        // Readers only see the last count points. A reset keeps head, so even
        // a short trace can straddle the end of the ring.
        let copy = |range: std::ops::Range<usize>| {
            let dst = &self.trace.samples[range.clone()];
            for (to, from) in dst.iter().zip(&source.trace.samples[range]) {
                to.store(from.load(Ordering::Relaxed), Ordering::Relaxed);
            }
        };
        if self.count == N {
            copy(0..N);
        } else if self.count > self.head {
            copy(N + self.head - self.count..N);
            copy(0..self.head);
        } else if self.count != 0 {
            copy(self.head - self.count..self.head);
        }
        self.trace
            .meta
            .store(source.trace.meta.load(Ordering::Acquire), Ordering::Release);
    }
}
