//! Buffers for all buses, allocated before processing; effect ports are discovered once, before activation.
use vst3::{
    ComPtr,
    Steinberg::{Vst::*, kResultOk},
};
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Bus {
    pub index: u8,
    pub channels: u8,
    pub name: String,
    pub auxiliary: bool,
    pub sidechain: bool,
}
impl Bus {
    // VST3 has no separate sidechain bus type. Keep unlabelled auxes patchable
    // without claiming they are detector inputs. Some hosts expose keys as main.
    fn from_info(index: u8, input: bool, info: &BusInfo, name: String) -> Self {
        let label = name.to_ascii_lowercase();
        let compact: String = label.chars().filter(char::is_ascii_alphanumeric).collect();
        let sidechain = input
            && index > 0
            && (compact.contains("sidechain")
                || label
                    .split(|c: char| !c.is_ascii_alphanumeric())
                    .any(|word| matches!(word, "key" | "sc" | "detector"))
                || matches!(compact.as_str(), "keyin" | "keyinput" | "scin" | "scinput"));
        Self {
            index,
            channels: info.channelCount as u8,
            name,
            auxiliary: info.busType == BusTypes_::kAux as i32,
            sidechain,
        }
    }
}
pub(crate) struct Channel {
    pub bus: u8,
    pub channel: u8,
    pub data: Box<[f32; 512]>,
}
#[derive(Default)]
pub(crate) struct Aux {
    pub inputs: Vec<Channel>,
    pub outputs: Vec<Channel>,
    pub key: Option<Box<[[f32; 2]; 512]>>,
}
impl super::VstEngine {
    pub(crate) fn buses(&self) -> [Vec<Bus>; 2] {
        self.buffers.buses.clone()
    }
}

pub(super) struct Buffers {
    buses: [Vec<Bus>; 2],
    key_bus: Option<usize>,
    pub inputs: Vec<AudioBusBuffers>,
    pub outputs: Vec<AudioBusBuffers>,
    input_samples: Vec<Vec<Box<[f32; 512]>>>,
    output_samples: Vec<Vec<Box<[f32; 512]>>>,
    _pointers: Vec<Vec<*mut f32>>,
}
impl Buffers {
    pub fn empty() -> Self {
        Self {
            buses: Default::default(),
            key_bus: None,
            inputs: Vec::new(),
            outputs: Vec::new(),
            input_samples: Vec::new(),
            output_samples: Vec::new(),
            _pointers: Vec::new(),
        }
    }
    pub fn prepare(component: &ComPtr<IComponent>, effect: bool) -> Result<Self, String> {
        let mut buffers = Self::empty();
        for direction in 0..=1 {
            let count = unsafe { component.getBusCount(0, direction) };
            if !(0..=16).contains(&count) {
                return Err("VST3: unsupported bus count".into());
            }
            for index in 0..count {
                let mut info: BusInfo = unsafe { std::mem::zeroed() };
                super::check(
                    unsafe { component.getBusInfo(0, direction, index, &mut info) },
                    "getBusInfo",
                )?;
                if !(1..=64).contains(&info.channelCount) {
                    return Err("VST3: unsupported channel count".into());
                }
                if (direction == 1 || effect)
                    && index == 0
                    && info.channelCount != 2
                    && !(effect && info.channelCount == 1)
                {
                    return Err("VST3: main output is not stereo".into());
                }
                let mut samples: Vec<_> = (0..info.channelCount)
                    .map(|_| Box::new([0.; 512]))
                    .collect();
                let mut pointers: Vec<_> = samples
                    .iter_mut()
                    .map(|channel| channel.as_mut_ptr())
                    .collect();
                let bus = AudioBusBuffers {
                    numChannels: info.channelCount,
                    silenceFlags: u64::MAX,
                    __field0: AudioBusBuffers__type0 {
                        channelBuffers32: pointers.as_mut_ptr(),
                    },
                };
                buffers._pointers.push(pointers);
                if direction == 0 {
                    buffers.input_samples.push(samples);
                    buffers.inputs.push(bus);
                } else {
                    buffers.output_samples.push(samples);
                    buffers.outputs.push(bus);
                }
                let active = effect || (direction == 1 && index == 0);
                let result =
                    unsafe { component.activateBus(0, direction, index, u8::from(active)) };
                if active && result == kResultOk {
                    let end = info
                        .name
                        .iter()
                        .position(|&n| n == 0)
                        .unwrap_or(info.name.len());
                    let name = String::from_utf16_lossy(&info.name[..end])
                        .trim()
                        .to_owned();
                    let bus = Bus::from_info(index as u8, direction == 0, &info, name);
                    if bus.sidechain && buffers.key_bus.is_none() {
                        buffers.key_bus = Some(index as usize);
                    }
                    buffers.buses[direction as usize].push(bus);
                }
                if active && index == 0 && result != kResultOk {
                    return Err("VST3: could not activate main output".into());
                }
            }
        }
        if effect && buffers.inputs.is_empty() {
            return Err("VST3: effect has no audio input".into());
        }
        if buffers.outputs.is_empty() {
            return Err("VST3 has no audio output".into());
        }
        Ok(buffers)
    }
    pub fn input(&mut self, frames: &[[f32; 2]]) {
        if let Some(bus) = self.input_samples.first_mut() {
            for (i, frame) in frames.iter().enumerate() {
                if bus.len() == 1 {
                    bus[0][i] = (frame[0] + frame[1]) * 0.5;
                } else {
                    bus[0][i] = frame[0];
                    bus[1][i] = frame[1];
                }
            }
            self.inputs[0].silenceFlags = 0;
        }
    }
    pub fn sidechain_input(&mut self, frames: Option<&[[f32; 2]]>, len: usize) {
        let Some(index) = self.key_bus else {
            return;
        };
        let bus = &mut self.input_samples[index];
        let count = len.min(512);
        if let Some(sc) = frames {
            let n = sc.len().min(count);
            for (i, frame) in sc[..n].iter().enumerate() {
                if bus.len() == 1 {
                    bus[0][i] = (frame[0] + frame[1]) * 0.5;
                } else {
                    bus[0][i] = frame[0];
                    bus[1][i] = frame[1];
                }
            }
            for channel in bus.iter_mut() {
                channel[n..count].fill(0.0);
            }
            for channel in bus.iter_mut().skip(2) {
                channel[..n].fill(0.0);
            }
            self.inputs[index].silenceFlags = 0;
        } else {
            for channel in bus.iter_mut() {
                channel[..count].fill(0.0);
            }
            self.inputs[index].silenceFlags = u64::MAX;
        }
    }
    pub fn patch_inputs(&mut self, aux: Option<&Aux>, len: usize) {
        for (index, bus) in self.input_samples.iter_mut().enumerate().skip(1) {
            if Some(index) == self.key_bus
                && !aux.is_some_and(|a| a.inputs.iter().any(|p| p.bus as usize == index))
            {
                continue;
            }
            self.inputs[index].silenceFlags = u64::MAX;
            for channel in bus {
                channel[..len].fill(0.);
            }
        }
        if let Some(aux) = aux {
            for p in &aux.inputs {
                let b = p.bus as usize;
                self.input_samples[b][p.channel as usize][..len].copy_from_slice(&p.data[..len]);
                self.inputs[b].silenceFlags &= !(1u64 << p.channel);
            }
        }
    }
    pub fn patch_outputs(&self, aux: &mut Aux, len: usize) {
        for p in &mut aux.outputs {
            let b = p.bus as usize;
            if self.outputs[b].silenceFlags & (1u64 << p.channel) != 0 {
                p.data[..len].fill(0.);
                continue;
            }
            let samples = &self.output_samples[b][p.channel as usize][..len];
            for (out, &v) in p.data.iter_mut().zip(samples) {
                *out = if v.is_finite() { v } else { 0. };
            }
        }
    }
    pub fn clear_len(&mut self, len: usize) {
        let count = len.min(512);
        for bus in &mut self.outputs {
            bus.silenceFlags = 0;
        }
        for bus in &mut self.output_samples {
            for channel in bus {
                channel[..count].fill(0.);
            }
        }
    }
    pub fn copy_output(&self, left: &mut [f32], right: &mut [f32]) {
        left.copy_from_slice(&self.output_samples[0][0][..left.len()]);
        let bus = &self.output_samples[0];
        right.copy_from_slice(&bus.get(1).unwrap_or(&bus[0])[..right.len()]);
    }
    /// Copies directly into interleaved stereo frames in a single pass and checks finiteness.
    pub fn copy_output_interleaved(&self, frames: &mut [[f32; 2]]) -> bool {
        let bus = &self.output_samples[0];
        let left = &bus[0];
        let right = bus.get(1).unwrap_or(left);
        let mut all_finite = true;
        for (i, frame) in frames.iter_mut().enumerate() {
            let l = left[i];
            let r = right[i];
            all_finite &= l.is_finite() & r.is_finite();
            *frame = [l, r];
        }
        all_finite
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_secondary_key_inputs_are_sidechains() {
        let mut info: BusInfo = unsafe { std::mem::zeroed() };
        info.channelCount = 2;
        info.busType = BusTypes_::kAux as i32;
        let bus = |i, input, name: &str| Bus::from_info(i, input, &info, name.into());
        assert!(bus(2, true, "Side-chain L/R").sidechain);
        assert!(bus(1, true, "Key Input").sidechain);
        assert!(!bus(0, true, "Sidechain").sidechain);
        assert!(!bus(1, false, "Sidechain").sidechain);
        assert!(!bus(1, true, "Aux 1").sidechain);
        assert!(bus(1, false, "Band 2").auxiliary);
        assert!(!bus(1, true, "Side").sidechain);
    }

    #[test]
    fn routed_channels_override_external_key_and_clear_disconnected_aux() {
        let mut b = Buffers::empty();
        for _ in 0..3 {
            b.inputs.push(AudioBusBuffers {
                numChannels: 2,
                silenceFlags: 0,
                __field0: AudioBusBuffers__type0 {
                    channelBuffers32: std::ptr::null_mut(),
                },
            });
            b.input_samples
                .push(vec![Box::new([0.; 512]), Box::new([0.; 512])]);
        }
        b.sidechain_input(Some(&[[1., 1.]; 37]), 37);
        assert_eq!(b.input_samples[1][0][0], 0.);
        b.key_bus = Some(2);
        let port = |bus, channel, v| Channel {
            bus,
            channel,
            data: Box::new([v; 512]),
        };
        let aux = Aux {
            inputs: vec![port(1, 1, 0.4), port(2, 0, 0.7)],
            ..Default::default()
        };
        b.sidechain_input(Some(&[[1., 1.]; 37]), 37);
        b.patch_inputs(Some(&aux), 37);
        assert_eq!(b.input_samples[1][0][21], 0.);
        assert_eq!(b.input_samples[1][1][21], 0.4);
        assert_eq!(b.input_samples[2][0][21], 0.7);
        assert_eq!(b.inputs[1].silenceFlags & 3, 1);
        assert_eq!(b.inputs[2].silenceFlags & 3, 2);
        b.sidechain_input(Some(&[[1., 1.]; 37]), 37);
        b.patch_inputs(None, 37);
        assert_eq!(b.input_samples[1][0][21], 0.);
        assert_eq!(b.input_samples[2][0][21], 1.);
        assert_eq!(b.input_samples[2][1][21], 1.);
    }
}
