//! Hay Chop shares the sampler host. Cuts are positions in the original file,
//! retained across trim edits and independent of the playback sample rate.
use super::{ATTACK, END, HOLD, PlayMode, RELEASE, START, SamplerParams, VOICES};
pub const FIRST_KEY: u8 = 48;
pub const LIMIT: usize = 32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Classic,
    Shot,
    Slice,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Chop {
    pub page: Page,
    pub gate: bool,
    pub snap: bool,
    // Millionths, so cloned parameters never allocate on the audio thread.
    cuts: [u32; LIMIT - 1],
}
impl Default for Chop {
    fn default() -> Self {
        let mut value = Self {
            page: Page::Slice,
            gate: false,
            snap: true,
            cuts: [0; LIMIT - 1],
        };
        value.replace((1..8).map(|i| i as f32 * 12.5));
        value
    }
}
impl Chop {
    /// Gate is an explicit alternative to Trigger, not a setting inherited
    /// from the other page. Loading a saved page bypasses this gesture.
    pub fn select_page(&mut self, page: Page) {
        if self.page != page {
            self.page = page;
            self.gate = false;
        }
    }

    pub fn positions(&self) -> impl Iterator<Item = f32> + '_ {
        self.cuts
            .iter()
            .copied()
            .take_while(|&x| x != 0)
            .map(|x| x as f32 / 10000.)
    }
    pub fn insert(&mut self, pct: f32) -> bool {
        let v = (pct * 10000.).round() as u32;
        let n = self.positions().count();
        if n == self.cuts.len() || !(1..1000000).contains(&v) {
            return false;
        }
        let Err(i) = self.cuts[..n].binary_search(&v) else {
            return false;
        };
        self.cuts.copy_within(i..n, i + 1);
        self.cuts[i] = v;
        true
    }
    pub fn replace(&mut self, marks: impl IntoIterator<Item = f32>) {
        self.cuts.fill(0);
        for x in marks.into_iter().take(LIMIT - 1) {
            self.insert(x);
        }
    }
    pub fn remove(&mut self, index: usize) {
        if index < self.cuts.len() {
            self.cuts.copy_within(index + 1.., index);
            self.cuts[LIMIT - 2] = 0;
        }
    }
    pub fn move_to(&mut self, index: usize, pct: f32) {
        if index >= self.positions().count() {
            return;
        }
        let left = if index == 0 { 0 } else { self.cuts[index - 1] };
        let right = self
            .cuts
            .get(index + 1)
            .copied()
            .filter(|x| *x != 0)
            .unwrap_or(1000000);
        self.cuts[index] = ((pct * 10000.).round() as u32).clamp(left + 1, right - 1);
    }
    pub fn encode(&self) -> String {
        let tag = match self.page {
            Page::Classic => "classic",
            Page::Shot => "shot",
            Page::Slice => "slice",
        };
        let marks = self
            .cuts
            .iter()
            .take_while(|x| **x != 0)
            .map(u32::to_string)
            .collect::<Vec<_>>();
        format!("{tag}|{}|{}|{}", self.gate, self.snap, marks.join(","))
    }
    pub fn decode(text: &str) -> Option<Self> {
        let mut fields = text.split('|');
        let page = match fields.next()? {
            "classic" => Page::Classic,
            "shot" => Page::Shot,
            "slice" => Page::Slice,
            _ => return None,
        };
        let mut result = Self {
            page,
            gate: fields.next()?.parse().ok()?,
            snap: fields.next()?.parse().ok()?,
            cuts: [0; LIMIT - 1],
        };
        let raw = fields.next()?;
        if fields.next().is_some() {
            return None;
        }
        if !raw.is_empty() {
            let mut last = 0;
            for (i, s) in raw.split(',').enumerate() {
                let v = s.parse::<u32>().ok()?;
                if v <= last || v >= 1000000 {
                    return None;
                }
                *result.cuts.get_mut(i)? = v;
                last = v;
            }
        }
        Some(result)
    }
}
impl SamplerParams {
    pub fn new_chop() -> Self {
        let mut p = Self {
            chop: Some(Chop::default()),
            filter: false,
            ..Self::default()
        };
        p.set(ATTACK, 1.);
        p.set(RELEASE, 8.);
        p.set(HOLD, 0.);
        p.sync_chop();
        p
    }
    pub fn sync_chop(&mut self) {
        let Some(c) = self.chop else {
            return;
        };
        let classic = c.page == Page::Classic;
        self.mode = if classic || c.gate {
            PlayMode::Classic
        } else {
            PlayMode::OneShot
        };
        self.choke = !classic;
        self.keytrack = classic;
        self.looped &= classic;
        self.set(VOICES, if classic { 32. } else { 2. });
    }
    pub fn slices(&self) -> Option<&Chop> {
        self.chop.as_ref().filter(|c| c.page == Page::Slice)
    }
    pub fn active_cuts(&self) -> impl Iterator<Item = (usize, f32)> + '_ {
        self.slices()
            .into_iter()
            .flat_map(|c| c.positions().enumerate())
            .filter(|&(_, v)| v > self.get(START) && v < self.get(END))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn entering_one_shot_starts_in_trigger_but_reopening_keeps_an_explicit_gate() {
        let mut p = SamplerParams::new_chop();
        p.chop.as_mut().unwrap().gate = true;
        p.chop.as_mut().unwrap().select_page(Page::Shot);
        p.sync_chop();
        assert!(p.retriggers_held_key());
        p.chop.as_mut().unwrap().gate = true;
        p.chop = Chop::decode(&p.chop.unwrap().encode());
        p.sync_chop();
        assert_eq!(p.mode, PlayMode::Classic);
        assert!(p.choke && p.chop.unwrap().gate);
        p.chop.as_mut().unwrap().select_page(Page::Classic);
        p.sync_chop();
        assert!(p.keytrack && !p.choke);
    }

    #[test]
    fn trim_retains_manual_cuts_and_rejects_corrupt_maps() {
        let mut p = SamplerParams::new_chop();
        p.chop.as_mut().unwrap().move_to(0, 8.5);
        let map = p.chop.unwrap();
        assert_eq!(Chop::decode(&map.encode()), Some(map));
        p.set(START, 10.);
        assert_eq!(p.active_cuts().count(), 6);
        p.set(START, 0.);
        assert_eq!(p.active_cuts().next(), Some((0, 8.5)));
        for raw in [
            "slice|false|true|0",
            "slice|false|true|5,4",
            "shot|false|true|1000000",
        ] {
            assert!(Chop::decode(raw).is_none());
        }
    }
}
