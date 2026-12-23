use super::{PROGRAM_MAX, State};
use crate::devices::{lab440::*, synth::param};

#[derive(Clone, Copy, Debug)]
pub struct Param {
    pub id: u32,
    pub name: &'static str,
    pub steps: u32,
}
impl Param {
    /// Human-readable discrete values. Hosts pass integer steps here,
    /// independent of whether their native automation range is normalized.
    pub fn step_label(&self, step: u32) -> Option<&'static str> {
        if step > self.steps {
            return None;
        }
        match self.id as u16 {
            0 => super::PRESETS.get(step as usize).copied(),
            DELAY_SYNC => fx::DIVISIONS.get(step as usize).copied(),
            FILTER_MODEL | B_FILTER_MODEL => Some(filter_name(step as f32 / 2.)),
            HQ | B_HQ => Some(if step == 0 { "1x" } else { "2x" }),
            MPE => Some(if step == 0 { "Off" } else { "On" }),
            variation::MODE => ["Vintage", "Linked", "Independent"]
                .get(step as usize)
                .copied(),
            _ => None,
        }
    }
    pub fn step_offset(&self) -> u32 {
        u32::from(matches!(self.id as u16, UNISON | BEND_RANGE))
    }
    pub fn parse_step(&self, text: &str) -> Option<u32> {
        if self.steps == 0 {
            return None;
        }
        if let Some(i) = (0..=self.steps).find(|&i| {
            self.step_label(i)
                .is_some_and(|n| n.eq_ignore_ascii_case(text.trim()))
        }) {
            return Some(i);
        }
        let i = text
            .trim()
            .parse::<u32>()
            .ok()?
            .checked_sub(self.step_offset())?;
        (i <= self.steps).then_some(i)
    }
    pub fn default_value(&self) -> f64 {
        State::default().get(self.id)
    }
}
macro_rules! controls {
    ($($id:expr => $name:literal $(, $steps:expr)?);* $(;)?) => {
        &[$(Param { id:$id as u32, name:$name, steps:0 $(+ $steps)? }),*]
    }
}
pub const PARAMS: &[Param] = controls! {
    0 => "Preset", PROGRAM_MAX as u32;
    param::GAIN => "Output level"; param::TOUCH => "Velocity sensitivity";
    TUNE => "Tune"; SHAPE => "Pulse"; MIX => "Mix"; SAW => "Saw";
    VINTAGE => "Vintage"; PUSH => "Push"; STRIKE => "Strike";
    PITCH_DROP => "Pitch drop"; DROP_TIME => "Drop time";
    CUTOFF => "Filter A cutoff"; RESONANCE => "Filter A resonance";
    TRACK => "Filter A key tracking"; SWEEP => "Filter A sweep"; FTAU => "Filter A decay";
    FILTER_MODEL => "Filter A model",2; HQ => "Filter A oversampling",1;
    ATTACK => "Attack"; DECAY => "Decay"; SUSTAIN => "Sustain"; RELEASE => "Release";
    DRIVE => "Drive"; ENSEMBLE => "Ensemble"; SPEED => "Ensemble speed";
    UNISON => "Unison",3; DETUNE => "Detune"; SPREAD => "Stereo spread";
    FIRST_LEVEL => "Osc 1 level"; SECOND_LEVEL => "Osc 2 level"; SECOND_INTERVAL => "Osc 2 interval";
    SECOND_SHAPE => "Osc 2 pulse"; SECOND_MIX => "Osc 2 mix";
    THIRD_LEVEL => "Osc 3 level"; THIRD_INTERVAL => "Osc 3 interval"; THIRD_SHAPE => "Osc 3 pulse"; THIRD_MIX => "Osc 3 mix";
    FOURTH_LEVEL => "Osc 4 level"; FOURTH_INTERVAL => "Osc 4 interval"; FOURTH_SHAPE => "Osc 4 pulse"; FOURTH_MIX => "Osc 4 mix";
    LFO_RATE => "LFO rate"; LFO_SHAPE => "LFO shape";
    MOD_ATTACK => "Mod attack"; MOD_DECAY => "Mod decay"; MOD_SUSTAIN => "Mod sustain"; MOD_RELEASE => "Mod release";
    NOISE_LEVEL => "Noise"; SATURATION => "Saturation"; FM_DEPTH => "FM depth";
    MPE => "MPE",1; BEND_RANGE => "MPE bend range",95; PRESSURE_DEPTH => "Pressure depth"; SLIDE_DEPTH => "Slide depth";
    B_CUTOFF => "Filter B cutoff"; B_RESONANCE => "Filter B resonance"; B_DRIVE => "Filter B drive";
    B_TRACK => "Filter B key tracking"; B_SWEEP => "Filter B sweep"; B_FTAU => "Filter B decay";
    B_FILTER_MODEL => "Filter B model",2; B_HQ => "Filter B oversampling",1;
    IMPERFECTIONS => "Imperfections"; RESISTANCE => "Resistance"; CAPACITANCE => "Capacitance"; RAIL => "Supply";
    FILTER_CAP => "Filter A capacitance"; TEMPERATURE => "Filter A temperature";
    B_FILTER_CAP => "Filter B capacitance"; B_TEMPERATURE => "Filter B temperature";
    SNAP => "Snap"; SNAP_TAU => "Snap time"; RES_HIT => "Resonance hit"; RES_TIME => "Resonance time";
    variation::MODE => "Variation mode",2;
    variation::PITCH_SPREAD => "Pitch spread"; variation::PITCH_DRIFT => "Pitch drift"; variation::PHASE => "Start phase";
    variation::FILTER_SPREAD => "Filter spread"; variation::FILTER_DRIFT => "Filter drift"; variation::TIMING => "Envelope timing"; variation::LEVEL => "Level variation";
    lfo::R => "LFO resistance"; lfo::C => "LFO capacitance"; lfo::SKEW => "LFO skew"; lfo::HIGH => "LFO high"; lfo::LOW => "LFO low";
    lfo::SPREAD_RC => "LFO RC spread"; lfo::TEMP => "LFO temperature"; lfo::EDGE => "LFO edge";
    param::GLIDE => "Glide"; FILTER_CONNECTED => "Circuit filter",1; ENVELOPE_CONNECTED => "Circuit envelope",1; OUTPUT_CONNECTED => "Circuit output",1;
    273 => "Cable 01";
    274 => "Cable 02";
    275 => "Cable 03";
    276 => "Cable 04";
    277 => "Cable 05";
    278 => "Cable 06";
    279 => "Cable 07";
    280 => "Cable 08";
    281 => "Cable 09";
    282 => "Cable 10";
    283 => "Cable 11";
    284 => "Cable 12";
    285 => "Cable 13";
    286 => "Cable 14";
    287 => "Cable 15";
    288 => "Cable 16";
    289 => "Cable 17";
    290 => "Cable 18";
    291 => "Cable 19";
    292 => "Cable 20";
    293 => "Cable 21";
    294 => "Cable 22";
    295 => "Cable 23";
    296 => "Cable 24";
    297 => "Cable 25";
    298 => "Cable 26";
    299 => "Cable 27";
    300 => "Cable 28";
    301 => "Cable 29";
    302 => "Cable 30";
    303 => "Cable 31";
    304 => "Cable 32";
    CUSTOM_GRAPH => "Custom routing",1;
    DELAY_MIX => "Delay mix";DELAY_TIME => "Delay time";DELAY_FEEDBACK => "Delay feedback";DELAY_SYNC => "Delay sync",8;DELAY_CROSS => "Ping pong";
    REVERB_MIX => "Reverb mix";REVERB_DECAY => "Reverb decay";REVERB_DAMP => "Reverb damping";REVERB_SIZE => "Reverb size";
    COMP_MIX => "Compressor mix";COMP_THRESHOLD => "Compressor threshold";COMP_RATIO => "Compressor ratio";SINE_BLEND => "Sine blend";
};
