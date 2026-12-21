//! Small stereo patches around Hay Comp. Ports identify blocks, not screen positions.
//! Validate before constructing the native descriptor. The callback never sees JSON.
use super::{AudioComponent, AudioNode, NativeKind, graph::validate_graph, panel::COMP};
use serde::{Deserialize, Serialize};
pub mod circuit;
use circuit::Circuit;

pub const IN: u8 = 0;
pub const CORE: u8 = 1;
pub const OUT: u8 = 7;
pub const MAX_BLOCKS: usize = 5;
pub const MAX_WIRES: usize = 12;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Patch {
    version: u8,
    #[serde(default, skip_serializing_if = "Circuit::is_default")]
    pub circuit: Circuit,
    pub blocks: Vec<Block>,
    pub wires: Vec<[u8; 2]>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub enum Kind {
    Gain,
    LowPass,
    HighPass,
    Saturator,
    Echo,
    Reverb,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Block {
    pub kind: Kind,
    pub values: Vec<f32>,
}

impl Kind {
    pub const ALL: [Self; 6] = [
        Self::Gain,
        Self::LowPass,
        Self::HighPass,
        Self::Saturator,
        Self::Echo,
        Self::Reverb,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::Gain => "Gain",
            Self::LowPass => "LP",
            Self::HighPass => "HP",
            Self::Saturator => "Sat",
            Self::Echo => "Echo",
            Self::Reverb => "Reverb",
        }
    }
    fn native(self) -> NativeKind {
        match self {
            Self::Gain => NativeKind::Volume,
            Self::HighPass | Self::LowPass => NativeKind::Filter,
            Self::Saturator => NativeKind::Saturator,
            Self::Echo => NativeKind::Echo,
            Self::Reverb => NativeKind::Reverb,
        }
    }
    pub fn controls(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Self::Gain => &[("gain", "Gain")],
            Self::LowPass | Self::HighPass => &[("cutoff", "Hz"), ("resonance", "Q")],
            Self::Saturator => &[
                ("drive", "Drive"),
                ("tone", "Tone"),
                ("output", "Out"),
                ("mix", "Mix"),
            ],
            Self::Echo => &[
                ("time_l", "L ms"),
                ("time_r", "R ms"),
                ("feedback", "Feed"),
                ("mix", "Mix"),
            ],
            Self::Reverb => &[
                ("decay", "Decay"),
                ("size", "Size"),
                ("damp", "Damp"),
                ("mix", "Mix"),
            ],
        }
    }
}

impl Block {
    fn base(kind: Kind) -> AudioNode {
        AudioNode {
            id: String::new(),
            kind: kind.native(),
            values: vec![],
        }
    }
    pub fn new(kind: Kind) -> Self {
        let mut block = Self {
            kind,
            values: vec![],
        };
        for i in 0..kind.controls().len() {
            block.values.push(block.range(i).2);
        }
        block
    }
    pub fn range(&self, i: usize) -> (f32, f32, f32) {
        let key = self.kind.controls()[i].0;
        let param = Self::base(self.kind)
            .info()
            .parameters
            .iter()
            .find(|p| p.key == key)
            .expect("known primitive parameter");
        let default = match (self.kind, key) {
            (Kind::HighPass, "cutoff") => 80.,
            (Kind::LowPass, "cutoff") => 8000.,
            _ => param.default,
        };
        (param.min, param.max, default)
    }
    fn compile(&self, index: usize) -> Result<AudioNode, String> {
        let mut node = Self::base(self.kind);
        node.id = format!("patch_{index}");
        let specs = node.info().parameters;
        node.values = specs.iter().map(|s| s.default).collect();
        if self.values.len() != self.kind.controls().len() {
            return Err("Invalid DSP parameters".into());
        }
        for ((key, _), value) in self.kind.controls().iter().zip(&self.values) {
            let i = specs
                .iter()
                .position(|s| s.key == *key)
                .ok_or("Missing primitive parameter")?;
            if !value.is_finite() || !(specs[i].min..=specs[i].max).contains(value) {
                return Err(format!("Invalid {key}"));
            }
            node.values[i] = *value;
        }
        if self.kind == Kind::HighPass {
            let mode = specs
                .iter()
                .position(|s| s.key == "mode")
                .ok_or("Missing filter mode")?;
            node.values[mode] = crate::primitives::filter::MODE_HP as f32;
        }
        Ok(node)
    }
}

impl Default for Patch {
    fn default() -> Self {
        Self {
            version: 1,
            circuit: Circuit::default(),
            blocks: vec![],
            wires: vec![[IN, CORE], [CORE, OUT]],
        }
    }
}

impl Patch {
    pub fn decode(source: Option<&str>) -> Result<Self, String> {
        let Some(text) = source else {
            return Ok(Self::default());
        };
        if text.len() > 4096 {
            return Err("DSP patch is too large".into());
        }
        let patch: Self = serde_json::from_str(text).map_err(|e| e.to_string())?;
        patch.validate()?;
        Ok(patch)
    }
    pub fn encode(&self) -> Result<Option<String>, String> {
        self.validate()?;
        if self.blocks.is_empty() && self.circuit.is_default() {
            return Ok(None);
        }
        serde_json::to_string(self)
            .map(Some)
            .map_err(|e| e.to_string())
    }
    pub fn has(&self, id: u8) -> bool {
        id == OUT || usize::from(id) <= self.blocks.len() + 1
    }
    pub fn title(&self, id: u8) -> &'static str {
        match id {
            IN => "IN",
            CORE => "Comp",
            OUT => "OUT",
            _ => self.blocks[(id - 2) as usize].kind.name(),
        }
    }
    fn indices(&self) -> Vec<(usize, usize)> {
        let n = self.blocks.len() + 1;
        let index = |p: u8| match p {
            IN => n,
            OUT => n + 1,
            _ => usize::from(p - 1),
        };
        self.wires
            .iter()
            .map(|&[a, b]| (index(a), index(b)))
            .collect()
    }
    pub fn validate(&self) -> Result<(), String> {
        self.circuit.compile()?;
        if self.version != 1 || self.blocks.len() > MAX_BLOCKS || self.wires.len() > MAX_WIRES {
            return Err("Invalid DSP patch version or size".into());
        }
        for (i, &[from, to]) in self.wires.iter().enumerate() {
            if !self.has(from)
                || !self.has(to)
                || from == OUT
                || to == IN
                || from == to
                || self.wires[..i].contains(&[from, to])
            {
                return Err("Invalid DSP cable".into());
            }
        }
        validate_graph(self.blocks.len() + 1, &self.indices())?;
        // A path bypassing the compressor would not have the same lookahead latency.
        if self.reaches(IN, OUT, Some(CORE)) {
            return Err("All paths must cross Hay Comp".into());
        }
        for (i, b) in self.blocks.iter().enumerate() {
            b.compile(i)?;
        }
        Ok(())
    }
    pub fn reaches(&self, start: u8, end: u8, skip: Option<u8>) -> bool {
        let mut seen = [false; 8];
        seen[start as usize] = true;
        for _ in 0..8 {
            for &[a, b] in &self.wires {
                if Some(b) != skip && seen[a as usize] {
                    seen[b as usize] = true;
                }
            }
        }
        seen[end as usize]
    }

    pub fn compile(&self, base: &AudioComponent) -> Result<AudioComponent, String> {
        self.validate()?;
        if base.id != COMP || base.nodes.len() != 1 || base.nodes[0].kind != NativeKind::Compressor
        {
            return Err("Expected the original Hay Comp".into());
        }
        let mut desc = base.clone();
        desc.detector = self.circuit.compile()?;
        for (i, b) in self.blocks.iter().enumerate() {
            desc.nodes.push(b.compile(i)?);
        }
        // Average incoming branches before the next processor. Keep the original
        // Lua "sum" convention untouched for all non-patch graphs.
        let mut merges = Vec::new();
        for to in CORE..=OUT {
            let count = self.wires.iter().filter(|w| w[1] == to).count();
            if count > 1 {
                merges.push((to, desc.nodes.len()));
                desc.nodes.push(AudioNode {
                    id: format!("merge_{to}"),
                    kind: NativeKind::Volume,
                    values: vec![1. / count as f32],
                });
            }
        }
        let n = desc.nodes.len();
        let idx = |p: u8| match p {
            IN => n,
            OUT => n + 1,
            _ => usize::from(p - 1),
        };
        desc.edges = self
            .wires
            .iter()
            .map(|&[a, b]| {
                let dest = merges.iter().find(|m| m.0 == b).map_or(idx(b), |m| m.1);
                (idx(a), dest)
            })
            .collect();
        desc.edges
            .extend(merges.into_iter().map(|(to, i)| (i, idx(to))));
        desc.order = validate_graph(desc.nodes.len(), &desc.edges)?;
        Ok(desc)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        ProcessSpec,
        devices::{Device, audio_component::AudioComponentDevice},
    };
    use std::sync::Arc;
    fn render(p: &Patch) -> Vec<[f32; 2]> {
        let base = super::super::parse(include_str!(
            "../../../assets/scripts/components/audio/compressor.lua"
        ))
        .unwrap();
        let desc = p.compile(&base).unwrap();
        let mut dev =
            AudioComponentDevice::new(Arc::new(desc), ProcessSpec::new(48000.).unwrap()).unwrap();
        let mut data = vec![[0.1, -0.05]; 4097];
        dev.process(&mut data);
        assert!(data.iter().flatten().all(|x| x.is_finite()));
        data
    }
    #[test]
    fn routed_but_idle_key_never_falls_back_to_program_audio() {
        let base = super::super::parse(include_str!(
            "../../../assets/scripts/components/audio/compressor.lua"
        ))
        .unwrap();
        let mut patch = Patch::default();
        patch.circuit.wires = circuit::DIRECT.to_vec();
        let desc = patch.compile(&base).unwrap();
        let mut dev =
            AudioComponentDevice::new(Arc::new(desc), ProcessSpec::new(48000.).unwrap()).unwrap();
        let mut data = [[0.8, -0.8]; 1025];
        dev.process_sidechain(&mut data, Some(&[]));
        assert_eq!(data, [[0.8, -0.8]; 1025]);
        dev.process(&mut data);
        assert!(data.iter().all(|s| s[0] < 0.5));
    }
    #[test]
    fn all_blocks_render_and_round_trip() {
        for kind in Kind::ALL {
            let p = Patch {
                blocks: vec![Block::new(kind)],
                wires: vec![[IN, 2], [2, CORE], [CORE, OUT]],
                ..Patch::default()
            };
            assert_eq!(Patch::decode(p.encode().unwrap().as_deref()).unwrap(), p);
            render(&p);
        }
    }
    #[test]
    fn parallel_gain_is_averaged_and_can_be_silent() {
        let reference = render(&Patch::default());
        let mut p = Patch {
            blocks: vec![Block::new(Kind::Gain)],
            wires: vec![[IN, CORE], [CORE, 2], [CORE, OUT], [2, OUT]],
            ..Patch::default()
        };
        p.blocks[0].values[0] = 0.;
        let wet = render(&p);
        assert!((wet[4096][0] / reference[4096][0] - 0.5).abs() < 0.001);
        p.wires.remove(2);
        assert!(render(&p)[4096][0].abs() < 0.0001);
    }
    #[test]
    fn invalid_or_latency_ambiguous_paths_cannot_run() {
        let mut p = Patch {
            blocks: vec![Block::new(Kind::Gain)],
            ..Patch::default()
        };
        assert!(p.validate().is_err());
        p.wires.extend([[1, 2], [2, 1]]);
        assert!(p.validate().is_err());
        p.wires = vec![[0, 1], [1, 7], [0, 2], [2, 7]];
        assert!(p.validate().is_err());
        p.wires = vec![[0, 1], [1, 2], [2, 7]];
        for bad in [[1, 2], [7, 1], [2, 0], [255, 7], [2, 2]] {
            p.wires.push(bad);
            assert!(p.encode().is_err());
            p.wires.pop();
        }
        p.blocks[0].values[0] = f32::NAN;
        assert!(p.validate().is_err());
    }
}
