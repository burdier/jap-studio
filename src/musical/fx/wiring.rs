//! Rack-local audio pins. Nodes use rack positions so a saved preset can acquire fresh FX ids.
use super::FxNode;
pub const INPUT: u8 = 0;
pub const OUTPUT: u8 = 255;
pub const MAX_NODES: usize = 64;
pub const MAX_CABLES: usize = 512;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Pin(pub u8, pub u8, pub u8);
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Cable(pub Pin, pub Pin);
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Wiring(pub Vec<Cable>);

impl Wiring {
    pub fn serial(widths: &[(u8, u8)]) -> Self {
        let mut links = Self::default();
        let mut prev = INPUT;
        let mut width = 2;
        for (i, &(ins, outs)) in widths.iter().chain([&(2, 2)]).enumerate() {
            let next = if i == widths.len() {
                OUTPUT
            } else {
                i as u8 + 1
            };
            for c in 0..width.max(ins) {
                links.0.push(Cable(
                    Pin(prev, 0, c.min(width - 1)),
                    Pin(next, 0, c.min(ins - 1)),
                ));
            }
            prev = next;
            width = outs;
        }
        links
    }

    pub fn toggle(&mut self, wire: Cable, mix: bool, count: usize) -> Result<(), String> {
        if self.0.contains(&wire) {
            self.0.retain(|w| *w != wire);
            return Ok(());
        }
        let mut next = self.clone();
        if !mix {
            next.0.retain(|w| w.1 != wire.1);
        }
        next.0.push(wire);
        next.order(count, false)?;
        *self = next;
        Ok(())
    }

    pub fn order(&self, count: usize, complete: bool) -> Result<Vec<u8>, String> {
        if count > MAX_NODES || self.0.len() > MAX_CABLES {
            return Err("ports.limit".into());
        }
        let mut seen = std::collections::BTreeSet::new();
        let mut degree = [0usize; 256];
        let mut used = [false; 256];
        for &Cable(a, b) in &self.0 {
            if a.0 as usize > count
                || b.0 == INPUT
                || (b.0 != OUTPUT && b.0 as usize > count)
                || a.1 >= 16
                || b.1 >= 16
                || a.2 >= 64
                || b.2 >= 64
                || (a.0 == INPUT && (a.1 != 0 || a.2 >= 2))
                || (b.0 == OUTPUT && (b.1 != 0 || b.2 >= 2))
                || !seen.insert((a, b))
            {
                return Err("ports.invalid".into());
            }
            degree[b.0 as usize] += 1;
            used[a.0 as usize] = true;
            used[b.0 as usize] = true;
        }
        let mut order = vec![INPUT];
        for id in 1..=count {
            if used[id] && degree[id] == 0 {
                order.push(id as u8);
            }
        }
        let disconnected = order.len() > 1;
        let mut i = 0;
        while i < order.len() {
            for &Cable(a, b) in &self.0 {
                if a.0 == order[i] {
                    degree[b.0 as usize] -= 1;
                    if degree[b.0 as usize] == 0 {
                        order.push(b.0);
                    }
                }
            }
            i += 1;
        }
        if degree.iter().any(|&d| d != 0) {
            return Err("ports.cycle".into());
        }
        if complete
            && (disconnected
                || !order.contains(&OUTPUT)
                || order.iter().any(|&id| {
                    id != OUTPUT
                        && (!self.0.iter().any(|c| c.0.0 == id)
                            || (id != INPUT && !self.0.iter().any(|c| c.1.0 == id && c.1.1 == 0)))
                }))
        {
            return Err("ports.invalid".into());
        }
        Ok(order)
    }

    /// Validate every edge, including unplugged islands. Only a main input
    /// fed from the rack can drive a processor. Keep taps on live dead ends.
    pub fn signal_order(&self, count: usize) -> Result<Vec<u8>, String> {
        self.signal_order_with(count, |_| false)
    }

    /// A control-only path may drive a modulation processor or a gated oscillator.
    /// Ordinary processors still require a main input, even with a live sidechain.
    pub fn signal_order_with(
        &self,
        count: usize,
        can_drive: impl Fn(Pin) -> bool,
    ) -> Result<Vec<u8>, String> {
        let mut order = self.order(count, false)?;
        let mut fed = [false; 256];
        fed[INPUT as usize] = true;
        order.retain(|&id| {
            if id != INPUT {
                fed[id as usize] = self.0.iter().any(|Cable(a, b)| {
                    b.0 == id && (b.1 == 0 || can_drive(*b)) && fed[a.0 as usize]
                });
            }
            fed[id as usize]
        });
        Ok(order)
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut data = vec![1];
        for &Cable(Pin(a, b, c), Pin(d, e, f)) in &self.0 {
            data.extend([a, b, c, d, e, f]);
        }
        data
    }
    pub fn decode(data: &[u8], count: usize) -> Result<Self, String> {
        if data.first() != Some(&1) || data.len() > 1 + MAX_CABLES * 6 || data.len() % 6 != 1 {
            return Err("ports.invalid".into());
        }
        let w = Self(
            data[1..]
                .chunks_exact(6)
                .map(|x| Cable(Pin(x[0], x[1], x[2]), Pin(x[3], x[4], x[5])))
                .collect(),
        );
        w.order(count, false)?;
        Ok(w)
    }

    pub(super) fn rebase(&mut self, old: &[FxNode], new: &[FxNode]) -> Result<(), String> {
        if new.len() > MAX_NODES {
            return Err("ports.limit".into());
        }
        let mut ids: Vec<_> = old.iter().map(|n| n.id).collect();
        for i in (0..ids.len()).rev() {
            if new.iter().any(|n| n.id == ids[i]) {
                continue;
            }
            let id = i as u8 + 1;
            let mut next = Vec::new();
            for &Cable(a, b) in &self.0 {
                if a.0 == id {
                    continue;
                }
                if b.0 != id {
                    next.push(Cable(a, b));
                    continue;
                }
                if b.1 == 0 {
                    for &Cable(x, y) in &self.0 {
                        if x == b && !next.contains(&Cable(a, y)) {
                            next.push(Cable(a, y));
                        }
                    }
                }
            }
            self.0 = next;
        }
        for Cable(a, b) in &mut self.0 {
            for p in [a, b] {
                if !matches!(p.0, INPUT | OUTPUT) {
                    p.0 = new
                        .iter()
                        .position(|n| n.id == ids[p.0 as usize - 1])
                        .ok_or("ports.invalid")? as u8
                        + 1;
                }
            }
        }
        for (i, n) in new.iter().enumerate() {
            if ids.contains(&n.id) {
                continue;
            }
            let id = i as u8 + 1;
            let mut channels = [false; 2];
            for Cable(_, b) in &mut self.0 {
                if b.0 == OUTPUT {
                    b.0 = id;
                    channels[b.2 as usize] = true;
                }
            }
            for c in 0..2 {
                if channels[c] {
                    self.0
                        .push(Cable(Pin(id, 0, c as u8), Pin(OUTPUT, 0, c as u8)));
                }
            }
            ids.push(n.id);
        }
        self.0.sort_unstable();
        self.0.dedup();
        self.order(new.len(), false)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn feedback_and_out_of_range_pins_do_not_replace_a_live_link() {
        let mut w = Wiring::serial(&[(1, 1), (2, 2)]);
        let before = w.clone();
        w.order(2, true).unwrap();
        assert!(
            w.toggle(Cable(Pin(2, 0, 0), Pin(1, 0, 0)), false, 2)
                .is_err()
        );
        assert_eq!(w, before);
        assert!(
            w.toggle(Cable(Pin(1, 0, 0), Pin(OUTPUT, 1, 0)), false, 2)
                .is_err()
        );
        assert!(Wiring::decode(&[1, 0, 0, 1], 2).is_err());
        assert_eq!(w, before);
    }
}
