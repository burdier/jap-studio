//! Single audio writer, non-blocking display reader. A packed sample holds
//! capacitor volts and the bipolar CV from the same frame of one voice.
use std::sync::{
    Arc,
    atomic::{AtomicU32, AtomicU64, Ordering},
};
const N: usize = 4096;
pub struct Trace {
    samples: Box<[AtomicU32]>,
    meta: AtomicU64,
    rate: u32,
}
impl Trace {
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
}

// Preserve the public trace handle when a prepared block is accepted.
impl Probe {
    pub(super) fn copy_from(&mut self, source: &Self) {
        self.head = source.head;
        self.count = source.count;
        self.stride = source.stride;
        self.skip = source.skip;
        self.age = source.age;
        for (to, from) in self.trace.samples.iter().zip(&source.trace.samples) {
            to.store(from.load(Ordering::Relaxed), Ordering::Relaxed);
        }
        self.trace
            .meta
            .store(source.trace.meta.load(Ordering::Acquire), Ordering::Release);
    }
}
