//! Stereo FFT pair and its stream clock. A silent partition is skippable
//! only after every history slot and the overlap have drained.
use fft_convolver::FFTConvolver;

const CHUNK: usize = 512;

pub(super) struct Stereo {
    channels: [FFTConvolver<f32>; 2],
    partition: usize,
    tail: usize,
    remaining: usize,
    phase: usize,
}

impl Stereo {
    pub(super) fn new(stereo: &[Vec<f32>; 2], rate: u32) -> Self {
        // Longer responses use 512-frame partitions to reduce CPU use.
        let length = stereo[0].len().max(stereo[1].len());
        let partition = if length > rate as usize * 3 / 2 {
            CHUNK
        } else {
            128
        };
        Self {
            channels: std::array::from_fn(|ch| {
                let mut engine = FFTConvolver::default();
                engine
                    .init(partition, &stereo[ch])
                    .expect("nonzero convolution block");
                engine
            }),
            partition,
            // Includes the IR's actual zero-padded pre-delay. For N partitions
            // the last input partition reaches the N-1th successor, then its
            // overlap reaches the Nth. Flush all N, including FFT roundoff.
            tail: length.next_multiple_of(partition),
            remaining: 0,
            phase: 0,
        }
    }

    pub(super) fn process(&mut self, frames: &mut [[f32; 2]], mix: f32, gain: f32, sleep: bool) {
        for block in frames.chunks_mut(CHUNK) {
            let prefix = if self.remaining == 0 { self.phase } else { 0 };
            self.phase = (self.phase + block.len()) % self.partition;
            let count = if sleep && block.iter().all(|[l, r]| (l.to_bits() | r.to_bits()) == 0) {
                // Always park the physical engines at a partition boundary.
                let count = block.len().min(self.remaining);
                self.remaining -= count;
                count
            } else {
                self.remaining = self.tail + (self.partition - self.phase) % self.partition;
                block.len()
            };
            if count == 0 {
                continue;
            }
            // Replay only the virtual partial partition before a wake. Joining
            // its zeros to the real input keeps the original FFT boundaries and
            // avoids an extra FFT. CHUNK is a multiple of either partition size.
            let (first, rest) = block[..count].split_at_mut(count.min(CHUNK - prefix));
            self.render(first, prefix, mix, gain);
            if !rest.is_empty() {
                self.render(rest, 0, mix, gain);
            }
        }
    }

    fn render(&mut self, block: &mut [[f32; 2]], prefix: usize, mix: f32, gain: f32) {
        let (mut input, mut output) = ([0.0_f32; CHUNK], [0.0_f32; CHUNK]);
        let n = prefix + block.len();
        for (ch, engine) in self.channels.iter_mut().enumerate() {
            for (x, f) in input[prefix..n].iter_mut().zip(block.iter()) {
                *x = f[ch];
            }
            if engine.process(&input[..n], &mut output[..n]).is_ok() {
                for (i, f) in block.iter_mut().enumerate() {
                    let mixed = input[prefix + i] * (1.0 - mix) + output[prefix + i] * mix;
                    f[ch] = mixed * gain;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pending_echo_and_unaligned_wakes_match_always_running_fft_bit_for_bit() {
        for length in [1, 128, 129, 2689, 72_019] {
            let ir = std::array::from_fn(|ch| {
                let mut channel = vec![0.0; length];
                // A long, silent pre-delay and a final late reflection.
                channel[length / 3] = if ch == 0 { 0.35 } else { -0.15 };
                channel[length - 1] = 0.4;
                channel
            });
            let mut reference = Stereo::new(&ir, 48_000);
            let mut candidate = Stereo::new(&ir, 48_000);
            let mut input = vec![[0.0; 2]; length * 5 + 15_377];
            for (i, v) in [
                (11, [0.5, -0.2]),
                (length + 2809, [0.0, 1.0e-19]),
                (2 * length + 6211, [-0.125, 0.0]),
                (3 * length + 9341, [0.0, 0.7]),
            ] {
                input[i] = v;
            }
            let mut at = 0;
            for size in [7, 31, 93, 512, 117, 701, 256, 481].into_iter().cycle() {
                let end = (at + size).min(input.len());
                let mut expected = input[at..end].to_vec();
                let mut actual = expected.clone();
                let mix = if at < 7 { 0.0 } else { 0.9375 };
                reference.process(&mut expected, mix, 1.2, false);
                if actual.iter().any(|f| *f != [0.0, 0.0]) {
                    assert_eq!(
                        candidate.remaining, 0,
                        "IR {length} still running before pulse"
                    );
                }
                candidate.process(&mut actual, mix, 1.2, true);
                for (offset, (a, b)) in actual.iter().zip(&expected).enumerate() {
                    assert_eq!(
                        a.map(f32::to_bits),
                        b.map(f32::to_bits),
                        "IR {length}, sample {}",
                        at + offset
                    );
                }
                at = end;
                if end == input.len() {
                    break;
                }
            }
            assert_eq!(candidate.remaining, 0, "IR {length} never suspended");
        }
    }

    #[test]
    fn changing_mix_can_reveal_a_previously_dry_tail() {
        let mut impulse = vec![0.0; 2051];
        impulse[2050] = 1.0;
        let mut runtime = Stereo::new(&[impulse.clone(), impulse], 48_000);
        runtime.process(&mut [[0.5, 0.0]], 0.0, 1.0, true);
        runtime.process(&mut [[0.0; 2]; 2049], 0.0, 1.0, true);
        let mut late = [[0.0; 2]; 1024];
        runtime.process(&mut late, 1.0, 1.0, true);
        assert!((late[0][0] - 0.5).abs() < 1e-6);
        assert_eq!(runtime.remaining, 0);
    }
}
