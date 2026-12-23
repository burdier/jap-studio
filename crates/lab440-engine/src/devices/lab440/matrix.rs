//! Additive performance patches. Every audition starts at the same dry state.
//! Audio routing, oscillator settings and the original amp envelope belong to the player.
use super::{
    graph::{Graph, Input, Node},
    *,
};
use Input::{Cutoff, Gain, Pitch1, Pitch2, Rate, Resonance};
use Node::{Lfo, ModEnv, Pressure, Slide, Velocity, Wheel};

pub const GROUPS: [&str; 6] = ["808", "Motion", "Haze", "Keys", "Touch", "Wild"];
pub struct Color {
    pub name: &'static str,
    pub hint: &'static str,
    pub routes: &'static [(Node, Input, f32)],
    // LFO frequency and shape, modulation ADSR (milliseconds), pitch fall, stack.
    lfo: (f32, f32),
    env: [f32; 4],
    drop: (f32, f32),
    stack: (usize, f32, f32),
}
const fn color(
    name: &'static str,
    hint: &'static str,
    routes: &'static [(Node, Input, f32)],
) -> Color {
    Color {
        name,
        hint,
        routes,
        lfo: (0., 0.),
        env: [0.; 4],
        drop: (0., 0.),
        stack: (0, 0., 0.),
    }
}
impl Color {
    const fn lfo(mut self, hz: f32, pulse: f32) -> Self {
        self.lfo = (hz, pulse);
        self
    }
    const fn env(mut self, a: f32, d: f32, s: f32, r: f32) -> Self {
        self.env = [a, d, s, r];
        self
    }
    const fn drop(mut self, semi: f32, ms: f32) -> Self {
        self.drop = (semi, ms);
        self
    }
    const fn wide(mut self, n: usize, cents: f32, width: f32) -> Self {
        self.stack = (n, cents, width);
        self
    }
}
#[rustfmt::skip]
pub const COLORS:[Color;36]=[
    color("Low Punch","Fast pitch fall, tight filter punch",&[(ModEnv,Cutoff,0.32),(Velocity,Resonance,0.08)]).env(1.,48.,0.,60.).drop(13.,12.),
    color("Long Slide","Deep falling attack with a softer tail",&[(ModEnv,Cutoff,-0.21),(ModEnv,Pitch1,0.14)]).env(3.,160.,0.,90.).drop(9.,78.),
    color("Dry Knock","Short, hollow impact",&[(ModEnv,Resonance,0.47),(ModEnv,Cutoff,0.25)]).env(2.,38.,0.,60.).drop(18.,9.),
    color("Rubber","Pitch snaps back as the filter opens",&[(ModEnv,Pitch1,-0.4),(ModEnv,Cutoff,0.46)]).env(18.,95.,0.,110.).drop(6.,19.),
    color("Low Tide","Slow movement around a steady sub",&[(Lfo,Cutoff,0.19),(Velocity,Resonance,0.14)]).lfo(0.75,0.12),
    color("Dirty South","Weight on the attack, pressure for bite",&[(ModEnv,Pitch1,0.31),(Pressure,Cutoff,0.51),(Velocity,Cutoff,0.13)]).env(2.,71.,0.,40.).drop(22.,16.),
    color("Tresillo","Pulsed filter with a soft edge",&[(Lfo,Cutoff,0.38),(Lfo,Resonance,0.13)]).lfo(4.5,0.73),
    color("Dembow","Short gated bounce with filter lift",&[(Lfo,Gain,-0.3),(Lfo,Cutoff,0.24)]).lfo(3.2,0.84),
    color("Undertow","Tremolo with a slow pitch bend",&[(Lfo,Gain,0.21),(Lfo,Pitch1,-0.1)]).lfo(2.4,0.13),
    color("Half Time","A slow square-wave chop",&[(Lfo,Gain,-0.57),(Wheel,Rate,0.5)]).lfo(1.25,0.97),
    color("Ratchet","Fast flutter that slows as the note fades",&[(ModEnv,Rate,0.6),(Lfo,Cutoff,0.21),(Lfo,Gain,0.2)]).env(1.,220.,0.,90.).lfo(3.3,0.61),
    color("Lift Off","Rising speed and moving resonance",&[(ModEnv,Rate,0.45),(Lfo,Resonance,0.25),(Lfo,Pitch1,0.13)]).env(540.,300.,0.7,200.).lfo(2.,0.22),
    color("Night Drive","Three detuned voices with slow drift",&[(Lfo,Pitch1,0.031),(Lfo,Cutoff,0.11)]).lfo(0.28,0.).wide(3,11.,0.85),
    color("Double Vision","A wide pair with opposing pitch motion",&[(Lfo,Pitch1,0.042),(Lfo,Pitch2,-0.056)]).lfo(0.56,0.).wide(2,7.,0.74),
    color("Orbit","Wide four-voice sweep",&[(Lfo,Cutoff,0.35),(ModEnv,Resonance,0.15)]).env(190.,520.,0.11,410.).lfo(0.41,0.12).wide(4,17.,0.98),
    color("Cassette","Lazy tape wobble and a darker top",&[(Lfo,Pitch1,0.07),(Velocity,Cutoff,-0.22)]).lfo(1.15,0.08).wide(2,4.,0.43),
    color("Violet","Slow bloom and gentle detuning",&[(ModEnv,Cutoff,0.55),(Lfo,Pitch1,-0.026)]).env(440.,720.,0.3,600.).lfo(0.8,0.).wide(3,6.,0.94),
    color("Cold Air","Wide pulse with soft tremolo",&[(Lfo,Gain,0.12),(ModEnv,Cutoff,-0.23)]).env(8.,370.,0.,170.).lfo(5.4,0.03).wide(4,9.,0.83),
    color("Glass","Bright transient with a resonant edge",&[(ModEnv,Cutoff,0.6),(ModEnv,Resonance,0.37)]).env(3.,95.,0.02,80.),
    color("Felt","Soften the hammer and open on velocity",&[(ModEnv,Cutoff,-0.45),(Velocity,Cutoff,0.22)]).env(1.,140.,0.32,120.),
    color("Bamboo","A pitched mallet with a quick decay",&[(ModEnv,Pitch1,0.52),(ModEnv,Cutoff,0.32)]).env(1.,27.,0.,40.),
    color("Palm Mute","Close down the tail after the pluck",&[(ModEnv,Cutoff,-0.51),(Velocity,Resonance,0.09)]).env(58.,360.,0.65,80.),
    color("Spark","Short vibrato and a bright accent",&[(Lfo,Pitch1,0.061),(Velocity,Cutoff,0.31)]).lfo(6.8,0.).wide(2,5.,0.58),
    color("Rebound","A second filter accent after the attack",&[(ModEnv,Resonance,0.39),(ModEnv,Cutoff,0.37)]).env(90.,125.,0.,90.),
    color("Breath","Pressure opens the filter, slide adds bite",&[(Pressure,Cutoff,0.55),(Slide,Resonance,0.36),(Velocity,Cutoff,-0.13)]),
    color("Fingertips","Brighten hard hits and bend with slide",&[(Velocity,Cutoff,0.43),(Slide,Pitch1,0.45),(Pressure,Resonance,0.2)]),
    color("Swell","Ease into the note, press for vibrato speed",&[(Pressure,Rate,0.47),(Lfo,Pitch1,0.065),(ModEnv,Cutoff,0.26)]).env(220.,510.,0.5,210.).lfo(2.2,0.),
    color("Afterglow","Pressure warms the tail, wheel lifts the peak",&[(Pressure,Cutoff,-0.41),(Wheel,Resonance,0.48),(Velocity,Resonance,0.11)]).wide(2,6.,0.6),
    color("Contour","Slide controls speed, pressure pushes pitch",&[(Slide,Rate,0.42),(Pressure,Pitch1,0.38),(Lfo,Cutoff,0.25)]).lfo(2.6,0.07),
    color("Touch Gate","Soft strikes pulse, pressure fills the gaps",&[(Lfo,Gain,0.46),(Pressure,Gain,0.37),(Velocity,Rate,0.36)]).lfo(2.,0.87),
    color("Broken Radio","Thermal noise bends oscillator pitch",&[(Node::Noise,Pitch1,0.72),(Lfo,Cutoff,0.31)]).lfo(7.2,0.54),
    color("Sidebands","Oscillator one drives filter cutoff at audio rate",&[(Node::Vco1,Cutoff,0.71),(ModEnv,Resonance,0.28)]).env(3.,270.,0.12,60.),
    color("Ghost","Dark, hollow movement behind the note",&[(Lfo,Cutoff,-0.61),(Lfo,Resonance,0.45)]).lfo(0.66,0.41).wide(3,18.,0.91),
    color("Laser","Hard downward chirp and narrow peak",&[(ModEnv,Pitch1,0.93),(ModEnv,Resonance,0.62)]).env(1.,71.,0.,90.).drop(31.,36.),
    color("Scatter","Noisy resonance and unstable LFO rate",&[(Node::Noise,Rate,0.9),(Lfo,Pitch1,0.22),(Node::Noise,Resonance,0.62)]).lfo(11.7,0.35),
    color("Alarm","Stepped pitch motion with growing speed",&[(Lfo,Pitch1,0.73),(ModEnv,Rate,0.37),(Lfo,Cutoff,0.31)]).lfo(2.15,0.96).env(340.,320.,0.67,160.),
];

pub fn store_graph(lab: &mut [f32; COUNT], graph: Graph) {
    if graph.is_legacy() {
        lab[offset(FILTER_CONNECTED)] = f32::from(graph.connected(Input::Filter));
        lab[offset(ENVELOPE_CONNECTED)] = f32::from(graph.connected(Input::Cutoff));
        lab[offset(OUTPUT_CONNECTED)] = f32::from(graph.connected(Input::Out));
        lab[offset(WIRE_BASE)..=offset(CUSTOM_GRAPH)].fill(0.);
    } else {
        lab[offset(WIRE_BASE)..offset(CUSTOM_GRAPH)].copy_from_slice(&graph.encoded());
        lab[offset(CUSTOM_GRAPH)] = 1.;
    }
}

impl Color {
    pub fn apply(&self, base: &SynthParams, depth: f32) -> Result<[f32; COUNT], &'static str> {
        let depth = depth.clamp(0., 1.);
        if depth == 0. {
            return Ok(base.lab);
        }
        let mut g = LabPatch::from_params(base).graph;
        let mut result = base.lab;
        for &(src, dest, amt) in self.routes {
            let previous = g.amount(src, dest);
            g.connect(src, dest, previous + (amt - previous) * depth)?;
        }
        let mut set = |id, target: f32| {
            let val = &mut result[offset(id)];
            *val += depth * (target - *val);
        };
        let (hz, shape) = self.lfo;
        if hz > 0. {
            set(LFO_RATE, encode(hz, 0.05, 40.));
            set(LFO_SHAPE, shape)
        }
        let [a, d, s, r] = self.env;
        if a > 0. {
            set(MOD_ATTACK, encode(a / 1000., 0.001, 2.));
            set(MOD_DECAY, encode(d / 1000., 0.01, 4.));
            set(MOD_SUSTAIN, s);
            set(MOD_RELEASE, encode(r / 1000., 0.01, 4.));
        }
        let (pitch, ms) = self.drop;
        if pitch > 0. {
            set(PITCH_DROP, pitch / 36.);
            set(DROP_TIME, encode(ms / 1000., 0.005, 0.25))
        }
        let (n, cents, width) = self.stack;
        if n > 0 {
            set(UNISON, (n - 1) as f32 / 3.);
            set(DETUNE, cents / 50.);
            set(SPREAD, width)
        }
        store_graph(&mut result, g);
        Ok(result)
    }
}
