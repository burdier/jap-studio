//! Headless contract for the drum sampler / Simpler. Musical units; no UI or native engine.
pub mod chop;
pub mod window;
use crate::{ParameterId, ParameterSpec, devices::filter::FilterMode};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayMode {
    Classic,
    OneShot,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DrumPadMode {
    #[default]
    OneShot,
    Gate,
    LoopFwd,
    LoopPingPong,
}

impl DrumPadMode {
    pub const ALL: [Self; 4] = [Self::OneShot, Self::Gate, Self::LoopFwd, Self::LoopPingPong];

    pub fn label(self) -> &'static str {
        match self {
            Self::OneShot => "1-Shot",
            Self::Gate => "Gate",
            Self::LoopFwd => "Loop",
            Self::LoopPingPong => "Bounce",
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            Self::OneShot => "1S",
            Self::Gate => "GATE",
            Self::LoopFwd => "LOOP",
            Self::LoopPingPong => "↔",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PadFxPreset {
    Clean,
    VinylWarm,
    TapeStop,
    RadioHp,
    PunchSub,
}

impl PadFxPreset {
    pub const ALL: [Self; 5] = [
        Self::VinylWarm,
        Self::TapeStop,
        Self::RadioHp,
        Self::PunchSub,
        Self::Clean,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Clean => "Clean",
            Self::VinylWarm => "Vinyl",
            Self::TapeStop => "TapeStop",
            Self::RadioHp => "Radio",
            Self::PunchSub => "Punch",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct SamplerParams {
    values: [f32; 31],
    pub mode: PlayMode,
    pub chop: Option<chop::Chop>,
    pub looped: bool,
    pub ping_pong: bool,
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
pub const FADE_IN: usize = 27;
pub const FADE_OUT: usize = 28;
pub const CLASSIC_START: usize = 29;
pub const CLASSIC_LENGTH: usize = 30;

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

pub const PARAMS: [ParameterSpec; 31] = [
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
    spec(FADE_IN, "fade_in", "Fade In", "ms", 0., 10000., 0.1),
    spec(FADE_OUT, "fade_out", "Fade Out", "ms", 0., 10000., 0.1),
    spec(CLASSIC_START, "classic_start", "Start", "%", 0., 99.9, 0.),
    spec(
        CLASSIC_LENGTH,
        "classic_length",
        "Length",
        "%",
        0.1,
        100.,
        100.,
    ),
];

impl Default for SamplerParams {
    fn default() -> Self {
        Self {
            values: PARAMS.map(|s| s.default),
            mode: PlayMode::Classic,
            chop: None,
            looped: false,
            ping_pong: false,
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
        if matches!(id, FADE_IN | FADE_OUT)
            && value != self.values[id]
            && let Some(chop) = &mut self.chop
        {
            chop.legacy_envelope = false;
        }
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
        if matches!(id, FADE_IN | FADE_OUT) {
            self.get(id).ln_1p() / s.max.ln_1p()
        } else if matches!(id, CUTOFF | EQ_LOW_FREQ | EQ_MID_FREQ | EQ_HIGH_FREQ) {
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
        if matches!(id, FADE_IN | FADE_OUT) {
            (s.max.ln_1p() * f).exp_m1().min(s.max)
        } else if matches!(id, CUTOFF | EQ_LOW_FREQ | EQ_MID_FREQ | EQ_HIGH_FREQ) {
            s.min * (s.max / s.min).powf(f)
        } else {
            s.min + f * (s.max - s.min)
        }
    }

    /// The part of a sample setup that sfizz bakes into its regions. Exclude
    /// continuous controls so changing pan or gain never steals a playing voice.
    pub fn region_config(&self) -> Self {
        let mut config = self.clone();
        for (id, spec) in PARAMS.iter().enumerate() {
            if !self.requires_prepare(id) {
                config.values[id] = spec.default;
            }
        }
        config
    }

    pub fn requires_prepare(&self, id: usize) -> bool {
        // Chop times its end fade from the duration at the tuned playback rate.
        live_control(self, id).is_none()
            || (id == TUNE && self.chop.is_some() && self.mode == PlayMode::OneShot)
    }

    pub fn loop_active(&self) -> bool {
        self.looped && self.chop.is_none_or(|c| c.page == chop::Page::Classic)
    }

    pub fn retriggers_held_key(&self) -> bool {
        // A new strike on a Trigger slice always starts a voice. Poly without
        // Retrig lets the previous voice finish, Mono/Thru replace it.
        (self.mode == PlayMode::OneShot && (self.choke || self.slices().is_some()))
            || self.chop.is_some_and(|c| !c.is_polyphonic() || c.retrig)
    }

    pub fn play_full_sample(&mut self) {
        self.mode = PlayMode::OneShot;
        self.looped = false;
        self.ping_pong = false;
        self.set(SUSTAIN, 100.);
    }

    pub fn pad_mode(&self) -> DrumPadMode {
        match self.mode {
            PlayMode::OneShot => DrumPadMode::OneShot,
            PlayMode::Classic if self.looped && self.ping_pong => DrumPadMode::LoopPingPong,
            PlayMode::Classic if self.looped => DrumPadMode::LoopFwd,
            PlayMode::Classic => DrumPadMode::Gate,
        }
    }

    pub fn set_pad_mode(&mut self, mode: DrumPadMode) {
        match mode {
            DrumPadMode::OneShot => {
                self.mode = PlayMode::OneShot;
                self.looped = false;
                self.ping_pong = false;
                self.set(SUSTAIN, 100.);
            }
            DrumPadMode::Gate => {
                self.mode = PlayMode::Classic;
                self.looped = false;
                self.ping_pong = false;
                self.set(ATTACK, self.get(ATTACK).min(5.0));
                self.set(SUSTAIN, 100.);
                self.set(RELEASE, self.get(RELEASE).clamp(4., 120.));
            }
            DrumPadMode::LoopFwd => {
                self.mode = PlayMode::Classic;
                self.looped = true;
                self.ping_pong = false;
                self.set(SUSTAIN, 100.);
                self.set(RELEASE, self.get(RELEASE).clamp(4., 150.));
                if self.get(LOOP_XFADE) < 1.0 {
                    self.set(LOOP_XFADE, 2.0);
                }
            }
            DrumPadMode::LoopPingPong => {
                self.mode = PlayMode::Classic;
                self.looped = true;
                self.ping_pong = true;
                self.set(SUSTAIN, 100.);
                self.set(RELEASE, self.get(RELEASE).clamp(4., 150.));
                if self.get(LOOP_XFADE) < 1.0 {
                    self.set(LOOP_XFADE, 2.0);
                }
            }
        }
    }

    pub fn cycle_filter_mode(&mut self) {
        if !self.filter {
            self.filter = true;
            self.filter_mode = FilterMode::LowPass;
            if self.get(CUTOFF) >= 18000.0 {
                self.set(CUTOFF, 5500.0);
            }
        } else {
            match self.filter_mode {
                FilterMode::LowPass => {
                    self.filter_mode = FilterMode::HighPass;
                    if self.get(CUTOFF) >= 12000.0 {
                        self.set(CUTOFF, 450.0);
                    }
                }
                FilterMode::HighPass => {
                    self.filter_mode = FilterMode::BandPass;
                    if self.get(CUTOFF) <= 80.0 || self.get(CUTOFF) >= 14000.0 {
                        self.set(CUTOFF, 1400.0);
                    }
                }
                FilterMode::BandPass => {
                    self.filter = false;
                }
            }
        }
    }

    pub fn apply_pad_fx(&mut self, preset: PadFxPreset) {
        match preset {
            PadFxPreset::Clean => {
                self.reverse = false;
                self.filter = false;
                self.filter_mode = FilterMode::LowPass;
                self.set(CUTOFF, 20000.);
                self.set(RESONANCE, 0.);
                self.set(TUNE, 0.);
                self.set(PITCH_ENV, 0.);
                self.set(PITCH_DECAY, 80.);
                self.set(ATTACK, 0.);
                self.set(GAIN, 0.);
                self.set_pad_mode(DrumPadMode::OneShot);
            }
            PadFxPreset::VinylWarm => {
                self.filter = true;
                self.filter_mode = FilterMode::LowPass;
                self.set(CUTOFF, 3600.);
                self.set(RESONANCE, 3.5);
                self.set(ATTACK, 2.5);
                self.set(PITCH_ENV, 0.);
                self.set(GAIN, 1.5);
                self.choke = true;
            }
            PadFxPreset::TapeStop => {
                self.filter = true;
                self.filter_mode = FilterMode::LowPass;
                self.set(CUTOFF, 6500.);
                self.set(RESONANCE, 1.5);
                self.set(PITCH_ENV, -18.);
                self.set(PITCH_DECAY, 260.);
                self.set_pad_mode(DrumPadMode::Gate);
            }
            PadFxPreset::RadioHp => {
                self.filter = true;
                self.filter_mode = FilterMode::BandPass;
                self.set(CUTOFF, 1650.);
                self.set(RESONANCE, 4.5);
                self.set(PITCH_ENV, 0.);
                self.set(GAIN, 2.0);
            }
            PadFxPreset::PunchSub => {
                self.filter = true;
                self.filter_mode = FilterMode::LowPass;
                self.set(CUTOFF, 9000.);
                self.set(RESONANCE, 1.0);
                self.set(PITCH_ENV, 14.);
                self.set(PITCH_DECAY, 48.);
                self.set(ATTACK, 0.);
                self.set(GAIN, 2.5);
            }
        }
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
        self.ping_pong = false;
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
