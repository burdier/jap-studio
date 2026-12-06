//! Relative per-note pan: modifies only the voices spawned by that NoteOn.
//! API: https://www.fluidsynth.org/api/group__voice__control.html
//! Pointers do not survive past a synthesis step; bounded buffers, no heap allocation.
use super::{FluidEngine, MAX_VOICES};
use std::ptr::null_mut;

impl FluidEngine {
    pub fn note_on_pan(&mut self, channel: i32, note: i32, velocity: i32, pan: i8) {
        let _guard = super::test_guard();
        if pan == 0 {
            self.note_on_unlocked(channel, note, velocity);
            return;
        }
        let mut voices = [null_mut(); MAX_VOICES];
        let mut previous_ids = [0_u32; MAX_VOICES];
        // The host owns the synth on this thread and does not render between the two reads.
        unsafe {
            (self.api.get_voicelist)(self.synth, voices.as_mut_ptr(), MAX_VOICES as i32, -1);
            let count = voices.iter().take_while(|voice| !voice.is_null()).count();
            for (id, &voice) in previous_ids.iter_mut().zip(&voices[..count]) {
                *id = (self.api.voice_get_id)(voice);
            }
            previous_ids[..count].sort_unstable();
            self.note_on_unlocked(channel, note, velocity);
            voices.fill(null_mut());
            (self.api.get_voicelist)(self.synth, voices.as_mut_ptr(), MAX_VOICES as i32, -1);
            let offset = f32::from(pan) * 500.0 / if pan < 0 { 64.0 } else { 63.0 };
            // GEN_PAN = 17 in SoundFont 2.01. Preserve the preset's stereo image:
            // add the offset to each layer instead of replacing its original pan.
            for &voice in voices.iter().take_while(|voice| !voice.is_null()) {
                let id = (self.api.voice_get_id)(voice);
                if previous_ids[..count].binary_search(&id).is_err() {
                    (self.api.voice_gen_incr)(voice, 17, offset);
                    (self.api.voice_update_param)(voice, 17);
                }
            }
        }
    }
}
