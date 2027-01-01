//! Lab 440 controls. The project and automation store normalized values.
//! Only the sound engine and panel read the physical units below.
use super::synth::{SynthEngineKind, SynthParams};
mod bank;
mod filter_b;
pub mod fx;
pub use filter_b::*;
pub use fx::{
    COMP_MIX, COMP_RATIO, COMP_THRESHOLD, DELAY_CROSS, DELAY_FEEDBACK, DELAY_MIX, DELAY_SYNC,
    DELAY_TIME, REVERB_DAMP, REVERB_DECAY, REVERB_MIX, REVERB_SIZE, SINE_BLEND,
};
pub mod graph;
pub mod lfo;
pub mod matrix;
pub mod variation;
pub(crate) use bank::factory_gain;
pub use bank::{category, voice_adapted_preset};
use graph::Graph;
pub const DROP_TIME: u16 = 159;
pub const FIRST: u16 = DROP_TIME;
pub const TUNE: u16 = 160;
pub const SHAPE: u16 = 161;
pub const MIX: u16 = 162;
pub const CUTOFF: u16 = 163;
pub const RESONANCE: u16 = 164;
pub const SWEEP: u16 = 165;
pub const FTAU: u16 = 166;
pub const TRACK: u16 = 167;
pub const ATTACK: u16 = 168;
pub const DECAY: u16 = 169;
pub const SUSTAIN: u16 = 170;
pub const RELEASE: u16 = 171;
pub const DRIVE: u16 = 172;
pub const RESISTANCE: u16 = 173;
pub const CAPACITANCE: u16 = 174;
pub const RAIL: u16 = 175;
pub const IMPERFECTIONS: u16 = 176;
pub const FILTER_CONNECTED: u16 = 177;
pub const ENVELOPE_CONNECTED: u16 = 178;
pub const OUTPUT_CONNECTED: u16 = 179;

// Old patches lack these IDs and keep their original filter.
// Preserve the original endpoints (Classic = 0, Ladder = 1).
pub const FILTER_MODEL: u16 = 180;
pub const LADDER: u16 = FILTER_MODEL;
pub const FILTER_CAP: u16 = 181;
pub const TEMPERATURE: u16 = 182;
pub const SNAP: u16 = 183;
pub const SNAP_TAU: u16 = 184;
pub const RES_HIT: u16 = 185;
pub const RES_TIME: u16 = 186;
pub const SECOND_LEVEL: u16 = 187;
pub const SECOND_INTERVAL: u16 = 188;
pub const SECOND_SHAPE: u16 = 189;
pub const SECOND_MIX: u16 = 190;
pub const THIRD_LEVEL: u16 = 191;
pub const THIRD_INTERVAL: u16 = 192;
pub const THIRD_SHAPE: u16 = 193;
pub const THIRD_MIX: u16 = 194;
pub const FOURTH_LEVEL: u16 = 195;
pub const FOURTH_INTERVAL: u16 = 196;
pub const FOURTH_SHAPE: u16 = 197;
pub const FOURTH_MIX: u16 = 198;
pub const PITCH_DROP: u16 = 199;
pub const LAST: u16 = PITCH_DROP;
pub const FIRST_LEVEL: u16 = 256;
pub const LFO_RATE: u16 = 257;
pub const LFO_SHAPE: u16 = 258;
pub const MOD_ATTACK: u16 = 259;
pub const MOD_DECAY: u16 = 260;
pub const MOD_SUSTAIN: u16 = 261;
pub const MOD_RELEASE: u16 = 262;
pub const NOISE_LEVEL: u16 = 263;
pub const SATURATION: u16 = 264;
pub const FM_DEPTH: u16 = 265;
pub const PRESSURE_DEPTH: u16 = 266;
pub const SLIDE_DEPTH: u16 = 267;
pub const UNISON: u16 = 268;
pub const DETUNE: u16 = 269;
pub const SPREAD: u16 = 270;
pub const MPE: u16 = 271;
pub const BEND_RANGE: u16 = 272;

pub const WIRE_BASE: u16 = BEND_RANGE + 1;
pub const CUSTOM_GRAPH: u16 = WIRE_BASE + graph::CAPACITY as u16;
pub const SAW: u16 = 306;
pub const VINTAGE: u16 = 307;
pub const PUSH: u16 = 308;
pub const STRIKE: u16 = 309;
pub const ENSEMBLE: u16 = 310;
pub const SPEED: u16 = 311;
pub const HQ: u16 = 312;
pub const PARAM_END: u16 = SINE_BLEND;
const ORIGINAL_COUNT: usize = (LAST - FIRST + 1) as usize;
pub const COUNT: usize = ORIGINAL_COUNT + (PARAM_END - FIRST_LEVEL + 1) as usize;
pub const fn offset(id: u16) -> usize {
    if id <= LAST {
        (id - FIRST) as usize
    } else {
        ORIGINAL_COUNT + (id - FIRST_LEVEL) as usize
    }
}
const _: () = assert!(
    FIRST_LEVEL >= super::synth::param::MATRIX_BASE + 3 * super::synth::MATRIX_SLOTS as u16
);

const _: () =
    assert!(FIRST > super::synth::param::LFO_POINTS_END && LAST < super::synth::param::MATRIX_BASE);
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layer {
    pub level: f32,
    pub interval: f32,
    pub shape: f32,
    pub mix: f32,
}
impl Layer {
    pub const OFF: Self = Self {
        level: 0.,
        interval: 0.,
        shape: 0.,
        mix: 1.,
    };
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LabPatch {
    pub fx: fx::Controls,
    pub sine_blend: f32,
    pub graph: Graph,
    pub filter_b: FilterParams,
    pub hq: bool,
    pub saw: f32,
    pub vintage: f32,
    pub variation: variation::Variation,
    pub push: f32,
    pub strike: f32,
    pub ensemble: f32,
    pub speed: f32,
    pub first_level: f32,
    pub lfo_trim: [f32; lfo::LEN],
    pub lfo_rate: f32,
    pub lfo_shape: f32,
    pub mod_attack: f32,
    pub mod_decay: f32,
    pub mod_sustain: f32,
    pub mod_release: f32,
    pub noise_level: f32,
    pub saturation: f32,
    pub fm_depth: f32,
    pub pressure_depth: f32,
    pub slide_depth: f32,
    pub unison: usize,
    pub detune: f32,
    pub spread: f32,
    pub mpe: bool,
    pub bend_range: f32,

    pub third: Layer,
    pub fourth: Layer,
    pub pitch_drop: f32,
    pub drop_time: f32,
    pub tune: f32,
    pub shape: f32,
    pub mix: f32,
    pub cutoff: f32,
    pub resonance: f32,
    pub sweep: f32,
    pub ftau: f32,
    pub track: f32,
    pub attack: f32,
    pub decay: f32,
    pub sustain: f32,
    pub release: f32,
    pub drive: f32,
    pub resistance: f32,
    pub capacitance: f32,
    pub rail: f32,
    pub imperfections: f32,
    pub filter_connected: bool,
    pub envelope_connected: bool,
    pub output_connected: bool,
    pub ladder: bool,
    pub bandpass: bool,
    pub res_hit: f32,
    pub res_time: f32,
    pub second_level: f32,
    pub second_interval: f32,
    pub second_shape: f32,
    pub second_mix: f32,
    pub filter_cap: f32,
    pub temperature: f32,
    pub snap: f32,
    pub snap_tau: f32,
}
impl Default for LabPatch {
    fn default() -> Self {
        Self::INIT
    }
}
impl LabPatch {
    const INIT: Self = Self {
        fx: fx::Controls::INIT,
        sine_blend: 0.,
        graph: Graph::STOCK,
        filter_b: FilterParams::INIT,
        hq: false,
        saw: 0.,
        vintage: 0.,
        variation: variation::Variation {
            values: [0.; variation::LEN],
            mode: 0.,
        },
        push: 0.,
        strike: 0.,
        ensemble: 0.,
        speed: 0.,
        first_level: 1.,
        lfo_trim: lfo::NEUTRAL,
        lfo_rate: 4.5,
        lfo_shape: 0.,
        mod_attack: 0.012,
        mod_decay: 0.32,
        mod_sustain: 0.25,
        mod_release: 0.18,
        noise_level: 0.12,
        saturation: 0.4,
        fm_depth: 2.,
        pressure_depth: 0.5,
        slide_depth: 0.65,
        unison: 1,
        detune: 9.,
        spread: 0.72,
        mpe: false,
        bend_range: 48.,

        third: Layer::OFF,
        fourth: Layer::OFF,
        pitch_drop: 0.,
        drop_time: 0.025,
        tune: 0.,
        shape: 0.,
        mix: 1.,
        cutoff: 12000.,
        resonance: 0.,
        sweep: 0.,
        ftau: 0.10,
        track: 0.,
        attack: 0.006,
        decay: 0.25,
        sustain: 1.,
        release: 0.075,
        drive: 0.,
        resistance: 163791.,
        capacitance: 10.,
        rail: 5.,
        imperfections: 1.,
        filter_connected: true,
        envelope_connected: true,
        output_connected: true,
        ladder: false,
        bandpass: false,
        res_hit: 0.,
        res_time: 0.030,
        second_level: 0.,
        second_interval: 12.,
        second_shape: 0.,
        second_mix: 1.,
        filter_cap: 10.,
        temperature: 25.,
        snap: 0.,
        snap_tau: 0.008,
    };
}
pub fn default_value(id: u16) -> f32 {
    LabPatch {
        resistance: 163696.36,
        ..LabPatch::default()
    }
    .normalized()[offset(id)]
}
fn encode(x: f32, low: f32, high: f32) -> f32 {
    (x / low).ln() / (high / low).ln()
}
fn decode(x: f32, low: f32, high: f32) -> f32 {
    low * (high / low).powf(x)
}
pub fn filter_name(value: f32) -> &'static str {
    if value >= 0.75 {
        "BJT Ladder"
    } else if value >= 0.25 {
        "OTA Band"
    } else {
        "Classic"
    }
}
impl LabPatch {
    pub fn layers(&self) -> [Layer; 3] {
        [
            Layer {
                level: self.second_level,
                interval: self.second_interval,
                shape: self.second_shape,
                mix: self.second_mix,
            },
            self.third,
            self.fourth,
        ]
    }
    pub fn normalized(&self) -> [f32; COUNT] {
        let mut result = [0.; COUNT];
        result[..offset(WIRE_BASE)].copy_from_slice(&[
            encode(self.drop_time, 0.005, 0.25),
            (self.tune + 12.) / 24.,
            (1. + self.shape) * 0.5,
            self.mix,
            encode(self.cutoff, 30., 20000.),
            self.resonance,
            self.sweep / 16.,
            encode(self.ftau, 0.01, 3.),
            self.track,
            encode(self.attack, 0.001, 2.),
            encode(self.decay, 0.01, 4.),
            self.sustain,
            encode(self.release, 0.01, 4.),
            self.drive,
            (self.resistance - 150000.) / 20000.,
            (self.capacitance - 8.) / 4.,
            self.rail - 4.5,
            self.imperfections,
            self.filter_connected as u8 as f32,
            self.envelope_connected as u8 as f32,
            self.output_connected as u8 as f32,
            if self.bandpass {
                0.5
            } else {
                f32::from(self.ladder)
            },
            (self.filter_cap - 5.) / 10.,
            (self.temperature - 5.) / 50.,
            self.snap / 5.,
            encode(self.snap_tau, 0.001, 0.050),
            0.5 + 0.5 * self.res_hit,
            encode(self.res_time, 0.003, 0.250),
            0.5 + 0.5 * self.second_level,
            self.second_interval / 24.,
            0.5 + 0.5 * self.second_shape,
            self.second_mix,
            0.5 + 0.5 * self.third.level,
            0.5 + self.third.interval / 48.,
            0.5 + 0.5 * self.third.shape,
            self.third.mix,
            0.5 + 0.5 * self.fourth.level,
            0.5 + self.fourth.interval / 48.,
            0.5 + 0.5 * self.fourth.shape,
            self.fourth.mix,
            self.pitch_drop / 36.,
            self.first_level,
            encode(self.lfo_rate, 0.05, 40.),
            self.lfo_shape,
            encode(self.mod_attack, 0.001, 2.),
            encode(self.mod_decay, 0.01, 4.),
            self.mod_sustain,
            encode(self.mod_release, 0.01, 4.),
            self.noise_level,
            self.saturation,
            self.fm_depth / 24.,
            self.pressure_depth,
            self.slide_depth,
            (self.unison.clamp(1, 4) - 1) as f32 / 3.,
            self.detune / 50.,
            self.spread,
            self.mpe as u8 as f32,
            (self.bend_range - 1.) / 95.,
        ]);
        result[offset(lfo::R)..=offset(lfo::EDGE)].copy_from_slice(&self.lfo_trim);
        result[offset(variation::PITCH_SPREAD)..=offset(variation::LEVEL)]
            .copy_from_slice(&self.variation.values);
        result[offset(variation::MODE)] = self.variation.mode;
        self.filter_b.store(&mut result);
        self.fx.store(&mut result);
        result[offset(SINE_BLEND)] = self.sine_blend;
        result[offset(SAW)..=offset(HQ)].copy_from_slice(&[
            self.saw,
            self.vintage,
            self.push,
            self.strike,
            self.ensemble,
            self.speed,
            f32::from(self.hq),
        ]);
        if !self.graph.is_legacy() {
            result[offset(WIRE_BASE)..offset(CUSTOM_GRAPH)].copy_from_slice(&self.graph.encoded());
            result[offset(CUSTOM_GRAPH)] = 1.;
        }
        result
    }
    pub(crate) fn member_bend_range(params: &SynthParams) -> f32 {
        1. + (95. * params.lab[offset(BEND_RANGE)]).round()
    }

    pub fn from_params(params: &SynthParams) -> Self {
        let n = |id: u16| params.lab[offset(id)];
        let layer = |id| Layer {
            level: 2. * n(id) - 1.,
            interval: 48. * n(id + 1) - 24.,
            shape: 2. * n(id + 2) - 1.,
            mix: n(id + 3),
        };
        Self {
            filter_b: FilterParams::load(&params.lab),
            fx: fx::Controls::load(&params.lab),
            sine_blend: n(SINE_BLEND),
            graph: if n(CUSTOM_GRAPH) >= 0.5 {
                Graph::decode(&params.lab[offset(WIRE_BASE)..offset(CUSTOM_GRAPH)])
            } else {
                Graph::legacy(
                    n(FILTER_CONNECTED) >= 0.5,
                    n(ENVELOPE_CONNECTED) >= 0.5,
                    n(OUTPUT_CONNECTED) >= 0.5,
                )
            },
            hq: n(HQ) >= 0.5,
            saw: n(SAW),
            vintage: n(VINTAGE),
            variation: variation::Variation {
                values: std::array::from_fn(|i| n(variation::PITCH_SPREAD + i as u16)),
                mode: n(variation::MODE),
            },
            push: n(PUSH),
            strike: n(STRIKE),
            ensemble: n(ENSEMBLE),
            speed: n(SPEED),
            first_level: n(FIRST_LEVEL),
            lfo_trim: std::array::from_fn(|i| n(lfo::R + i as u16)),
            lfo_rate: decode(n(LFO_RATE), 0.05, 40.),
            lfo_shape: n(LFO_SHAPE),
            mod_attack: decode(n(MOD_ATTACK), 0.001, 2.),
            mod_decay: decode(n(MOD_DECAY), 0.01, 4.),
            mod_sustain: n(MOD_SUSTAIN),
            mod_release: decode(n(MOD_RELEASE), 0.01, 4.),
            noise_level: n(NOISE_LEVEL),
            saturation: n(SATURATION),
            fm_depth: 24. * n(FM_DEPTH),
            pressure_depth: n(PRESSURE_DEPTH),
            slide_depth: n(SLIDE_DEPTH),
            unison: 1 + (3. * n(UNISON)).round() as usize,
            detune: 50. * n(DETUNE),
            spread: n(SPREAD),
            mpe: n(MPE) >= 0.5,
            bend_range: Self::member_bend_range(params),
            third: layer(THIRD_LEVEL),
            fourth: layer(FOURTH_LEVEL),
            pitch_drop: 36. * n(PITCH_DROP),
            drop_time: decode(n(DROP_TIME), 0.005, 0.25),
            tune: n(TUNE) * 24. - 12.,
            shape: n(SHAPE) * 2. - 1.,
            mix: n(MIX),
            cutoff: decode(n(CUTOFF), 30., 20000.),
            resonance: n(RESONANCE),
            sweep: n(SWEEP) * 16.,
            ftau: decode(n(FTAU), 0.01, 3.),
            track: n(TRACK),
            attack: decode(n(ATTACK), 0.001, 2.),
            decay: decode(n(DECAY), 0.01, 4.),
            sustain: n(SUSTAIN),
            release: decode(n(RELEASE), 0.01, 4.),
            drive: n(DRIVE),
            resistance: 150000. + n(RESISTANCE) * 20000.,
            capacitance: 8. + n(CAPACITANCE) * 4.,
            rail: 4.5 + n(RAIL),
            imperfections: n(IMPERFECTIONS),
            filter_connected: n(FILTER_CONNECTED) >= 0.5,
            envelope_connected: n(ENVELOPE_CONNECTED) >= 0.5,
            output_connected: n(OUTPUT_CONNECTED) >= 0.5,
            ladder: n(FILTER_MODEL) >= 0.75,
            bandpass: (0.25..0.75).contains(&n(FILTER_MODEL)),
            res_hit: 2. * n(RES_HIT) - 1.,
            res_time: decode(n(RES_TIME), 0.003, 0.250),
            second_level: 2. * n(SECOND_LEVEL) - 1.,
            second_interval: (24. * n(SECOND_INTERVAL)).round(),
            second_shape: 2. * n(SECOND_SHAPE) - 1.,
            second_mix: n(SECOND_MIX),
            filter_cap: 5. + 10. * n(FILTER_CAP),
            temperature: 5. + 50. * n(TEMPERATURE),
            snap: n(SNAP) * 5.,
            snap_tau: decode(n(SNAP_TAU), 0.001, 0.050),
        }
    }
}
const ORIGINAL: [&str; 11] = [
    "Lab 440 · Calibrate",
    "Lab 440 · Taurus Pulse",
    "Lab 440 · Taurus Short",
    "Lab 440 · Studio 02",
    "Lab 440 · Studio 22",
    "Lab 440 · Taurus Soft",
    "Lab 440 · Studio 22 Tail",
    "Lab 440 · Taurus Snap",
    "Lab 440 · Studio 22 BJT",
    "Lab 440 · Taurus Contour",
    "Lab 440 · Studio 22 Twin",
];
pub const MEDIANOCHE: usize = 48;
pub const NAMES: [&str; ORIGINAL.len() + bank::NEW.len()] = {
    let mut names = [""; ORIGINAL.len() + bank::NEW.len()];
    let mut i = 0;
    while i < names.len() {
        names[i] = if i < ORIGINAL.len() {
            ORIGINAL[i]
        } else {
            bank::NEW[i - ORIGINAL.len()].0
        };
        i += 1;
    }
    names
};
// Shared fits across notes, without samples. Note length follows MIDI gate.
pub(crate) fn factory_patch(index: usize) -> LabPatch {
    match index {
        1 => LabPatch {
            tune: 0.052333334,
            cutoff: 10536.552508449,
            resonance: 0.000043816,
            sweep: 0.000000000,
            ftau: 0.709448814,
            track: 0.000000000,
            decay: 0.476846499,
            sustain: 1.000000000,
            attack: 0.009000000,
            release: 0.010000000,
            shape: 0.041475523,
            ..LabPatch::default()
        },
        2 => LabPatch {
            tune: -0.136686587,
            cutoff: 426.611143321,
            resonance: 0.011124025,
            sweep: 6.420512328,
            ftau: 0.059908804,
            track: 0.607716961,
            decay: 0.182877898,
            sustain: 0.000000000,
            attack: 0.007000000,
            release: 0.016000000,
            shape: 0.039669303,
            ..LabPatch::default()
        },
        3 => LabPatch {
            tune: 0.003197115,
            cutoff: 2413.017998501,
            resonance: 0.000000000,
            sweep: 0.000000000,
            ftau: 0.561870752,
            track: 0.000000000,
            decay: 0.037808942,
            sustain: 0.786699497,
            attack: 0.001000000,
            release: 0.010000000,
            shape: 0.018836510,
            ..LabPatch::default()
        },
        4 => LabPatch {
            tune: -0.064021507,
            cutoff: 708.284434165,
            resonance: 0.366181817,
            sweep: 11.787039599,
            ftau: 0.020207467,
            track: 0.807552934,
            decay: 0.074043608,
            sustain: 0.000000000,
            attack: 0.001000000,
            release: 0.030000000,
            shape: 0.381954790,
            ..LabPatch::default()
        },

        // Separate transient fits keep the original calibrated patches available.
        5 => LabPatch {
            tune: -0.136686587,
            cutoff: 94.543040432,
            resonance: 0.084061230,
            sweep: 16.000000000,
            ftau: 0.123491977,
            track: 0.604833941,
            decay: 0.280068436,
            sustain: 0.000000000,
            attack: 0.020397885,
            release: 0.016000000,
            shape: 0.038044609,
            ..LabPatch::default()
        },
        6 => LabPatch {
            tune: -0.064021507,
            cutoff: 537.344468022,
            resonance: 0.900000000,
            sweep: 3.437925827,
            ftau: 0.033417046,
            track: 0.974086414,
            decay: 0.067706019,
            sustain: 0.000000000,
            attack: 0.001000000,
            release: 0.030000000,
            shape: 0.381248008,
            ..LabPatch::default()
        },
        // Locked against training notes only. Gate lengths belong to the player.
        7 => LabPatch {
            ladder: true,
            snap: 1.6545184885,
            snap_tau: 0.0464739220,
            tune: -0.1366865871,
            cutoff: 97.6088751545,
            resonance: 0.0680928460,
            sweep: 13.5517372201,
            ftau: 0.1444854650,
            track: 0.5306518377,
            decay: 0.2765488840,
            sustain: 0.0000000000,
            attack: 0.0200747734,
            release: 0.0160000000,
            shape: 0.0382344176,
            mix: 0.9811848107,
            drive: 0.1327583360,
            ..LabPatch::default()
        },
        8 => LabPatch {
            ladder: true,
            snap: 0.0000000000,
            snap_tau: 0.0200172333,
            tune: -0.0640215073,
            cutoff: 597.8962964755,
            resonance: 0.5690505801,
            sweep: 9.1538539666,
            ftau: 0.0221728699,
            track: 1.0000000000,
            decay: 0.0580649087,
            sustain: 0.0013583308861211162,
            attack: 0.0010000000,
            release: 0.0300000000,
            shape: 0.4147194270,
            mix: 1.0000000000,
            drive: 0.0000000000,
            ..LabPatch::default()
        },
        9 => LabPatch {
            ladder: true,
            tune: -8.6865870572e-03,
            cutoff: 1.0711101780e+02,
            resonance: 3.4209203979e-02,
            sweep: 1.2618669746e+01,
            ftau: 1.5154450937e-01,
            track: 4.7316405142e-01,
            decay: 2.5076143803e-01,
            sustain: 0.0000000000e+00,
            attack: 1.5461657139e-02,
            release: 1.6000000000e-02,
            shape: 3.8958752227e-02,
            mix: 1.0000000000e+00,
            drive: 1.1519966024e-01,
            snap: 1.3362534636e+00,
            snap_tau: 5.0000000000e-02,
            res_hit: 1.3487355241e-01,
            res_time: 3.7734908908e-02,
            ..LabPatch::default()
        },
        10 => LabPatch {
            bandpass: true,
            tune: -6.4021507303e-02,
            cutoff: 1.1640577862e+02,
            resonance: 2.0373735700e-01,
            sweep: 4.4497761756e+00,
            ftau: 2.3258647939e-02,
            track: 3.5493193178e-01,
            decay: 6.2002187600e-02,
            sustain: 4.9967078676e-04,
            attack: 1.0000000000e-03,
            release: 3.0000000000e-02,
            shape: 2.8964862470e-01,
            mix: 1.0000000000e+00,
            drive: 2.0702686827e-01,
            snap: 7.8366480907e-01,
            snap_tau: 6.4853347815e-03,
            res_hit: 1.0000000000e+00,
            res_time: 1.3780725221e-02,
            second_level: -2.0742594521e-01,
            second_interval: 2.4000000000e+01,
            second_shape: 2.7283938054e-01,
            second_mix: 3.1161764048e-01,
            ..LabPatch::default()
        },
        i if (ORIGINAL.len()..NAMES.len()).contains(&i) => bank::NEW[i - ORIGINAL.len()].2,
        _ => LabPatch {
            resistance: 163696.36,
            ..LabPatch::default()
        },
    }
}

pub(crate) const FACTORY_TOUCH: f32 = 0.85;

pub fn preset(index: usize) -> SynthParams {
    let patch = factory_patch(index);
    let mut p = SynthParams::init_clean();
    p.engine = SynthEngineKind::Lab440;
    p.gain = factory_gain(index);
    p.touch = FACTORY_TOUCH;
    p.lab = patch.normalized();
    p.preset_name = NAMES.get(index).unwrap_or(&NAMES[0]).to_string();
    p
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lab440_legacy_project_and_bjt_controls() {
        let mut old = SynthParams::default();
        for (id, v) in preset(5).all_param_pairs() {
            if !(LADDER..=LAST).contains(&id) {
                old.set_param(id, v);
            }
        }
        assert_eq!(old.lab, preset(5).lab);
        assert!(!LabPatch::from_params(&old).ladder);
        let a = LabPatch::from_params(&preset(7));
        let b = LabPatch::from_params(&preset(8));
        assert!(a.ladder && b.ladder && b.snap == 0.);
        assert!((a.snap - 1.6545185).abs() < 1e-5 && (a.snap_tau - 0.04647392).abs() < 1e-6);
        assert_eq!(a.filter_cap, 10.);
        assert_eq!(a.temperature, 25.);
    }
    #[test]
    fn lab440_presets_round_trip_through_control_stream() {
        for i in 0..NAMES.len() {
            let mut p = preset(i);
            p.set_param(OUTPUT_CONNECTED, 0.);
            let mut loaded = SynthParams::default();
            for (id, v) in p.all_param_pairs() {
                loaded.set_param(id, v);
            }
            assert_eq!(loaded.engine, p.engine);
            assert_eq!(loaded.lab, p.lab);
            let patch = LabPatch::from_params(&loaded);
            assert!(!patch.output_connected);
            assert!((patch.resistance - if i == 0 { 163696.36 } else { 163791. }).abs() < 0.1);
            assert!(patch.cutoff >= 30.);
        }
    }
}
