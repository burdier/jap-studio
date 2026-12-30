//! Program numbers are stable. Display order in the instrument is newest first.
use super::{LabPatch as Patch, Layer, ORIGINAL};

pub fn category(index: usize) -> &'static str {
    index
        .checked_sub(ORIGINAL.len())
        .and_then(|i| NEW.get(i))
        .map_or("Lab 440", |entry| entry.1)
}

// The Level knob is part of the preset, so a project or host state can
// override it normally. Balance the loudest 100 ms in each register and
// leave headroom for full-velocity triads. Never boost a tail in isolation.
pub(crate) fn factory_gain(index: usize) -> f32 {
    #[rustfmt::skip]
    const LEVEL: [f32; super::NAMES.len()] = [
        0.70, 0.70, 0.84, 0.80, 0.92, 0.84, 0.92, 0.74, 0.98, 0.78, // 00–09
        0.98, 0.98, 0.78, 0.88, 0.86, 0.94, 0.80, 0.81, 0.88, 0.70, // 10–19
        0.88, 0.83, 0.92, 0.84, 0.84, 0.91, 0.95, 0.95, 0.98, 0.94, // 20–29
        0.94, 0.82, 0.78, 0.94, 0.55, 0.80, 0.82, 0.94, 0.50, 0.72, // 30–39
        0.73, 0.72, 0.82, 0.81, 0.94, 0.70, 0.96, 0.74, 0.92, 0.78, // 40–49
    ];
    LEVEL.get(index).copied().unwrap_or(LEVEL[0])
}

/// Give the offline converter's flat defaults a playing response when the
/// local bank is auditioned. Project recall and host state never come here.
pub fn voice_adapted_preset(p: &mut super::SynthParams) {
    use super::*;
    // scripts/lab440-bank/patch.py writes these exact normalized constants.
    // Preserve existing velocity assignments, level and character edits.
    if p.engine != SynthEngineKind::Lab440
        || p.touch != 0.
        || p.gain != 0.76
        || [
            (CUSTOM_GRAPH, 1.),
            (RESISTANCE, 0.684818),
            (CAPACITANCE, 0.5),
            (RAIL, 0.5),
            (FILTER_CAP, 0.5),
            (TEMPERATURE, 0.4),
            (B_FILTER_CAP, 0.5),
            (B_TEMPERATURE, 0.4),
            (VINTAGE, 0.),
            (PUSH, 0.),
            (STRIKE, 0.),
        ]
        .into_iter()
        .any(|(id, x)| p.get_param(id) != x)
    {
        return;
    }
    let patch = LabPatch::from_params(p);
    if patch.graph.is_legacy()
        || patch
            .graph
            .iter()
            .any(|wire| wire.from == graph::Node::Velocity)
    {
        return;
    }
    p.touch = 0.48;
    p.gain = 0.88 + 0.07 * (1. - patch.sustain);
    if patch.graph.connected(graph::Input::Filter) || patch.graph.connected(graph::Input::FilterB) {
        p.set_param(STRIKE, 0.16);
    }
}

const fn osc(interval: f32, level: f32, shape: f32, mix: f32) -> Layer {
    Layer {
        interval,
        level,
        shape,
        mix,
    }
}
const OFF: Layer = Layer::OFF;
impl Patch {
    // Times in milliseconds. VCO 1 is the pitch reference for the stack.
    const fn voice(
        [shape, mix]: [f32; 2],
        [cutoff, resonance, sweep, ms, track]: [f32; 5],
        [attack, decay, sustain, release]: [f32; 4],
        drive: f32,
    ) -> Self {
        Self {
            ladder: true,
            shape,
            mix,
            cutoff,
            resonance,
            sweep,
            ftau: ms * 0.001,
            track,
            attack: attack * 0.001,
            decay: decay * 0.001,
            sustain,
            release: release * 0.001,
            drive,
            ..Self::INIT
        }
    }
    const fn stack(self, second: Layer, third: Layer, fourth: Layer) -> Self {
        Self {
            second_level: second.level,
            second_interval: second.interval,
            second_shape: second.shape,
            second_mix: second.mix,
            third,
            fourth,
            ..self
        }
    }
    const fn drop(self, semitones: f32, ms: f32) -> Self {
        Self {
            pitch_drop: semitones,
            drop_time: ms * 0.001,
            ..self
        }
    }
    const fn transient(self, octaves: f32, ms: f32, hit: f32) -> Self {
        Self {
            snap: octaves,
            snap_tau: ms * 0.001,
            res_hit: hit,
            ..self
        }
    }
    const fn character(self, values: [f32; 6]) -> Self {
        let [saw, vintage, push, strike, ensemble, speed] = values;
        Self {
            hq: true,
            saw,
            vintage,
            push,
            strike,
            ensemble,
            speed,
            ..self
        }
    }
    const fn band(self) -> Self {
        Self {
            ladder: false,
            bandpass: true,
            ..self
        }
    }
}

// Shape and probe mix | filter Hz, resonance, sweep, decay, tracking | ADSR | drive.
// Chord patches include their voicing. Play one key for a full stab.
#[rustfmt::skip]
pub(super) const NEW: [(&str,&str,Patch);39] = [
    ("Lab 440 · Studio 22 Knock", "Hip-Hop · Bass", KNOCK),
    ("Lab 440 · Taurus Bite", "Reggaeton · Bass", BITE),
    ("Lab 440 · Neón Pad", "Trap · Pad", Patch::voice([0.08,0.28],[1810.,0.18,0.9,680.,0.45],[160.,830.,0.62,520.],0.04)
        .stack(osc(12.,0.21,0.4,0.17),osc(-0.09,0.43,0.1,0.47),osc(0.08,0.38,-0.23,0.31)).character([0.51,0.59,0.18,0.42,0.68,0.26])),
    ("Lab 440 · Humo Pad", "Hip-Hop · Pad", Patch::voice([-0.4,0.32],[880.,0.28,1.5,540.,0.55],[80.,520.,0.53,310.],0.12)
        .stack(osc(7.,0.29,0.1,0.04),osc(-12.,0.27,0.,0.3),osc(0.05,0.32,0.22,0.2)).character([0.33,0.67,0.24,0.48,0.6,0.31])),
    ("Lab 440 · Cristal Keys", "Trap · Keys", Patch::voice([0.04,0.02],[1400.,0.1,2.,82.,0.7],[5.,480.,0.08,230.],0.02)
        .stack(osc(12.,0.4,0.,0.),osc(19.04,0.21,0.,0.1),osc(23.97,0.15,0.01,0.1)).character([0.12,0.25,0.32,0.56,0.43,0.2])),
    ("Lab 440 · Rhodes del Patio", "Hip-Hop · Keys", Patch::voice([0.08,0.05],[850.,0.15,1.5,53.,0.82],[9.,370.,0.23,125.],0.17)
        .stack(osc(12.,-0.24,0.38,0.12),osc(0.04,0.32,-0.3,0.08),OFF).character([0.19,0.46,0.53,0.61,0.47,0.32])),
    ("Lab 440 · Calle 9 m7", "Hip-Hop · Chord", Patch::voice([0.15,0.32],[680.,0.19,2.6,65.,0.6],[6.,235.,0.1,130.],0.11)
        .stack(osc(3.,0.73,0.2,0.2),osc(7.,0.67,-0.1,0.32),osc(10.,0.53,0.18,0.23)).character([0.36,0.27,0.45,0.38,0.28,0.3])),
    ("Lab 440 · Brisa maj7", "Reggaeton · Chord", Patch::voice([0.18,0.12],[1180.,0.12,2.4,60.,0.48],[4.,127.,0.04,70.],0.06)
        .stack(osc(4.,0.68,0.2,0.37),osc(7.,0.52,-0.1,0.24),osc(11.,0.48,0.,0.13)).character([0.33,0.29,0.23,0.52,0.37,0.28])),
    ("Lab 440 · Coro Brass", "Reggaeton · Brass", Patch::voice([0.38,0.8],[1600.,0.2,1.,175.,0.51],[20.,180.,0.56,71.],0.18)
        .stack(osc(12.,0.25,0.33,0.57),osc(-0.11,0.45,-0.18,0.9),osc(0.09,0.38,0.23,0.7)).character([0.56,0.53,0.45,0.39,0.45,0.46])),
    ("Lab 440 · Sótano Stab", "Trap · Brass", Patch::voice([-0.46,0.72],[670.,0.35,3.2,62.,0.64],[11.,110.,0.09,66.],0.29)
        .stack(osc(7.,0.51,-0.18,0.74),osc(-12.,0.39,0.23,0.96),OFF).drop(1.3,14.).character([0.39,0.39,0.5,0.44,0.19,0.32])),
    ("Lab 440 · Sombra Lead", "Trap · Lead", Patch::voice([-0.57,0.84],[1240.,0.4,1.8,165.,0.81],[12.,195.,0.58,105.],0.21)
        .stack(OFF,osc(-0.07,0.53,0.2,0.62),osc(0.09,0.44,-0.2,0.38)).character([0.58,0.43,0.36,0.45,0.44,0.36])),
    ("Lab 440 · Malecón Lead", "Reggaeton · Lead", Patch::voice([0.21,0.53],[1520.,0.22,1.8,155.,0.61],[8.,148.,0.5,97.],0.09)
        .stack(osc(12.,0.17,0.45,0.16),osc(0.06,0.37,0.33,0.72),OFF).character([0.65,0.35,0.31,0.53,0.35,0.41])),
    ("Lab 440 · Silbido", "Hip-Hop · Lead", Patch::voice([0.02,0.03],[130.81,0.59,0.25,140.,0.98],[25.,250.,0.77,85.],0.03).band().character([0.09,0.29,0.11,0.21,0.4,0.21])),
    ("Lab 440 · Sirena", "Reggaeton · Lead", Patch::voice([0.59,0.67],[1700.,0.31,1.1,190.,0.45],[4.,280.,0.6,103.],0.22)
        .stack(osc(12.,-0.36,0.06,0.84),osc(0.12,0.28,0.27,0.6),OFF).drop(5.,85.).character([0.36,0.39,0.27,0.3,0.38,0.45])),
    ("Lab 440 · Hielo Bell", "Trap · Bell", Patch::voice([0.1,0.04],[2300.,0.12,1.7,65.,0.71],[2.,360.,0.,320.],0.04)
        .stack(osc(12.,0.35,0.12,0.02),osc(16.32,0.26,0.,0.04),osc(23.92,0.16,0.12,0.05)).character([0.06,0.18,0.09,0.41,0.38,0.27])),
    ("Lab 440 · Campana Negra", "Trap · Bell", Patch::voice([-0.14,0.07],[1220.,0.23,3.,36.,0.7],[3.,310.,0.01,210.],0.12)
        .stack(osc(7.,-0.29,0.07,0.1),osc(18.67,0.32,0.18,0.09),OFF).transient(1.2,11.,0.1).character([0.18,0.31,0.29,0.41,0.24,0.33])),
    ("Lab 440 · Marimba RD", "Reggaeton · Pluck", Patch::voice([0.,0.06],[1040.,0.12,4.4,52.,0.88],[2.,104.,0.01,60.],0.06)
        .stack(osc(24.,0.37,0.02,0.26),OFF,OFF).drop(2.,7.).character([0.14,0.19,0.36,0.51,0.19,0.36])),
    ("Lab 440 · Isla Pluck", "Reggaeton · Pluck", Patch::voice([0.39,0.58],[1760.,0.34,3.5,113.,0.6],[3.,132.,0.07,60.],0.11)
        .stack(osc(12.,0.3,0.03,0.83),osc(-0.07,0.42,-0.4,0.4),OFF).transient(0.7,18.,0.22).character([0.55,0.26,0.31,0.54,0.24,0.32])),
    ("Lab 440 · Bambú Pluck", "Hip-Hop · Pluck", Patch::voice([-0.37,0.3],[118.,0.68,1.6,84.,0.73],[5.,190.,0.06,89.],0.09)
        .stack(osc(19.,0.19,0.28,0.16),OFF,OFF).band().character([0.25,0.34,0.33,0.39,0.34,0.31])),
    ("Lab 440 · Gota Pluck", "Trap · Pluck", Patch::voice([0.28,0.67],[315.,0.43,5.,61.,0.72],[1.,123.,0.,82.],0.14)
        .stack(osc(12.,-0.22,0.,0.38),OFF,OFF).drop(7.,13.).transient(0.6,10.,0.33).character([0.26,0.18,0.32,0.47,0.16,0.34])),
    ("Lab 440 · Dembow Corto", "Reggaeton · Bass", Patch::voice([0.13,0.87],[206.,0.23,4.1,37.,0.65],[2.,99.,0.06,31.],0.36)
        .stack(osc(12.,-0.26,0.18,0.55),OFF,OFF).drop(8.,11.).character([0.28,0.06,0.49,0.27,0.0,0.0])),
    ("Lab 440 · Bajo de Calle", "Reggaeton · Bass", Patch::voice([-0.27,0.73],[314.,0.15,1.9,82.,0.73],[5.,235.,0.49,58.],0.18)
        .stack(osc(12.,0.33,0.37,0.76),osc(-12.,0.27,-0.16,0.32),OFF).character([0.43,0.11,0.46,0.3,0.0,0.0])),
    ("Lab 440 · Vinilo Sub", "Hip-Hop · Bass", Patch::voice([0.08,0.19],[173.,0.05,0.68,110.,0.89],[14.,410.,0.54,94.],0.13).character([0.02,0.09,0.27,0.2,0.0,0.0])),
    ("Lab 440 · Reese Sur", "Trap · Bass", Patch::voice([0.19,0.85],[980.,0.2,1.4,395.,0.42],[9.,330.,0.73,113.],0.35)
        .stack(osc(12.,0.22,0.36,0.36),osc(-0.15,0.48,-0.34,0.92),osc(0.14,0.51,0.26,0.82)).character([0.65,0.28,0.38,0.29,0.28,0.22])),
    ("Lab 440 · 808 Ceniza", "Hip-Hop · Bass", Patch::voice([0.14,0.27],[208.,0.05,1.4,70.,0.86],[6.,530.,0.17,150.],0.19).drop(5.,22.).character([0.15,0.03,0.49,0.17,0.0,0.0])),
    ("Lab 440 · 808 Perreo", "Reggaeton · Bass", Patch::voice([0.02,0.38],[245.,0.13,2.6,45.,0.72],[2.,162.,0.08,42.],0.26)
        .stack(osc(12.,0.19,0.2,0.34),OFF,OFF).drop(14.,12.).character([0.19,0.04,0.45,0.23,0.0,0.0])),
    ("Lab 440 · 808 Largo", "Trap · Bass", Patch::voice([0.02,0.09],[214.,0.03,0.84,81.,0.92],[3.,1150.,0.4,340.],0.08).drop(9.,31.).character([0.04,0.03,0.29,0.16,0.0,0.0])),
    ("Lab 440 · 808 Asfalto", "Trap · Bass", Patch::voice([-0.18,0.75],[478.,0.08,2.,60.,0.54],[2.,610.,0.27,90.],0.69)
        .stack(osc(12.,-0.31,0.12,0.56),osc(19.,0.17,0.14,0.29),OFF).drop(19.,19.).character([0.27,0.04,0.54,0.23,0.0,0.0])),
    ("Lab 440 · 808 Seco", "Trap · Bass", Patch::voice([0.06,0.4],[278.,0.06,1.2,49.,0.66],[1.,215.,0.02,40.],0.37).drop(22.,9.).character([0.14,0.02,0.41,0.15,0.0,0.0])),
    ("Lab 440 · 808 Quisqueya", "Trap · Bass", Patch::voice([0.02,0.15],[290.,0.08,1.7,75.,0.82],[2.,770.,0.26,155.],0.22)
        .stack(osc(12.,0.23,0.1,0.21),OFF,OFF).drop(16.,17.).character([0.09,0.04,0.36,0.19,0.0,0.0])),
    ("Lab 440 · Óxido 808", "Trap · Bass", Patch::voice([0.05,0.08],[179.,0.06,3.5,49.,0.79],[1.,1020.,0.29,170.],0.29)
        .stack(osc(12.,0.31,0.32,0.19),OFF,OFF).drop(18.,14.).transient(0.74,8.,0.09).character([0.18,0.05,0.63,0.32,0.,0.])),
    ("Lab 440 · Santo Dub", "Reggaeton · Bass", Patch::voice([-0.14,0.34],[279.,0.12,4.4,46.,0.80],[3.,168.,0.21,65.],0.21)
        .stack(osc(12.,-0.32,0.36,0.35),osc(-12.,0.28,0.,0.02),OFF).drop(3.,9.).character([0.41,0.09,0.47,0.36,0.,0.])),
    ("Lab 440 · Miel", "Hip-Hop · Keys", Patch::voice([0.08,0.02],[790.,0.09,4.5,94.,0.75],[5.,625.,0.16,285.],0.09)
        .stack(osc(12.,0.27,0.18,0.17),osc(19.04,-0.11,0.,0.),osc(-0.045,0.25,-0.09,0.14)).character([0.17,0.52,0.43,0.68,0.44,0.28])),
    ("Lab 440 · Cobre", "Reggaeton · Pluck", Patch::voice([0.4,0.53],[1120.,0.31,4.9,105.,0.77],[2.,184.,0.06,128.],0.14)
        .stack(osc(12.,0.29,-0.11,0.42),osc(0.059,0.34,0.32,0.27),OFF).transient(0.68,14.,0.2).character([0.67,0.37,0.32,0.65,0.38,0.35])),
    ("Lab 440 · Eclipse", "Trap · Lead", Patch::voice([-0.29,0.65],[1090.,0.22,2.2,220.,0.63],[13.,320.,0.58,152.],0.15)
        .stack(osc(12.,0.16,0.32,0.11),osc(-0.092,0.56,0.26,0.61),osc(0.08,0.43,-0.23,0.13)).character([0.74,0.46,0.36,0.52,0.47,0.39])),
    ("Lab 440 · Dunas", "Hip-Hop · Pad", Patch::voice([0.03,0.37],[1120.,0.26,0.97,1320.,0.48],[284.,1230.,0.71,740.],0.03)
        .stack(osc(12.,0.17,-0.12,0.18),osc(-0.057,0.48,-0.44,0.47),OFF).character([0.65,0.72,0.23,0.62,0.81,0.22])),
    ("Lab 440 · Bajo Tinta", "Trap · Bass", Patch::voice([0.18,0.13],[388.,0.19,2.83,159.,0.76],[6.,420.,0.65,122.],0.21)
        .stack(osc(12.,0.23,-0.14,0.32),osc(0.083,0.34,0.2,0.15),OFF).character([0.56,0.16,0.51,0.44,0.22,0.27])),
    ("Lab 440 · Medianoche", "Trap · Keys", Patch::voice([-0.15,0.33],[970.,0.16,3.74,172.,0.62],[11.,545.,0.39,320.],0.09)
        .stack(osc(12.,0.15,0.28,0.16),osc(-0.073,0.39,0.21,0.14),OFF).transient(0.43,19.,0.08).character([0.58,0.51,0.29,0.58,0.59,0.29])),
    ("Lab 440 · 808 Brisa", "Trap · Bass", Patch {
        variation: super::variation::Variation {
            // No pitch or phase scatter. Each strike has a different low-pass response.
            values: [0., 0., 0., 0.55, 0.72, 0., 0.],
            mode: 1.,
        },
        ..Patch::voice([0.04,0.28],[233.,0.14,1.55,76.,0.68],[2.,980.,0.36,220.],0.21)
            .drop(10.,23.).character([0.18,0.,0.36,0.21,0.,0.])
    }),
];
const KNOCK: Patch = Patch {
    bandpass: true,
    snap: 7.8366480907e-01,
    snap_tau: 6.4853347815e-03,
    res_hit: 1.0000000000e+00,
    res_time: 1.3780725221e-02,
    second_level: -2.0742594521e-01,
    second_interval: 2.4000000000e+01,
    second_shape: 2.7283938054e-01,
    second_mix: 3.1161764048e-01,
    tune: 1.1097849270e-01,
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
    ..Patch::INIT
};
const BITE: Patch = Patch {
    ladder: true,
    snap: 1.5237158238e+00,
    snap_tau: 5.0000000000e-02,
    res_hit: 1.2837518053e-01,
    res_time: 3.3440872808e-02,
    tune: -8.6865870572e-03,
    cutoff: 1.0262405272e+02,
    resonance: 4.0098134272e-02,
    sweep: 1.2740506484e+01,
    ftau: 1.4948181067e-01,
    track: 5.0377367930e-01,
    decay: 2.6154729730e-01,
    sustain: 0.0000000000e+00,
    attack: 1.5317025763e-02,
    release: 1.6000000000e-02,
    shape: 3.8958752227e-02,
    mix: 1.0000000000e+00,
    drive: 1.1519966024e-01,
    ..Patch::INIT
};
