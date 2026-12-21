//! Typed stereo key input and scalar control path. Port numbers are local to the compressor.
use super::{IN, OUT};
use crate::primitives::compressor::Path;
use serde::{Deserialize, Serialize};

pub const DET: u8 = 1;
pub const ENV: u8 = 2;
pub const CURVE: u8 = 3;
pub const LEVEL: [[u8; 2]; 4] = [[IN, DET], [DET, ENV], [ENV, CURVE], [CURVE, OUT]];
pub const REDUCTION: [[u8; 2]; 4] = [[IN, DET], [DET, CURVE], [CURVE, ENV], [ENV, OUT]];
pub const DIRECT: [[u8; 2]; 3] = [[IN, DET], [DET, CURVE], [CURVE, OUT]];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Circuit {
    pub wires: Vec<[u8; 2]>,
    pub window_ms: f32,
}

impl Default for Circuit {
    fn default() -> Self {
        Self {
            wires: LEVEL.to_vec(),
            window_ms: 0.,
        }
    }
}

impl Circuit {
    pub fn is_default(&self) -> bool {
        self.window_ms == 0. && self.route() == Some(Path::Level)
    }
    pub fn route(&self) -> Option<Path> {
        let matches = |edges: &[[u8; 2]]| {
            edges.len() == self.wires.len() && edges.iter().all(|e| self.wires.contains(e))
        };
        if matches(&LEVEL) {
            Some(Path::Level)
        } else if matches(&REDUCTION) {
            Some(Path::Reduction)
        } else if matches(&DIRECT) {
            Some(Path::Instant)
        } else {
            None
        }
    }
    pub fn compile(&self) -> Result<(Path, f32), String> {
        if self.window_ms != 0. && !(0.1..=200.).contains(&self.window_ms) {
            return Err("Invalid detector window".into());
        }
        Ok((
            self.route().ok_or("Incomplete compressor path")?,
            self.window_ms,
        ))
    }
    pub fn toggle(&mut self, from: u8, to: u8) -> Result<(), String> {
        let wire = [from, to];
        if !LEVEL.iter().chain(&REDUCTION).any(|e| *e == wire) {
            return Err("core.incompatible".into());
        }
        if self.wires.contains(&wire) {
            self.wires.retain(|e| *e != wire);
        } else {
            // Each port accepts a single cable. Displace conflicting links, including the reverse edge.
            self.wires
                .retain(|&[a, b]| a != from && b != to && [a, b] != [to, from]);
            self.wires.push(wire);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scripting::audio_components::patch::Patch;

    #[test]
    fn endpoint_types_and_complete_paths_only() {
        let mut p = Patch::default();
        assert_eq!(p.encode().unwrap(), None);
        assert!(p.circuit.toggle(IN, ENV).is_err());
        p.circuit.toggle(DET, CURVE).unwrap();
        assert_eq!(p.circuit.route(), Some(Path::Instant));
        p.circuit.toggle(CURVE, ENV).unwrap();
        assert!(p.encode().is_err());
        p.circuit.toggle(ENV, OUT).unwrap();
        p.circuit.window_ms = 25.;
        let copy = Patch::decode(p.encode().unwrap().as_deref()).unwrap();
        assert_eq!(copy.circuit.compile().unwrap(), (Path::Reduction, 25.));
        p.circuit.wires.push([OUT, DET]);
        assert!(p.validate().is_err());
    }
    #[test]
    fn legacy_graph_runs_the_original_path() {
        let p = Patch::decode(Some(r#"{"version":1,"blocks":[],"wires":[[0,1],[1,7]]}"#)).unwrap();
        assert_eq!(p.circuit.compile().unwrap(), (Path::Level, 0.));
    }
}
