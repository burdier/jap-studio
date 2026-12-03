//! Headless contract for the drum sampler / Simpler. Musical units; no UI or native engine.
use crate::{ParameterId, ParameterSpec, devices::filter::FilterMode};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayMode {
    Classic,
    OneShot,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SamplerParams {
    values: [f32; 27],
    pub mode: PlayMode,
    pub looped: bool,
    pub filter: bool,
    pub filter_mode: FilterMode,
    /// When `false` (Drum mode), any MIDI note triggers the hit at its original pitch.
    pub keytrack: bool,
    /// Reverses sample playback (`direction=reverse` in SFZ).
    pub reverse: bool,
    /// Mutual choke group within the instance (hi-hat choke / single hit).
    pub choke: bool,
}

pub const START: usize = 0;
pub const END: usize = 1;
pub const LOOP_START: usize = 2;
pub const TUNE: usize = 3;
pub const ROOT: usize = 4;
pub const VOICES: usize = 5;
pub const CUTOFF: usize = 6;
pub const RESONANCE: usize = 7;
pub const ATTACK: usize = 8;
pub const DECAY: usize = 9;
pub const SUSTAIN: usize = 10;
pub const RELEASE: usize = 11;
pub const GAIN: usize = 12;
pub const PAN: usize = 13;
pub const HOLD: usize = 14;
pub const PITCH_ENV: usize = 15;
pub const PITCH_DECAY: usize = 16;
pub const VEL_VOLUME: usize = 17;
pub const VEL_FILTER: usize = 18;
pub const LOOP_END: usize = 19;
pub const LOOP_XFADE: usize = 20;
pub const EQ_LOW_FREQ: usize = 21;
pub const EQ_LOW_GAIN: usize = 22;
pub const EQ_MID_FREQ: usize = 23;
pub const EQ_MID_GAIN: usize = 24;
pub const EQ_HIGH_FREQ: usize = 25;
pub const EQ_HIGH_GAIN: usize = 26;

/// First optional parameter for backward compatibility with projects saved before the 3-band EQ.
pub const FIRST_OPTIONAL_PARAM: usize = LOOP_END;

const fn spec(
    id: usize,
    key: &'static str,
    name: &'static str,
    unit: &'static str,
    min: f32,
    max: f32,
    default: f32,
) -> ParameterSpec {
    ParameterSpec {
        id: ParameterId(id as u32),
        key,
        name,
        unit,
        min,
        max,
        default,
    }
}

pub const PARAMS: [ParameterSpec; 27] = [
    spec(START, "start", "Start", "%", 0., 99.9, 0.),
    spec(END, "end", "End", "%", 0.1, 100., 100.),
    spec(LOOP_START, "loop_start", "Loop", "%", 0., 99.9, 0.),
    spec(TUNE, "tune", "Tune", "st", -24., 24., 0.),
    spec(ROOT, "root", "Root Note", "MIDI", 0., 127., 60.),
    spec(VOICES, "voices", "Voices", "", 1., 128., 32.),
    spec(CUTOFF, "cutoff", "Cutoff", "Hz", 20., 20000., 20000.),
    spec(RESONANCE, "resonance", "Resonance", "dB", 0., 24., 0.),
    spec(ATTACK, "attack", "Attack", "ms", 0., 10000., 5.),
    spec(DECAY, "decay", "Decay", "ms", 0., 10000., 600.),
    spec(SUSTAIN, "sustain", "Sustain", "%", 0., 100., 100.),
    spec(RELEASE, "release", "Release", "ms", 1., 10000., 50.),
    spec(GAIN, "gain", "Volume", "dB", -60., 6., 0.),
    spec(PAN, "pan", "Pan", "%", -100., 100., 0.),
    spec(HOLD, "hold", "Hold", "ms", 0., 5000., 40.),
    spec(PITCH_ENV, "pitch_env", "Pitch Env", "st", -24., 24., 0.),
    spec(
        PITCH_DECAY,
        "pitch_decay",
        "Pitch Decay",
        "ms",
        1.,
        2000.,
        80.,
    ),
    spec(VEL_VOLUME, "vel_volume", "Vel → Vol", "%", 0., 100., 80.),
    spec(
        VEL_FILTER,
        "vel_filter",
        "Vel → Cut",
        "ct",
        -4800.,
        4800.,
        0.,
    ),
    spec(LOOP_END, "loop_end", "Loop End", "%", 0.1, 100., 100.),
    spec(LOOP_XFADE, "loop_xfade", "XFade", "%", 0., 20., 1.),
    spec(EQ_LOW_FREQ, "eq_low_freq", "Low Hz", "Hz", 30., 500., 120.),
    spec(EQ_LOW_GAIN, "eq_low_gain", "Low dB", "dB", -18., 18., 0.),
    spec(
        EQ_MID_FREQ,
        "eq_mid_freq",
        "Mid Hz",
        "Hz",
        200.,
        6000.,
        1000.,
    ),
    spec(EQ_MID_GAIN, "eq_mid_gain", "Mid dB", "dB", -18., 18., 0.),
    spec(
        EQ_HIGH_FREQ,
        "eq_high_freq",
        "High Hz",
        "Hz",
        1500.,
        18000.,
        6000.,
    ),
    spec(EQ_HIGH_GAIN, "eq_high_gain", "High dB", "dB", -18., 18., 0.),
];

impl Default for SamplerParams {
    fn default() -> Self {
        Self {
            values: PARAMS.map(|s| s.default),
            mode: PlayMode::Classic,
            looped: false,
            filter: true,
            filter_mode: FilterMode::LowPass,
            keytrack: true,
            reverse: false,
            choke: false,
        }
    }
}
impl SamplerParams {
    pub fn get(&self, id: usize) -> f32 {
        self.values[id]
    }
    pub fn set(&mut self, id: usize, value: f32) {
        if !value.is_finite() || id >= PARAMS.len() {
            return;
        }
        let s = PARAMS[id];
        let value = value.clamp(s.min, s.max);
        self.values[id] = if matches!(id, ROOT | VOICES) {
            value.round()
        } else {
            value
        };
        match id {
            START => {
                self.values[START] = self.values[START].min(self.values[END] - 0.1);
                self.values[LOOP_START] = self.values[LOOP_START].max(self.values[START]);
                self.values[LOOP_END] = self.values[LOOP_END]
                    .max(self.values[LOOP_START] + 0.1)
                    .min(self.values[END]);
            }
            END => {
                self.values[END] = self.values[END].max(self.values[START] + 0.1);
                self.values[LOOP_END] = self.values[LOOP_END].min(self.values[END]);
                self.values[LOOP_START] = self.values[LOOP_START]
                    .min(self.values[LOOP_END] - 0.1)
                    .max(self.values[START]);
            }
            LOOP_START => {
                self.values[id] = value.clamp(
                    self.values[START],
                    (self.values[LOOP_END] - 0.1).max(self.values[START]),
                );
            }
            LOOP_END => {
                self.values[id] = value.clamp(
                    (self.values[LOOP_START] + 0.1).min(self.values[END]),
                    self.values[END],
                );
            }
            _ => {}
        }
    }
    pub fn fraction(&self, id: usize) -> f32 {
        let s = PARAMS[id];
        if matches!(id, CUTOFF | EQ_LOW_FREQ | EQ_MID_FREQ | EQ_HIGH_FREQ) {
            ((self.get(id) / s.min).ln() / (s.max / s.min).ln()).clamp(0., 1.)
        } else {
            ((self.get(id) - s.min) / (s.max - s.min)).clamp(0., 1.)
        }
    }
    pub fn linear_fraction(&self, id: usize) -> f32 {
        let s = PARAMS[id];
        ((self.get(id) - s.min) / (s.max - s.min)).clamp(0., 1.)
    }
    pub fn value_at(id: usize, fraction: f32) -> f32 {
        let s = PARAMS[id];
        let f = fraction.clamp(0., 1.);
        if matches!(id, CUTOFF | EQ_LOW_FREQ | EQ_MID_FREQ | EQ_HIGH_FREQ) {
            s.min * (s.max / s.min).powf(f)
        } else {
            s.min + f * (s.max - s.min)
        }
    }

    pub fn play_full_sample(&mut self) {
        self.mode = PlayMode::OneShot;
        self.looped = false;
        self.set(SUSTAIN, 100.);
    }

    pub fn reset_eq(&mut self) {
        for id in [
            EQ_LOW_FREQ,
            EQ_LOW_GAIN,
            EQ_MID_FREQ,
            EQ_MID_GAIN,
            EQ_HIGH_FREQ,
            EQ_HIGH_GAIN,
        ] {
            self.set(id, PARAMS[id].default);
        }
    }

    /// Configures Simpler for one-shot drum programming (1-Shot + AHD + Fixed Pitch + Choke).
    pub fn apply_drum_preset(&mut self) {
        self.mode = PlayMode::OneShot;
        self.looped = false;
        self.keytrack = false;
        self.choke = true;
        self.filter = true;
        self.set(VOICES, 4.);
        self.set(ATTACK, 0.5);
        self.set(HOLD, 35.);
        self.set(DECAY, 320.);
        self.set(SUSTAIN, 0.);
        self.set(RELEASE, 40.);
        self.set(VEL_VOLUME, 85.);
    }
}

/// Live parameters (without rebuilding voices) exposed to automation and LFO.
pub const AUTOMATABLE_IDS: &[usize] = &[
    CUTOFF,
    RESONANCE,
    GAIN,
    PAN,
    TUNE,
    ATTACK,
    HOLD,
    DECAY,
    SUSTAIN,
    RELEASE,
    PITCH_ENV,
    PITCH_DECAY,
    EQ_LOW_FREQ,
    EQ_LOW_GAIN,
    EQ_MID_FREQ,
    EQ_MID_GAIN,
    EQ_HIGH_FREQ,
    EQ_HIGH_GAIN,
];

/// Translates a normalized `0.0..=1.0` automation/LFO value to the sampler's live CC (no RT allocations).
pub fn live_control_normalized(id: usize, norm: f32) -> Option<(u8, f32)> {
    if !norm.is_finite() || id >= PARAMS.len() {
        return None;
    }
    let f = norm.clamp(0.0, 1.0);
    match id {
        TUNE | CUTOFF | RESONANCE | ATTACK | DECAY | SUSTAIN | RELEASE | GAIN | PAN | HOLD
        | PITCH_ENV | PITCH_DECAY => Some((80 + id as u8, f)),
        EQ_LOW_FREQ | EQ_MID_FREQ | EQ_HIGH_FREQ => {
            let s = PARAMS[id];
            let hz = SamplerParams::value_at(id, f);
            let lin = ((hz - s.min) / (s.max - s.min)).clamp(0.0, 1.0);
            let cc = match id {
                EQ_LOW_FREQ => 101,
                EQ_MID_FREQ => 103,
                _ => 105,
            };
            Some((cc, lin))
        }
        EQ_LOW_GAIN => Some((102, f)),
        EQ_MID_GAIN => Some((104, f)),
        EQ_HIGH_GAIN => Some((106, f)),
        _ => None,
    }
}

/// Private high-resolution CCs for the SFZ instrument. Changes do not rebuild voices.
pub fn live_control(params: &SamplerParams, id: usize) -> Option<(u8, f32)> {
    match id {
        TUNE | CUTOFF | RESONANCE | ATTACK | DECAY | SUSTAIN | RELEASE | GAIN | PAN | HOLD
        | PITCH_ENV | PITCH_DECAY => Some((80 + id as u8, params.fraction(id))),
        // SFZ eqN_freq_oncc and eqN_gain_oncc are linear across the parameter range.
        EQ_LOW_FREQ => Some((101, params.linear_fraction(id))),
        EQ_LOW_GAIN => Some((102, params.linear_fraction(id))),
        EQ_MID_FREQ => Some((103, params.linear_fraction(id))),
        EQ_MID_GAIN => Some((104, params.linear_fraction(id))),
        EQ_HIGH_FREQ => Some((105, params.linear_fraction(id))),
        EQ_HIGH_GAIN => Some((106, params.linear_fraction(id))),
        _ => None,
    }
}
