//! Preallocated state transfer for bounded look-ahead on a background worker.
use super::{
    MAX_VOICES, NativeSynthEngine as Engine, Voice, ensemble::Ensemble, lfo_scope::Probe,
    performance::Member,
};

impl Engine {
    pub fn active_voices(&self) -> usize {
        if let Some(g) = &self.guitar {
            return g.active();
        }
        self.voices.iter().filter(|v| v.active).count()
    }
    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }
    pub fn shadow(&self) -> Self {
        Self::prepare(
            self.params.clone(),
            self.sample_rate,
            super::Preparation::Serial,
        )
    }
    pub fn sync_lab_controls(&mut self, s: &Self) {
        let range = crate::devices::lab440::offset(crate::devices::lab440::BEND_RANGE);
        let range_changed = self.params.lab[range] != s.params.lab[range];
        self.params.lab = s.params.lab;
        if range_changed {
            self.refresh_lab_bend_range();
        }
        self.params.gain = s.params.gain;
        self.params.touch = s.params.touch;
        self.params.glide = s.params.glide;
        self.master_volume = s.master_volume;
        self.bpm = s.bpm;
    }
}

// Copy only Lab's mutable voice state. Wavetable, pluck and unrelated effects
// never cross threads. All destination buffers are allocated in prepare().
fn copy_voice(a: &mut Voice, b: &Voice) {
    a.channel = b.channel;
    a.deferred = b.deferred;
    a.active = b.active;
    a.note = b.note;
    a.note_id = b.note_id;
    a.age = b.age;
    a.velocity = b.velocity;
    a.pan = b.pan;
    a.mpe_cents = b.mpe_cents;
    a.mpe_ramp = b.mpe_ramp;
    a.mpe_slide = b.mpe_slide;
    a.mpe_pressure = b.mpe_pressure;
    a.voice_rand = b.voice_rand;
    a.rng = b.rng;
    a.freq = b.freq;
    a.target_freq = b.target_freq;
    a.env = b.env;
    a.stage = b.stage;
    a.env2_stage = b.env2_stage;
    if b.active {
        a.circuit.copy_from(&b.circuit);
    }
}

pub struct Checkpoint {
    voices: Vec<Voice>,
    ensemble: Ensemble,
    probe: Probe,
    members: [Member; 16],
    age: u64,
    last: f32,
    pedal: bool,
    sustain: [bool; 128],
    bend: f32,
    wheel: f32,
    gain: f32,
}
impl Checkpoint {
    pub fn new(sr: u32) -> Self {
        Self {
            voices: (0..MAX_VOICES).map(|_| Voice::new(1)).collect(),
            ensemble: Ensemble::new(sr),
            probe: Probe::new(sr),
            members: [Member::default(); 16],
            age: 0,
            last: 0.,
            pedal: false,
            sustain: [false; 128],
            bend: 1.,
            wheel: 0.,
            gain: 0.,
        }
    }
    pub fn save(&mut self, s: &Engine) {
        for (a, b) in self.voices.iter_mut().zip(&s.voices) {
            copy_voice(a, b);
        }
        self.ensemble.clone_from(&s.ensemble);
        self.probe.copy_from(&s.probe);
        self.members = s.members;
        self.age = s.age_counter;
        self.last = s.last_freq;
        self.pedal = s.sustain_pedal;
        self.sustain = s.sustained_notes;
        self.bend = s.pitch_bend_ratio;
        self.wheel = s.mod_wheel;
        self.gain = s.gain_smooth;
    }
    pub fn restore(&self, s: &mut Engine) {
        for (a, b) in s.voices.iter_mut().zip(&self.voices) {
            copy_voice(a, b);
        }
        s.ensemble.clone_from(&self.ensemble);
        s.probe.copy_from(&self.probe);
        s.members = self.members;
        s.age_counter = self.age;
        s.last_freq = self.last;
        s.sustain_pedal = self.pedal;
        s.sustained_notes = self.sustain;
        s.pitch_bend_ratio = self.bend;
        s.mod_wheel = self.wheel;
        s.gain_smooth = self.gain;
    }
}
