//! One bounded evaluation of a validated patch per audio frame. The domain
//! sorts the graph once, independently of the current oscillator voltages.
mod stack;
use super::{Expression, LabPatch, LabVoice};
use crate::devices::lab440::graph::{Graph, Input, Node};

pub(super) fn bounded(y: f32) -> f32 {
    if y.is_finite() { y.clamp(-4., 4.) } else { 0. }
}

const fn bit(node: Node) -> u32 {
    1 << node as usize
}

#[derive(Clone, Copy, Default)]
pub(super) struct Plan {
    pub(super) signature: u64,
    pub(super) legacy: bool,
    pub(super) audible: bool,
    active: u32,
    safety_gate: bool,
    mod_gate: bool,
    sweep: [f32; 2],
    pub(super) parallel: u32,
    align_at: Option<Node>,
    paired_vcos: bool,
}

impl Plan {
    pub(super) fn uses_b(&self) -> bool {
        self.active & bit(Node::FilterB) != 0
    }
    pub(super) fn uses_lfo(&self) -> bool {
        self.active & bit(Node::Lfo) != 0
    }
    pub(super) fn new(g: &Graph) -> Self {
        let mut plan = Self {
            signature: g.signature(),
            legacy: g.is_legacy(),
            ..Self::default()
        };
        if g.is_legacy() {
            return plan;
        }
        plan.audible = g.audible();
        if !plan.audible {
            return plan;
        }
        let mut active = bit(Node::Out);
        let mut bypass = active;
        let mut inputs = [0u32; Node::ALL.len()];
        let mut audio = [0u32; Node::ALL.len()];
        let mut gains = 0;
        for w in g.iter() {
            let to = w.to.node() as usize;
            inputs[to] |= bit(w.from);
            if !w.to.is_cv() {
                audio[to] |= bit(w.from);
            }
            if w.to == Input::Gain {
                gains |= bit(w.from);
            }
        }
        for &node in g.order.iter().rev() {
            if active & bit(node) != 0 {
                active |= inputs[node as usize];
            }
            if node != Node::Vca && bypass & bit(node) != 0 {
                bypass |= audio[node as usize];
            }
        }
        // A direct connection to OUT is legal. Only add a release gate if
        // there's a dry path around the VCA or its CV can remain open at note-off.
        let sources = bit(Node::Vco1)
            | bit(Node::Vco2)
            | bit(Node::Vco3)
            | bit(Node::Vco4)
            | bit(Node::Noise);
        plan.safety_gate = bypass & sources != 0
            || gains == 0
            || gains & !(bit(Node::Env) | bit(Node::ModEnv) | bit(Node::Pulse)) != 0;
        plan.mod_gate = gains & bit(Node::ModEnv) != 0;
        plan.active = active;
        // Adjacency in topological order guarantees both pitch inputs
        // are ready, except when the first oscillator modulates the second.
        plan.paired_vcos = g.order.windows(2).any(|w| w == [Node::Vco1, Node::Vco2])
            && active & bit(Node::Vco2) != 0
            && active & bit(Node::Vco1) != 0
            && !g
                .iter()
                .any(|w| w.from == Node::Vco1 && w.to == Input::Pitch2);
        plan.sweep = [Input::Cutoff, Input::CutoffB].map(|input| g.amount(Node::FilterEnv, input));
        // Converted banks can split a VCO before the filters and return
        // both to MIX. Recognize a shared audio source, excluding serial
        // taps and CV cables. Advance the compensator once per frame even
        // when the same parallel pair feeds several summing jacks.
        let a = audio[Node::Filter as usize];
        let b = audio[Node::FilterB as usize];
        let filters = bit(Node::Filter) | bit(Node::FilterB);
        if a & b != 0 && (a | b) & filters == 0 {
            for node in g.order {
                if matches!(node, Node::Mix | Node::Drive | Node::Vca | Node::Out)
                    && active & bit(node) != 0
                    && audio[node as usize] & filters == filters
                {
                    plan.align_at.get_or_insert(node);
                    plan.parallel |= bit(node);
                }
            }
        }
        plan
    }
}

type Values = [f32; Node::ALL.len()];

#[derive(Clone, Copy)]
struct Signal {
    bend: f32,
    e: Expression,
    cutoff: f32,
    t: f64,
}

#[inline]
fn filter_inputs(
    g: &Graph,
    values: &Values,
    second: bool,
    cutoff: f32,
    depth: f32,
) -> (f64, f32, f64) {
    let input = g.filter_input(second);
    let (cut, res) = if second {
        (Input::CutoffB, Input::ResonanceB)
    } else {
        (Input::Cutoff, Input::Resonance)
    };
    // Each filter already applies its own calibrated sweep.
    let extra = g.sum(cut, values) - values[Node::FilterEnv as usize] * depth;
    let cv = cutoff * (extra.clamp(-1., 1.) * 4.).exp2();
    (
        f64::from(g.sum(input, values)),
        cv,
        f64::from(g.sum(res, values)),
    )
}

impl LabVoice {
    pub(super) fn route(
        &mut self,
        p: &LabPatch,
        bend: f32,
        e: Expression,
        cutoff: f32,
        t: f64,
    ) -> f64 {
        let g = &p.graph;
        if !self.routing.audible {
            self.done = self.released;
            return 0.;
        }
        let mut values = [0_f32; Node::ALL.len()];
        for &node in &g.order {
            if self.routing.active & bit(node) == 0 {
                continue;
            }
            self.route_node(p, node, &mut values, Signal { bend, e, cutoff, t });
        }
        self.route_tail(p, &values)
    }

    #[inline]
    fn route_node(
        &mut self,
        p: &LabPatch,
        node: Node,
        values: &mut Values,
        Signal { bend, e, cutoff, t }: Signal,
    ) {
        let g = &p.graph;
        let sum = |jack| g.sum(jack, values);
        // All VCA jacks share this pair. Advance its delay once.
        if self.routing.align_at == Some(node) {
            self.align.returns = self.align.process(
                p,
                values[Node::Filter as usize],
                values[Node::FilterB as usize],
            );
        }
        let audio_sum = |input| {
            if self.routing.parallel & bit(node) == 0 {
                return sum(input);
            }
            let mut aligned = *values;
            let a = Node::Filter as usize;
            let b = Node::FilterB as usize;
            [aligned[a], aligned[b]] = self.align.returns;
            g.sum(input, &aligned)
        };
        let y = match node {
            Node::Vco1 if self.routing.paired_vcos => {
                let fm = [Input::Pitch1, Input::Pitch2]
                    .map(|jack| p.fm_depth * sum(jack).clamp(-1., 1.));
                let [x, y] = self.vco_pair(p, bend, fm);
                let y = y as f32;
                values[Node::Vco2 as usize] = bounded(y);
                x as f32
            }
            Node::Vco2 if self.routing.paired_vcos => return,
            Node::Vco1 | Node::Vco2 | Node::Vco3 | Node::Vco4 => {
                let i = node as usize - Node::Vco1 as usize;
                let jack = [Input::Pitch1, Input::Pitch2, Input::Pitch3, Input::Pitch4][i];
                self.vco(i, p, bend, p.fm_depth * sum(jack).clamp(-1., 1.)) as f32
            }
            Node::Noise => self.modules.noise(p),
            Node::Lfo => self.modules.lfo(p, sum(Input::Rate)),
            Node::Env => self.env as f32,
            Node::ModEnv => self.modules.mod_env(p, self.released),
            Node::Pulse => {
                let duration = f64::from(self.pulse_duration);
                if self.released || t >= duration {
                    0.
                } else {
                    // Keep a flat top and smooth the last 1.5 ms inside the pulse.
                    let x = ((duration - t) / duration.min(0.0015)).min(1.) as f32;
                    x * x * (3. - 2. * x)
                }
            }
            Node::FilterEnv => (-t / p.ftau.max(0.01) as f64).exp() as f32,
            Node::Pressure => e.pressure,
            Node::Slide => e.slide,
            Node::Velocity => e.velocity,
            Node::Wheel => e.wheel,
            Node::Mix => self.color.mix(f64::from(audio_sum(Input::Mix)), p) as f32,
            Node::Filter | Node::FilterB => {
                let second = node == Node::FilterB;
                let depth = self.routing.sweep[second as usize];
                let (x, cv, res) = filter_inputs(g, values, second, cutoff, depth);
                let filter = if second {
                    &mut self.vcf_b
                } else {
                    &mut self.vcf_a
                };
                filter.vcf(p, x, t, cv, f64::from(depth), res) as f32
            }
            Node::Drive => self
                .modules
                .drive(p, audio_sum(Input::Drive), sum(Input::DriveCv)),
            Node::Ring => self.modules.ring(p, sum(Input::RingA), sum(Input::RingB)),
            Node::Vca => {
                let gain = if g.connected(Input::Gain) {
                    sum(Input::Gain).clamp(0., 1.)
                } else {
                    1.
                };
                gain * self.sends.mix(audio_sum)
            }
            Node::Out => audio_sum(Input::Out),
        };
        values[node as usize] = bounded(y);
    }

    #[inline]
    fn route_tail(&mut self, p: &LabPatch, values: &Values) -> f64 {
        let mut y = f64::from(values[Node::Out as usize]);
        if self.routing.safety_gate {
            let gate = self.modules.gate(self.released, p.release);
            self.done = gate < 1e-5;
            y *= gate;
        } else if self.released {
            let mod_done = !self.routing.mod_gate || values[Node::ModEnv as usize] < 1e-5;
            self.done = mod_done && self.env < 1e-5 && self.level < 1e-5;
        }
        y
    }
}

// Delay only a direct parallel return, not other consumers of its output.
#[derive(Clone, Copy, Default)]
pub(super) struct Alignment {
    unity: super::halfband::Unity,
    delayed: Option<Node>,
    returns: [f32; 2],
}
impl Alignment {
    pub(super) fn process(&mut self, p: &LabPatch, mut a: f32, mut b: f32) -> [f32; 2] {
        let delayed = match (p.hq, p.filter_b.hq) {
            (true, false) => Some(Node::FilterB),
            (false, true) => Some(Node::Filter),
            _ => None,
        };
        if self.delayed != delayed {
            self.unity = Default::default();
            self.delayed = delayed;
        }
        if let Some(node) = delayed {
            let sample = if node == Node::Filter { &mut a } else { &mut b };
            *sample = self.unity.tick(*sample);
        }
        [a, b]
    }
}

#[cfg(test)]
mod tests;
