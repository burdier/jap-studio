//! Normalized, stable parameter IDs for external hosts. Patch changes and
//! state restores only copy fixed-size data. No strings cross the audio thread.
use crate::{
    audio::synth::NativeSynthEngine,
    devices::{lab440 as lab, synth::param},
};
mod params;
pub use params::{PARAMS, Param};
pub const PRESETS: &[&str] = &lab::NAMES;
const PROGRAM_MAX: usize = PRESETS.len() - 1;
const MAGIC: [u8; 6] = *b"L440\x02\x00";
pub const LEGACY_STATE_SIZE: usize = 8 + 4 * (lab::offset(lab::B_HQ) + 4);
pub const STATE_SIZE: usize = 8 + 4 * (lab::COUNT + 3);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct State {
    program: u16,
    controls: [f32; 3],
    lab: [f32; lab::COUNT],
}
impl Default for State {
    fn default() -> Self {
        Self::preset(lab::MEDIANOCHE)
    }
}
impl State {
    fn preset(index: usize) -> Self {
        Self {
            program: index as u16,
            controls: [lab::FACTORY_TOUCH, 0., lab::factory_gain(index)],
            lab: lab::factory_patch(index).normalized(),
        }
    }
    pub fn get(&self, id: u32) -> f64 {
        let Ok(id) = u16::try_from(id) else { return 0. };
        match id {
            0 => self.program as f64 / PROGRAM_MAX as f64,
            param::TOUCH..=param::GAIN => self.controls[usize::from(id - param::TOUCH)] as f64,
            lab::FIRST..=lab::LAST | lab::FIRST_LEVEL..=lab::PARAM_END => {
                self.lab[lab::offset(id)] as f64
            }
            _ => 0.,
        }
    }
    pub fn set(&mut self, id: u32, value: f64) {
        let Ok(id) = u16::try_from(id) else { return };
        if !value.is_finite() {
            return;
        }
        let n = value.clamp(0., 1.);
        match id {
            0 => *self = Self::preset((n * PROGRAM_MAX as f64).round() as usize),
            param::TOUCH..=param::GAIN => self.controls[usize::from(id - param::TOUCH)] = n as f32,
            lab::FIRST..=lab::LAST | lab::FIRST_LEVEL..=lab::PARAM_END => {
                self.lab[lab::offset(id)] = n as f32
            }
            _ => (),
        }
    }
    // v2: signature + version, factory program, global controls and the
    // complete Lab patch (including graph slots) as little-endian floats.
    pub fn encode(&self) -> [u8; STATE_SIZE] {
        let mut b = [0; STATE_SIZE];
        b[..6].copy_from_slice(&MAGIC);
        b[6..8].copy_from_slice(&self.program.to_le_bytes());
        for (v, slot) in self
            .controls
            .iter()
            .chain(&self.lab)
            .zip(b[8..].chunks_exact_mut(4))
        {
            slot.copy_from_slice(&v.to_le_bytes());
        }
        b
    }
    pub fn decode(bytes: &[u8]) -> Option<Self> {
        if !(bytes.len() == STATE_SIZE && bytes[..6] == MAGIC
            || bytes.len() == LEGACY_STATE_SIZE && bytes[..6] == *b"L440\x01\x00")
        {
            return None;
        }
        let program = u16::from_le_bytes([bytes[6], bytes[7]]);
        if program as usize > PROGRAM_MAX {
            return None;
        }
        let mut state = Self {
            program,
            controls: [0.; 3],
            lab: lab::LabPatch::default().normalized(),
        };
        for (v, slot) in state
            .controls
            .iter_mut()
            .chain(&mut state.lab)
            .zip(bytes[8..].chunks_exact(4))
        {
            *v = f32::from_le_bytes(slot.try_into().ok()?);
            if !(0.0..=1.0).contains(v) {
                return None;
            }
        }
        Some(state)
    }
}

/// Construct on activation and drop on the host's non-realtime thread.
pub struct Engine {
    core: NativeSynthEngine,
    state: State,
}
impl Engine {
    pub fn new(rate: u32) -> Self {
        Self {
            core: NativeSynthEngine::for_host(rate.clamp(8000, 768000)),
            state: State::default(),
        }
    }
    pub fn reset(&mut self) {
        self.core.reset_host()
    }
    pub fn set_tempo(&mut self, bpm: f32) {
        if bpm.is_finite() {
            self.core.set_tempo(bpm)
        }
    }
    pub fn midi(&mut self, status: u8, d1: u8, d2: u8) {
        if !(0x80..=0xef).contains(&status) || d1 > 127 || d2 > 127 {
            return;
        }
        // The native DAW reserves these CCs for switching internal engines.
        // A Lab 440 plugin must never turn into another instrument.
        if status & 0xf0 == 0xb0 && (102..=113).contains(&d1) {
            return;
        }
        self.core.midi(status, d1, d2);
    }
    pub fn render(&mut self, left: &mut [f32], right: &mut [f32]) {
        for (l, r) in left.chunks_mut(256).zip(right.chunks_mut(256)) {
            self.core.render(l, r);
        }
    }
    pub fn state(&self) -> State {
        self.state
    }
    pub fn set_param(&mut self, id: u32, value: f64) {
        let mut state = self.state;
        state.set(id, value);
        self.set_state(state)
    }
    pub fn set_state(&mut self, state: State) {
        let [touch, glide, gain] = state.controls;
        self.core.apply_host_patch(&state.lab, touch, glide, gain);
        self.state = state;
    }
}
impl Drop for Engine {
    fn drop(&mut self) {
        self.core.shutdown_host();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn v1_and_current_hosts_keep_every_wire_and_control() {
        let mut state = State::default();
        let mut ids = std::collections::HashSet::new();
        for p in PARAMS {
            assert!(ids.insert(p.id), "duplicate id {}", p.id);
            if p.id != 0 {
                state.set(p.id, 0.3125);
                assert_eq!(state.get(p.id), 0.3125);
            }
        }
        assert_eq!(ids.len(), lab::COUNT + 4);
        let bytes = state.encode();
        assert_eq!(State::decode(&bytes), Some(state));
        assert!(State::decode(&bytes[..LEGACY_STATE_SIZE]).is_none());
        let mut old = bytes[..LEGACY_STATE_SIZE].to_vec();
        old[4] = 1;
        let restored = State::decode(&old).unwrap();
        for p in PARAMS {
            let expected = if p.id <= u32::from(lab::B_HQ) {
                state
            } else {
                State::default()
            };
            assert_eq!(restored.get(p.id), expected.get(p.id));
        }
    }
}
