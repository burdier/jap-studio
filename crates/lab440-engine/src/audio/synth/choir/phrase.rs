//! Continue a released phrase on the same channel and clip. Only the opt-in
//! solo mode may transfer an actively held key. Never take a pedal-held note.
use super::super::{EnvStage, NativeSynthEngine, Voice, midi_to_hz};
use crate::devices::synth::choir::MAX_LINK_MS;

impl Voice {
    pub(in crate::audio::synth) fn choir_release(&mut self, window: u32) {
        if !self.active || matches!(self.stage, EnvStage::Release | EnvStage::StealFade) {
            return;
        }
        self.deferred = false;
        self.choir.link_left = if self.env >= 0.55 { window } else { 0 };
        self.stage = EnvStage::Release;
        self.env2_stage = EnvStage::Release;
    }

    pub(in crate::audio::synth) fn choir_tail(&mut self, release: f32, inv_sr: f32) {
        if self.choir.link_left > 0 {
            self.choir.link_left -= 1;
            self.env *= 1. - 2.5 * inv_sr;
        } else {
            // The pedal and the legato window both preserve breath support.
            self.choir.release_seconds += inv_sr;
            self.env *= release;
        }
    }
}

impl NativeSynthEngine {
    pub(in crate::audio::synth) fn release_choir(&mut self, matches_note: impl Fn(&Voice) -> bool) {
        let window =
            (self.params.glide * MAX_LINK_MS * 0.001 * self.sample_rate as f32).round() as u32;
        for v in &mut self.voices {
            if !v.active
                || !matches_note(v)
                || matches!(v.stage, EnvStage::Release | EnvStage::StealFade)
            {
                continue;
            }
            if self.sustain_pedal {
                v.deferred = true;
            } else {
                v.choir_release(window);
            }
        }
    }

    pub(in crate::audio::synth) fn choir_link(
        &mut self,
        note: u8,
        velocity: u8,
        pan: f32,
        channel: u8,
        key: Option<(Option<u64>, u64)>,
    ) -> bool {
        let link = self.params.glide;
        if self.sustain_pedal {
            return false;
        }
        let solo = self.params.voice.filter_drive >= 0.5;
        let mut candidate = None;
        let mut distance = u8::MAX;
        for (idx, v) in self.voices.iter().enumerate() {
            if !v.active
                || v.deferred
                || v.channel != channel
                || v.note_id.map(|k| k.0) != key.map(|k| k.0)
                || matches!(v.stage, EnvStage::StealFade | EnvStage::Off)
            {
                continue;
            }
            if v.note == note {
                return false;
            } // A repeated syllable gets a fresh attack.
            if v.stage != EnvStage::Release {
                if !solo {
                    return false;
                }
                candidate = Some(idx);
                break;
            }
            let delta = note.abs_diff(v.note);
            if link > 0. && v.choir.link_left > 0 && delta <= 7 && delta < distance {
                candidate = Some(idx);
                distance = delta;
            }
        }
        let Some(index) = candidate else {
            return false;
        };
        let v = &mut self.voices[index];
        let hz = midi_to_hz(note);
        v.choir.link_left = 0;
        v.choir.interval_st = 12. * (hz / v.freq.max(1.)).log2();
        // Keep the control clock and the breath noise stream continuous.
        for singer in &mut v.choir.people {
            singer.gesture.link();
        }
        v.choir.slide_from = v.freq;
        v.choir.slide_time = ((0.014 + 0.058 * link) * self.sample_rate as f32).max(1.);
        v.choir.slide_pos = 0.;
        v.choir.velocity_target = f32::from(velocity.min(127)) / 127.;
        v.note = note;
        v.note_id = key;
        v.age = self.age_counter;
        v.target_freq = hz;
        v.pan = pan.clamp(-1., 1.);
        v.mpe_ramp = None;
        v.mpe_cents = 0.;
        if key.is_some() {
            v.mpe_slide = 0.;
            v.mpe_pressure = 0.;
        }
        v.stage = EnvStage::Sustain;
        self.last_freq = hz;
        true
    }
}

impl super::Section {
    pub(in crate::audio::synth) fn stop_link(&mut self) {
        self.link_left = 0;
    }
}
