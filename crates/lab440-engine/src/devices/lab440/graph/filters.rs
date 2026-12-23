//! Routing shortcuts are atomic edits to ordinary patch cables. Preserve
//! custom modulation and refuse to replace a hand-wired audio path.
use super::{Graph, Input, Node};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FilterRouting {
    Single,
    Series,
    Parallel,
}

impl Graph {
    pub fn filter_routing(&self) -> Option<FilterRouting> {
        if self.legacy && self.signature == 0 {
            return Some(FilterRouting::Single);
        }
        if self.sources(Input::Filter).len() != 1 || self.amount(Node::Mix, Input::Filter) == 0. {
            return None;
        }
        // A custom audio send from either filter can change its meaning
        // when B is inserted or removed. Leave such patches to manual edits.
        if self.iter().any(|w| {
            !w.to.is_cv()
                && matches!(w.from, Node::Filter | Node::FilterB)
                && !matches!(w.to, Input::FilterB | Input::Vca)
        }) {
            return None;
        }
        let a = self.amount(Node::Filter, Input::Vca);
        let b = self.amount(Node::FilterB, Input::Vca);
        match self.sources(Input::FilterB) {
            [] if a == 1. && b == 0. => Some(FilterRouting::Single),
            [w] if w.from == Node::Filter && w.amount == 1. && a == 0. && b == 1. => {
                Some(FilterRouting::Series)
            }
            [w] if w.from == Node::Mix
                && w.amount == self.amount(Node::Mix, Input::Filter)
                && a == 0.5
                && b == 0.5 =>
            {
                Some(FilterRouting::Parallel)
            }
            _ => None,
        }
    }

    pub fn single(&self) -> Result<Self, &'static str> {
        self.route_filters(FilterRouting::Single)
    }

    pub fn series(&self) -> Result<Self, &'static str> {
        self.route_filters(FilterRouting::Series)
    }

    pub fn parallel(&self) -> Result<Self, &'static str> {
        self.route_filters(FilterRouting::Parallel)
    }

    fn route_filters(&self, target: FilterRouting) -> Result<Self, &'static str> {
        let current = self
            .filter_routing()
            .ok_or("Custom filter path • edit the cables manually")?;
        if current == target {
            return Ok(*self);
        }
        let mut g = if self.legacy && self.signature == 0 {
            Self::default()
        } else {
            *self
        };
        // Remove the old links first, so a full 32-wire graph can still
        // switch to a smaller topology. Failures never modify the caller.
        g.disconnect(Node::Filter, Input::FilterB);
        g.disconnect(Node::Mix, Input::FilterB);
        g.disconnect(Node::Filter, Input::Vca);
        g.disconnect(Node::FilterB, Input::Vca);
        if current == FilterRouting::Single && !g.connected(Input::CutoffB) {
            let sweep = g.amount(Node::FilterEnv, Input::Cutoff);
            if sweep != 0. {
                g.connect(Node::FilterEnv, Input::CutoffB, sweep)?;
            }
        }
        match target {
            FilterRouting::Single => {
                g.connect(Node::Filter, Input::Vca, 1.)?;
                // Reuse the original full-precision path if this is exactly
                // a stock patch. Never discard other cables or their gains.
                let stock = Self::legacy(true, g.connected(Input::Cutoff), g.connected(Input::Out));
                let mut candidate = g;
                if g.amount(Node::FilterEnv, Input::CutoffB)
                    == g.amount(Node::FilterEnv, Input::Cutoff)
                {
                    candidate.disconnect(Node::FilterEnv, Input::CutoffB);
                }
                if candidate.wires == stock.wires {
                    return Ok(stock);
                }
            }
            FilterRouting::Series => {
                g.connect(Node::Filter, Input::FilterB, 1.)?;
                g.connect(Node::FilterB, Input::Vca, 1.)?;
            }
            FilterRouting::Parallel => {
                g.connect(
                    Node::Mix,
                    Input::FilterB,
                    g.amount(Node::Mix, Input::Filter),
                )?;
                g.connect(Node::Filter, Input::Vca, 0.5)?;
                g.connect(Node::FilterB, Input::Vca, 0.5)?;
            }
        }
        Ok(g)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::devices::lab440::graph::Wire;

    #[test]
    fn legacy_ids_and_signed_levels_survive_the_extra_input_bit() {
        // Freeze old values at both ends of the original input address space.
        for (from, to, amount, encoded) in [
            (Node::Lfo, Input::Pitch1, 0.28, (1281 << 9) | 5),
            (Node::Wheel, Input::Rate, -1., (1 << 9) | (15 << 5) | 11),
            (Node::Filter, Input::Vca, 1., (2001 << 9) | (12 << 5) | 13),
        ] {
            let wire = Wire { from, to, amount };
            assert_eq!(wire.packed(), encoded);
            assert_eq!(Wire::unpack(encoded), Some(wire));
        }
        for to in [Input::FilterB, Input::CutoffB, Input::ResonanceB] {
            for amount in [-1., -0.001, 0.001, 1.] {
                let wire = Wire {
                    from: Node::Mix,
                    to,
                    amount,
                };
                assert_eq!(Wire::unpack(wire.packed()), Some(wire));
            }
        }
        assert!(Wire::unpack((1 << 20) | (2001 << 9) | (3 << 5)).is_none());
        assert!(Wire::unpack((1 << 20) | (2002 << 9)).is_none());
        assert!(Wire::unpack((1 << 21) | (2001 << 9)).is_none());
    }

    #[test]
    fn dual_routes_round_trip_and_single_restores_the_stock_signal_path() {
        for env in [false, true] {
            let g = Graph::legacy(true, env, true);
            let mut a = g.series().unwrap();
            assert_eq!(a.filter_routing(), Some(FilterRouting::Series));
            assert_eq!(a.amount(Node::Filter, Input::FilterB), 1.);
            assert_eq!(a.amount(Node::FilterB, Input::Vca), 1.);
            assert_eq!(a.amount(Node::Filter, Input::Vca), 0.);
            assert_eq!(a.connected(Input::CutoffB), env);
            assert!(a.audible());
            assert_eq!(Graph::decode(&a.encoded()), a);
            let saved = a;
            assert!(a.connect(Node::FilterB, Input::Cutoff, 0.4).is_err());
            assert!(a.connect(Node::Lfo, Input::FilterB, 1.).is_err());
            assert_eq!(a, saved);
            let b = a.parallel().unwrap();
            assert_eq!(b.filter_routing(), Some(FilterRouting::Parallel));
            assert_eq!(b.amount(Node::Mix, Input::FilterB), 1.);
            for node in [Node::Filter, Node::FilterB] {
                assert_eq!(b.amount(node, Input::Vca), 0.5);
            }
            assert_eq!(Graph::decode(&b.encoded()), b);
            assert_eq!(b.series().unwrap(), a);
            assert_eq!(b.single().unwrap(), g);
            a.disconnect(Node::Filter, Input::FilterB);
            assert!(!a.audible());
        }
    }

    #[test]
    fn preserve_modulations_and_never_replace_custom_filter_routes() {
        let mut g = Graph::default();
        g.connect(Node::Lfo, Input::CutoffB, -0.427).unwrap();
        g.connect(Node::Wheel, Input::ResonanceB, 0.809).unwrap();
        g.connect(Node::Drive, Input::Vca, 0.321).unwrap();
        let b = g.series().unwrap().parallel().unwrap();
        assert_eq!(b.amount(Node::FilterEnv, Input::CutoffB), 0.);
        assert_eq!(Graph::decode(&b.encoded()).single().unwrap(), g);
        g.connect(Node::Ring, Input::FilterB, 0.66).unwrap();
        assert_eq!(g.filter_routing(), None);
        assert!(g.parallel().is_err());
        assert_eq!(g.amount(Node::Ring, Input::FilterB), 0.66);
    }
}
