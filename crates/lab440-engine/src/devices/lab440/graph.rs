//! Fixed-size patch matrix. A route uses one exactly representable control value.
//! Empty custom patches are distinct from projects made before the patch bay.
mod filters;
pub use filters::FilterRouting;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Node {
    Vco1,
    Vco2,
    Vco3,
    Vco4,
    Noise,
    Lfo,
    Env,
    ModEnv,
    Pressure,
    Slide,
    Velocity,
    Wheel,
    Mix,
    Filter,
    Drive,
    Ring,
    Vca,
    Out,
    FilterEnv,
    FilterB,
    Pulse,
}
impl Node {
    pub const ALL: [Self; 21] = {
        use Node::*;
        [
            Vco1, Vco2, Vco3, Vco4, Noise, Lfo, Env, ModEnv, Pressure, Slide, Velocity, Wheel, Mix,
            Filter, Drive, Ring, Vca, Out, FilterEnv, FilterB, Pulse,
        ]
    };
    pub fn label(self) -> &'static str {
        [
            "VCO 1",
            "VCO 2",
            "VCO 3",
            "VCO 4",
            "Noise",
            "LFO",
            "ENV",
            "Mod ENV",
            "Pressure",
            "Slide",
            "Velocity",
            "Wheel",
            "Mixer",
            "VCF A",
            "Drive",
            "Ring",
            "VCA",
            "OUT",
            "Filter ENV",
            "VCF B",
            "Pulse",
        ][self as usize]
    }
    pub fn is_cv(self) -> bool {
        matches!(
            self,
            Self::Lfo
                | Self::Env
                | Self::ModEnv
                | Self::Pressure
                | Self::Slide
                | Self::Velocity
                | Self::Wheel
                | Self::FilterEnv
                | Self::Pulse
        )
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Input {
    Pitch1,
    Pitch2,
    Pitch3,
    Pitch4,
    Mix,
    Filter,
    Cutoff,
    Resonance,
    Drive,
    DriveCv,
    RingA,
    RingB,
    Vca,
    Gain,
    Out,
    Rate,
    FilterB,
    CutoffB,
    ResonanceB,
    FilterLP12,
    FilterBLP12,
    FilterHP12,
    FilterBHP12,
    Body,
    Presence,
    BodyLow,
    PresenceLow,
}
impl Input {
    pub const ALL: [Self; 27] = {
        use Input::*;
        [
            Pitch1,
            Pitch2,
            Pitch3,
            Pitch4,
            Mix,
            Filter,
            Cutoff,
            Resonance,
            Drive,
            DriveCv,
            RingA,
            RingB,
            Vca,
            Gain,
            Out,
            Rate,
            FilterB,
            CutoffB,
            ResonanceB,
            FilterLP12,
            FilterBLP12,
            FilterHP12,
            FilterBHP12,
            Body,
            Presence,
            BodyLow,
            PresenceLow,
        ]
    };
    pub fn node(self) -> Node {
        use Node::*;
        [
            Vco1, Vco2, Vco3, Vco4, Mix, Filter, Filter, Filter, Drive, Drive, Ring, Ring, Vca,
            Vca, Out, Lfo, FilterB, FilterB, FilterB, Filter, FilterB, Filter, FilterB, Vca, Vca,
            Vca, Vca,
        ][self as usize]
    }
    pub fn label(self) -> &'static str {
        [
            "Pitch",
            "Pitch",
            "Pitch",
            "Pitch",
            "In",
            "In",
            "Cutoff",
            "Res",
            "In",
            "Drive",
            "A",
            "B",
            "In",
            "Gain",
            "In",
            "Rate",
            "In",
            "Cutoff",
            "Res",
            "LP12",
            "LP12",
            "HP12",
            "HP12",
            "Body",
            "Presence",
            "Body Low",
            "Presence Low",
        ][self as usize]
    }
    pub fn is_cv(self) -> bool {
        matches!(
            self,
            Self::Pitch1
                | Self::Pitch2
                | Self::Pitch3
                | Self::Pitch4
                | Self::Cutoff
                | Self::Resonance
                | Self::DriveCv
                | Self::Gain
                | Self::Rate
                | Self::CutoffB
                | Self::ResonanceB
        )
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wire {
    pub from: Node,
    pub to: Input,
    pub amount: f32,
}
impl Wire {
    const OFF: Self = Self {
        from: Node::Vco1,
        to: Input::Mix,
        amount: 0.,
    };
    fn packed(self) -> u32 {
        if self.amount == 0. {
            return 0;
        }
        let gain = (self.amount * 1000.).round() as i32 + 1001;
        // Bits 0..4 source, 5..8 input, 9..19 signed gain + 1001.
        // The spare bit 20 extends the input without moving any old fields.
        let input = self.to as u32;
        ((input & 16) << 16) | ((gain as u32) << 9) | ((input & 15) << 5) | self.from as u32
    }
    fn unpack(bits: u32) -> Option<Self> {
        if bits >= (1 << 21) {
            return None;
        }
        let from = *Node::ALL.get((bits & 31) as usize)?;
        let input = ((bits >> 5) & 15) | ((bits >> 16) & 16);
        let to = *Input::ALL.get(input as usize)?;
        let amount = (((bits >> 9) & 2047) as i32 - 1001) as f32 / 1000.;
        if amount.abs() > 1. || amount == 0. || !Graph::compatible(from, to) {
            return None;
        }
        Some(Self { from, to, amount })
    }
}
pub const CAPACITY: usize = 32;
const SCALE: f32 = 2097152.;
const _: () = assert!(Node::ALL.len() <= 32 && Input::ALL.len() <= 32);
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Graph {
    pub wires: [Wire; CAPACITY],
    pub order: [Node; Node::ALL.len()],
    starts: [u8; Input::ALL.len() + 1],
    legacy: bool,
    signature: u64,
}
impl Default for Graph {
    fn default() -> Self {
        Self::legacy(true, true, true)
    }
}
impl Graph {
    pub const STOCK: Self = Self {
        legacy: true,
        ..Self::EMPTY
    };
    pub const EMPTY: Self = Self {
        wires: [Wire::OFF; CAPACITY],
        order: Node::ALL,
        starts: [0; Input::ALL.len() + 1],
        legacy: false,
        signature: 0,
    };
    pub fn empty() -> Self {
        Self::EMPTY
    }
    pub fn is_legacy(&self) -> bool {
        self.legacy
    }
    pub fn signature(&self) -> u64 {
        self.signature
    }
    pub fn iter(&self) -> impl Iterator<Item = Wire> + '_ {
        self.wires[..self.starts[Input::ALL.len()] as usize]
            .iter()
            .copied()
    }
    fn sources(&self, input: Input) -> &[Wire] {
        let i = input as usize;
        &self.wires[self.starts[i] as usize..self.starts[i + 1] as usize]
    }
    #[inline]
    pub fn sum(&self, input: Input, values: &[f32; Node::ALL.len()]) -> f32 {
        self.sources(input)
            .iter()
            .map(|w| values[w.from as usize] * w.amount)
            .sum()
    }
    pub fn connected(&self, input: Input) -> bool {
        !self.sources(input).is_empty()
    }
    pub fn amount(&self, from: Node, to: Input) -> f32 {
        self.sources(to)
            .iter()
            .find(|w| w.from == from)
            .map_or(0., |w| w.amount)
    }
    pub fn audible(&self) -> bool {
        let mut live = [false; Node::ALL.len()];
        for n in self.order {
            let has = |input| self.sources(input).iter().any(|w| live[w.from as usize]);
            live[n as usize] = match n {
                Node::Vco1 | Node::Vco2 | Node::Vco3 | Node::Vco4 | Node::Noise => true,
                Node::Mix => has(Input::Mix),
                Node::Filter => has(self.filter_input(false)),
                Node::FilterB => has(self.filter_input(true)),
                Node::Drive => has(Input::Drive),
                Node::Ring => has(Input::RingA) && has(Input::RingB),
                Node::Vca => {
                    has(Input::Vca)
                        || has(Input::Body)
                        || has(Input::Presence)
                        || has(Input::BodyLow)
                        || has(Input::PresenceLow)
                }
                Node::Out => has(Input::Out),
                _ => false,
            };
        }
        live[Node::Out as usize]
    }
    fn compatible(from: Node, to: Input) -> bool {
        from != Node::Out && from != to.node() && (!from.is_cv() || to.is_cv())
    }
    pub fn allows(&self, from: Node, to: Input) -> bool {
        let mut draft = *self;
        draft.connect(from, to, 1.).is_ok()
    }
    pub fn connect(&mut self, from: Node, to: Input, amount: f32) -> Result<(), &'static str> {
        if !Self::compatible(from, to) {
            return Err("Use a compatible audio or CV input");
        }
        if !amount.is_finite() || amount.abs() > 1. {
            return Err("Invalid cable gain");
        }
        let amount = (amount * 1000.).round() / 1000.;
        if amount == 0. {
            self.disconnect(from, to);
            return Ok(());
        }
        if !to.is_cv() && matches!(to.node(), Node::Filter | Node::FilterB) {
            let second = to.node() == Node::FilterB;
            if self.filter_connected(second) && self.filter_input(second) != to {
                return Err("Use one audio input type per filter");
            }
        }
        let mut next = *self;
        let len = self.starts[Input::ALL.len()] as usize;
        let index = self
            .iter()
            .position(|w| w.from == from && w.to == to)
            .unwrap_or(len);
        if index >= CAPACITY {
            return Err("All 32 cables are in use");
        }
        next.wires[index] = Wire { from, to, amount };
        next.legacy = false;
        if !next.compile(len.max(index + 1)) {
            return Err("Feedback loop • remove a return cable first");
        }
        *self = next;
        Ok(())
    }
    pub fn disconnect(&mut self, from: Node, to: Input) {
        let pos = self.iter().position(|w| w.from == from && w.to == to);
        if let Some(i) = pos {
            let last = self.starts[Input::ALL.len()] as usize - 1;
            self.wires.copy_within(i + 1..last + 1, i);
            self.wires[last] = Wire::OFF;
            self.legacy = false;
            self.compile(last);
        }
    }
    // Sorted by input for constant-time lookup in the audio loop. No heap or recursion.
    fn compile(&mut self, len: usize) -> bool {
        self.starts.fill(0);
        let mut deps = [0u32; Node::ALL.len()];
        let mut sig = 0xcbf29ce484222325u64;
        self.wires[..len].sort_unstable_by_key(|w| (w.to as u8, w.from as u8));
        let mut last = None;
        for &w in &self.wires[..len] {
            if last == Some((w.from, w.to)) {
                return false;
            }
            last = Some((w.from, w.to));
            self.starts[1 + w.to as usize] += 1;
            deps[w.to.node() as usize] |= 1 << w.from as u8;
            sig = (sig ^ u64::from(w.packed())).wrapping_mul(1099511628211);
        }
        for i in 1..=Input::ALL.len() {
            self.starts[i] += self.starts[i - 1];
        }
        // Reject conflicting modes in decoded patches as well as manual edits.
        for second in [false, true] {
            if Self::filter_jacks(second)
                .into_iter()
                .filter(|&j| self.connected(j))
                .count()
                > 1
            {
                return false;
            }
        }
        let mut done = 0u32;
        for dst in &mut self.order {
            let Some(index) =
                (0..Node::ALL.len()).find(|&i| done & (1 << i) == 0 && deps[i] & !done == 0)
            else {
                return false;
            };
            done |= 1 << index;
            *dst = Node::ALL[index];
        }
        self.signature = if len == 0 { 0 } else { sig };
        true
    }
    pub fn legacy(filter: bool, env: bool, output: bool) -> Self {
        let mut g = Self::empty();
        let mut len = 0;
        let mut add = |from, to| {
            g.wires[len] = Wire {
                from,
                to,
                amount: 1.,
            };
            len += 1;
        };
        for v in [Node::Vco1, Node::Vco2, Node::Vco3, Node::Vco4] {
            add(v, Input::Mix)
        }
        if filter {
            add(Node::Mix, Input::Filter);
            add(Node::Filter, Input::Vca)
        } else {
            add(Node::Mix, Input::Vca)
        }
        add(Node::Env, Input::Gain);
        if env {
            add(Node::FilterEnv, Input::Cutoff)
        }
        if output {
            add(Node::Vca, Input::Out)
        }
        g.compile(len);
        g.legacy = true;
        g
    }
    pub fn encoded(&self) -> [f32; CAPACITY] {
        self.wires.map(|w| w.packed() as f32 / SCALE)
    }
    pub(super) fn decode(slots: &[f32]) -> Self {
        let mut g = Self::empty();
        let mut len = 0;
        for &slot in slots.iter().take(CAPACITY) {
            if slot == 0. {
                continue;
            }
            if !(0.0..1.).contains(&slot) {
                return Self::empty();
            }
            let Some(w) = Wire::unpack((slot * SCALE).round() as u32) else {
                return Self::empty();
            };
            g.wires[len] = w;
            len += 1;
        }
        if g.compile(len) { g } else { Self::empty() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pulse_appends_a_cv_source_without_renumbering_existing_cables() {
        assert_eq!(Node::FilterB as u8, 19);
        let mut graph = Graph::empty();
        graph.connect(Node::Pulse, Input::Pitch1, -0.25).unwrap();
        graph.connect(Node::Pulse, Input::CutoffB, 0.5).unwrap();
        assert!(graph.connect(Node::Pulse, Input::Vca, 1.).is_err());
        let slots = graph.encoded();
        assert_eq!((slots[0] * SCALE) as u32, (751 << 9) | 20);
        assert_eq!(
            (slots[1] * SCALE) as u32,
            (1 << 20) | (1501 << 9) | (1 << 5) | 20
        );
        assert_eq!(Graph::decode(&slots), graph);
    }

    #[test]
    fn lab440_rejects_cycles_bad_slots_and_invalid_cv_without_changing_live_patch() {
        let mut g = Graph::default();
        g.connect(Node::Lfo, Input::Pitch1, -0.257).unwrap();
        let valid = g;
        for (src, dst) in [
            (Node::Filter, Input::Rate),
            (Node::Pressure, Input::Out),
            (Node::Out, Input::Gain),
            (Node::Vca, Input::Mix),
        ] {
            assert!(g.connect(src, dst, 1.).is_err());
            assert_eq!(g, valid);
        }
        let mut slots = g.encoded();
        assert_eq!(Graph::decode(&slots), valid);
        slots[3] = f32::NAN;
        assert!(!Graph::decode(&slots).audible());
        slots = g.encoded();
        slots[14] = Wire {
            from: Node::Vca,
            to: Input::Mix,
            amount: 1.,
        }
        .packed() as f32
            / SCALE;
        assert!(!Graph::decode(&slots).audible());
        g.disconnect(Node::Vca, Input::Out);
        assert!(!g.audible());
        g.connect(Node::Mix, Input::Out, 0.5).unwrap();
        assert!(g.audible());
    }

    #[test]
    fn lab440_custom_empty_is_silent_and_every_matrix_color_preserves_original_audio_wires() {
        use super::super::{
            LabPatch, NAMES,
            matrix::{COLORS, store_graph},
            preset,
        };
        for i in 0..NAMES.len() {
            let base = preset(i);
            let mut p = base.clone();
            store_graph(&mut p.lab, Graph::empty());
            assert!(!LabPatch::from_params(&p).graph.audible());
            for color in &COLORS {
                assert_eq!(color.apply(&base, 0.).unwrap(), base.lab);
                p.lab = color.apply(&base, 1.).unwrap();
                let mut loaded = preset(0);
                for (id, value) in p.all_param_pairs() {
                    loaded.set_param(id, value);
                }
                assert_eq!(loaded.lab, p.lab);
                let g = LabPatch::from_params(&loaded).graph;
                assert!(g.audible());
                for w in Graph::default().iter() {
                    assert_eq!(g.amount(w.from, w.to), w.amount);
                }
                for &(src, dst, amt) in color.routes {
                    assert!((g.amount(src, dst) - amt).abs() < 0.0006);
                }
            }
        }
    }
}
