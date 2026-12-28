//! Check host-owned memory, never dereference a pointer returned by the plugin.
//! Allow internal gain staging to +36 dBFS. The final monitor has a tighter limit.
use super::{Aux, Buffers};

use crate::audio::safety::valid_bus_sample as usable;

impl Aux {
    pub(crate) fn silence(&mut self) {
        for pin in &mut self.outputs {
            pin.data.fill(0.);
        }
    }
}

impl Buffers {
    pub fn inputs_valid(&self, len: usize) -> bool {
        len <= 512
            && self
                .input_samples
                .iter()
                .flatten()
                .all(|channel| channel[..len].iter().copied().all(usable))
    }

    // A non-conforming processor can swap a channel array or overwrite one entry.
    // Quarantine the instance before reusing its buffers on the next call.
    pub fn layout_intact(&self) -> bool {
        self.inputs
            .iter()
            .chain(&self.outputs)
            .zip(self.input_samples.iter().chain(&self.output_samples))
            .zip(&self._pointers)
            .all(|((bus, channels), ptrs)| {
                bus.numChannels as usize == channels.len()
                    && unsafe { bus.__field0.channelBuffers32 }.cast_const() == ptrs.as_ptr()
                    && ptrs
                        .iter()
                        .zip(channels)
                        .all(|(&ptr, buf)| ptr.cast_const() == buf.as_ptr())
            })
    }

    pub fn process_layout_intact(
        &self,
        data: &vst3::Steinberg::Vst::ProcessData,
        frames: usize,
    ) -> bool {
        data.numSamples as usize == frames
            && data.numInputs as usize == self.inputs.len()
            && data.numOutputs as usize == self.outputs.len()
            && data.symbolicSampleSize == 0
            && (self.inputs.is_empty() || data.inputs.cast_const() == self.inputs.as_ptr())
            && data.outputs.cast_const() == self.outputs.as_ptr()
            && self.layout_intact()
    }

    fn output(&self, bus: usize, ch: usize, len: usize) -> Result<Option<&[f32]>, ()> {
        let data = self
            .output_samples
            .get(bus)
            .and_then(|b| b.get(ch))
            .ok_or(())?;
        if self.outputs[bus].silenceFlags & (1u64 << ch) != 0 {
            return Ok(None);
        }
        let samples = data.get(..len).ok_or(())?;
        if !samples.iter().copied().all(usable) {
            return Err(());
        }
        Ok(Some(samples))
    }

    pub fn patch_outputs(&self, aux: &mut Aux, len: usize) -> bool {
        for pin in &mut aux.outputs {
            match self.output(pin.bus as usize, pin.channel as usize, len) {
                Ok(Some(data)) => pin.data[..len].copy_from_slice(data),
                Ok(None) => pin.data[..len].fill(0.),
                Err(()) => {
                    aux.silence();
                    return false;
                }
            }
        }
        true
    }

    pub fn copy_output(&self, left: &mut [f32], right: &mut [f32]) -> bool {
        let stereo = self.output_samples.first().is_some_and(|b| b.len() > 1);
        for (channel, dest) in [(0, left), (usize::from(stereo), right)] {
            match self.output(0, channel, dest.len()) {
                Ok(Some(data)) => dest.copy_from_slice(data),
                Ok(None) => dest.fill(0.),
                Err(()) => return false,
            }
        }
        true
    }

    pub fn copy_output_interleaved(&self, frames: &mut [[f32; 2]]) -> bool {
        let ch = usize::from(self.output_samples.first().is_some_and(|b| b.len() > 1));
        let (Ok(left), Ok(right)) = (
            self.output(0, 0, frames.len()),
            self.output(0, ch, frames.len()),
        ) else {
            return false;
        };
        for (i, dst) in frames.iter_mut().enumerate() {
            *dst = [left.map_or(0., |l| l[i]), right.map_or(0., |r| r[i])];
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::super::{AudioBusBuffers, AudioBusBuffers__type0, Channel};
    use super::*;
    fn fixture() -> Buffers {
        let mut b = Buffers::empty();
        let mut lane = Box::new([0.25; 512]);
        let mut right = Box::new([0.50; 512]);
        let mut ptrs = vec![lane.as_mut_ptr(), right.as_mut_ptr()];
        b.outputs.push(AudioBusBuffers {
            numChannels: 2,
            silenceFlags: 0,
            __field0: AudioBusBuffers__type0 {
                channelBuffers32: ptrs.as_mut_ptr(),
            },
        });
        b.output_samples.push(vec![lane, right]);
        b._pointers.push(ptrs);
        b
    }
    fn pin(bus: u8, channel: u8) -> Channel {
        Channel {
            bus,
            channel,
            data: Box::new([0.9; 512]),
        }
    }
    #[test]
    fn stale_descriptor_or_modified_channel_is_not_reused() {
        let mut b = fixture();
        assert!(b.layout_intact());
        b._pointers[0][1] = std::ptr::null_mut();
        assert!(!b.layout_intact());
        let mut b = fixture();
        b.outputs[0].numChannels = 3;
        assert!(!b.layout_intact());
    }
    #[test]
    fn process_cannot_redirect_a_host_buffer_or_change_the_block_size() {
        let mut b = fixture();
        let mut data: vst3::Steinberg::Vst::ProcessData = unsafe { std::mem::zeroed() };
        data.numOutputs = 1;
        data.outputs = b.outputs.as_mut_ptr();
        data.numSamples = 64;
        assert!(b.process_layout_intact(&data, 64));
        data.numSamples = 128;
        assert!(!b.process_layout_intact(&data, 64));
        data.numSamples = 64;
        data.outputs = std::ptr::null_mut();
        assert!(!b.process_layout_intact(&data, 64));
    }

    #[test]
    fn stereo_and_planar_honor_silence_and_reject_active_corruption() {
        let mut b = fixture();
        let mut l = [1.; 13];
        let mut r = l;
        let mut frames = [[1.; 2]; 13];
        for sample in [f32::NAN, f32::INFINITY, -1e22, 64.] {
            b.output_samples[0][1][12] = sample;
            b.outputs[0].silenceFlags = 2;
            assert!(b.copy_output(&mut l, &mut r));
            assert!(b.copy_output_interleaved(&mut frames));
            assert_eq!(frames, [[0.25, 0.]; 13]);
            assert_eq!(l, [0.25; 13]);
            assert_eq!(r, [0.; 13]);
            b.outputs[0].silenceFlags = 0;
            assert!(!b.copy_output(&mut l, &mut r));
            assert!(!b.copy_output_interleaved(&mut frames));
            assert!(b.copy_output_interleaved(&mut frames[..12]));
        }
    }
    #[test]
    fn stale_route_and_bad_aux_audio_cannot_leak_previous_bus() {
        let mut b = fixture();
        let mut aux = Aux {
            inputs: vec![pin(255, 255)],
            outputs: vec![pin(0, 0), pin(0, 1)],
            key: None,
        };
        assert!(!b.patch_inputs(Some(&aux), 32));
        assert!(b.patch_outputs(&mut aux, 32));
        b.output_samples[0][1][17] = f32::NAN;
        assert!(!b.patch_outputs(&mut aux, 32));
        assert!(aux.outputs.iter().all(|p| p.data.iter().all(|&s| s == 0.)));
        aux.outputs[1] = pin(0, 70);
        assert!(!b.patch_outputs(&mut aux, 32));
    }
    #[test]
    fn bad_key_bus_is_blocked_before_processor() {
        let mut b = Buffers::empty();
        b.input_samples.push(vec![Box::new([1.5; 512])]);
        b.input_samples.push(vec![Box::new([0.; 512])]);
        assert!(b.inputs_valid(64));
        b.input_samples[1][0][17] = f32::INFINITY;
        assert!(b.inputs_valid(17));
        assert!(!b.inputs_valid(18));
    }
}
