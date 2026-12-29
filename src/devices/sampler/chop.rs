//! Hay Chop shares the sampler host. Cuts are positions in the original file,
//! retained across trim edits and independent of the playback sample rate.
use super::{ATTACK, END, HOLD, PlayMode, RELEASE, START, SamplerParams};
pub const FIRST_KEY: u8 = 36;
pub const LIMIT: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Playback {
    Mono,
    Poly,
    Thru,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SliceBy {
    Transient,
    Beat,
    Region,
    Manual,
}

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
    pub playback: Playback,
    pub by: SliceBy,
    pub first_key: u8,
    pub shot_keytrack: bool,
    pub retrig: bool,
    pub sensitivity: u8,
    pub regions: u8,
    /// Length in quarter notes.
    pub division: f32,
    pub legacy_snap: bool,
    /// Retain the saved Gate AHDSR or Trigger timing until a page or fade edit.
    pub legacy_envelope: bool,
    // The bit at the sorted index pins a hand-edited cut during onset analysis.
    manual: u64,
    // Millionths, so cloned parameters never allocate on the audio thread.
    cuts: [u32; LIMIT - 1],
}
impl Default for Chop {
    fn default() -> Self {
        let mut value = Self {
            page: Page::Slice,
            gate: false,
            snap: true,
            playback: Playback::Mono,
            by: SliceBy::Region,
            first_key: FIRST_KEY,
            shot_keytrack: true,
            retrig: true,
            sensitivity: 75,
            regions: 8,
            division: 1.,
            legacy_snap: false,
            legacy_envelope: false,
            manual: 0,
            cuts: [0; LIMIT - 1],
        };
        value.replace_regions(0., 100., 8);
        value
    }
}
impl Chop {
    /// Gate is an explicit alternative to Trigger, not a setting inherited
    /// from the other page. Loading a saved page bypasses this gesture.
    pub fn select_page(&mut self, page: Page) {
        if self.page != page {
            self.page = page;
            self.legacy_envelope = false;
            self.gate = false;
        }
    }

    pub fn is_polyphonic(&self) -> bool {
        self.page == Page::Classic || self.page == Page::Slice && self.playback == Playback::Poly
    }
    pub fn is_thru(&self) -> bool {
        self.page == Page::Slice && self.playback == Playback::Thru
    }
    pub fn is_manual(&self, i: usize) -> bool {
        i < self.cuts.len() && self.manual & (1 << i) != 0
    }
    pub fn toggle_manual(&mut self, i: usize) {
        if self.cuts.get(i).is_some_and(|&x| x != 0) {
            self.manual ^= 1 << i;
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
        self.insert_mark(pct, true)
    }
    fn insert_mark(&mut self, pct: f32, manual: bool) -> bool {
        let v = (pct * 10000.).round() as u32;
        let n = self.positions().count();
        if n == self.cuts.len() || !(1..1000000).contains(&v) {
            return false;
        }
        let Err(i) = self.cuts[..n].binary_search(&v) else {
            return false;
        };
        let before = (1u64 << i) - 1;
        self.manual =
            (self.manual & before) | ((self.manual & !before) << 1) | ((manual as u64) << i);
        self.cuts.copy_within(i..n, i + 1);
        self.cuts[i] = v;
        true
    }
    pub fn replace(&mut self, marks: impl IntoIterator<Item = f32>) {
        self.by = SliceBy::Manual;
        self.cuts.fill(0);
        self.manual = 0;
        for x in marks.into_iter().take(LIMIT - 1) {
            self.insert(x);
        }
    }
    pub fn select_manual(&mut self) {
        let mut keep = 0;
        for i in 0..self.cuts.len() {
            if self.is_manual(i) {
                self.cuts[keep] = self.cuts[i];
                keep += 1;
            }
        }
        self.cuts[keep..].fill(0);
        self.manual = (1u64 << keep) - 1;
        self.by = SliceBy::Manual;
    }
    pub fn replace_transients(&mut self, marks: impl IntoIterator<Item = f32>) {
        self.select_manual();
        self.by = SliceBy::Transient;
        for x in marks.into_iter().take(LIMIT - 1) {
            self.insert_mark(x, false);
        }
    }
    pub fn replace_regions(&mut self, start: f32, end: f32, count: usize) {
        let n = count.clamp(1, LIMIT);
        self.replace([]);
        self.by = SliceBy::Region;
        self.regions = n as u8;
        for i in 1..n {
            self.insert_mark(start + (end - start) * i as f32 / n as f32, false);
        }
    }
    /// Reject an unplayable division as a whole. Never truncate the last beats.
    pub fn replace_beats(&mut self, start: f32, end: f32, step: f32) -> bool {
        if !step.is_finite()
            || step < 0.0001
            || !(0.0..end).contains(&start)
            || end > 100.
            || end - start > LIMIT as f32 * step + 0.0001
        {
            return false;
        }
        self.replace([]);
        self.by = SliceBy::Beat;
        for i in 1..LIMIT {
            let x = start + step * i as f32;
            if x >= end - 0.00005 {
                break;
            }
            self.insert_mark(x, false);
        }
        true
    }
    pub fn remove(&mut self, index: usize) {
        if index < self.cuts.len() {
            let before = (1u64 << index) - 1;
            self.manual = (self.manual & before) | ((self.manual >> 1) & !before);
            self.cuts.copy_within(index + 1.., index);
            self.cuts[LIMIT - 2] = 0;
        }
    }
    pub fn move_to(&mut self, index: usize, pct: f32) {
        if !pct.is_finite() || index >= self.positions().count() {
            return;
        }
        let left = if index == 0 { 0 } else { self.cuts[index - 1] };
        let right = self
            .cuts
            .get(index + 1)
            .copied()
            .filter(|x| *x != 0)
            .unwrap_or(1000000);
        let mark = ((pct * 10000.).round() as u32).clamp(left + 1, right - 1);
        if self.cuts[index] != mark {
            self.cuts[index] = mark;
            self.manual |= 1 << index;
        }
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
        let playback = match self.playback {
            Playback::Mono => "mono",
            Playback::Poly => "poly",
            Playback::Thru => "thru",
        };
        let by = match self.by {
            SliceBy::Transient => "transient",
            SliceBy::Beat => "beat",
            SliceBy::Region => "region",
            SliceBy::Manual => "manual",
        };
        format!(
            "{tag}|{}|{}|{}|v2|{playback}|{by}|{}|{}|{}|{}|{}|{}|{}|{}|{}",
            self.gate,
            self.snap,
            marks.join(","),
            self.first_key,
            self.shot_keytrack,
            self.retrig,
            self.sensitivity,
            self.regions,
            self.division,
            self.manual,
            self.legacy_snap,
            self.legacy_envelope
        )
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
            ..Self::default()
        };
        let raw = fields.next()?;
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
        let count = result.positions().count();
        match fields.next() {
            None => {
                // Four-field maps predate dynamic routing and C1. Restore their
                // exact pitch, snap behavior and hand edits, even after resaving.
                if count >= 32 {
                    return None;
                }
                result.first_key = 48;
                result.shot_keytrack = false;
                result.legacy_snap = true;
                result.legacy_envelope = page != Page::Classic;
                result.retrig = false;
                result.by = SliceBy::Manual;
                result.manual = (1 << count) - 1;
            }
            Some("v2") => {
                result.playback = match fields.next()? {
                    "mono" => Playback::Mono,
                    "poly" => Playback::Poly,
                    "thru" => Playback::Thru,
                    _ => return None,
                };
                result.by = match fields.next()? {
                    "transient" => SliceBy::Transient,
                    "beat" => SliceBy::Beat,
                    "region" => SliceBy::Region,
                    "manual" => SliceBy::Manual,
                    _ => return None,
                };
                result.first_key = fields.next()?.parse().ok()?;
                result.shot_keytrack = fields.next()?.parse().ok()?;
                result.retrig = fields.next()?.parse().ok()?;
                result.sensitivity = fields.next()?.parse().ok()?;
                result.regions = fields.next()?.parse().ok()?;
                result.division = fields.next()?.parse().ok()?;
                result.manual = fields.next()?.parse().ok()?;
                result.legacy_snap = fields.next()?.parse().ok()?;
                if let Some(legacy) = fields.next() {
                    result.legacy_envelope = legacy.parse().ok()?;
                }
                if result.first_key as usize + LIMIT > 128
                    || result.sensitivity > 100
                    || !(1..=LIMIT).contains(&(result.regions as usize))
                    || !(0.001..=256.).contains(&result.division)
                    || result.manual >> count != 0
                    || fields.next().is_some()
                {
                    return None;
                }
            }
            Some(_) => return None,
        }
        Some(result)
    }
}
impl SamplerParams {
    /// Interactively inserted instruments open on Classic. Drum extraction
    /// uses new_chop directly so an existing sliced map stays playable.
    pub fn chop_instrument() -> Self {
        let mut params = Self::new_chop();
        if let Some(c) = &mut params.chop {
            c.select_page(Page::Classic);
        }
        params.sync_chop();
        params
    }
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
        self.choke = !c.is_polyphonic();
        self.keytrack = classic || c.page == Page::Shot && c.shot_keytrack;
        // Loop and voice count are user settings. Mono modes ignore them
        // in the engine without erasing Classic's values on page changes.
    }
    pub fn slices(&self) -> Option<&Chop> {
        self.chop.as_ref().filter(|c| c.page == Page::Slice)
    }
    pub fn maps_note(&self, key: u8) -> bool {
        key <= 127
            && self.slices().is_none_or(|c| {
                key.checked_sub(c.first_key)
                    .is_some_and(|i| usize::from(i) <= self.active_cuts().count())
            })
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

    #[test]
    fn classic_settings_survive_all_slice_playback_modes_and_one_shot() {
        use super::super::VOICES;
        let mut p = SamplerParams::chop_instrument();
        assert!(p.keytrack && !p.choke && p.chop.unwrap().retrig);
        p.looped = true;
        p.set(VOICES, 8.);
        p.chop.as_mut().unwrap().select_page(Page::Slice);
        for playback in [Playback::Mono, Playback::Poly, Playback::Thru] {
            p.chop.as_mut().unwrap().playback = playback;
            p.sync_chop();
            assert_eq!(p.choke, playback != Playback::Poly);
            assert_eq!(p.slices().unwrap().is_thru(), playback == Playback::Thru);
            assert!(!p.keytrack);
            assert_eq!(p.mode, PlayMode::OneShot);
        }
        p.chop.as_mut().unwrap().select_page(Page::Shot);
        p.sync_chop();
        assert!(p.choke && p.keytrack && !p.chop.unwrap().is_thru());
        p.chop.as_mut().unwrap().select_page(Page::Classic);
        p.sync_chop();
        assert!(p.looped && !p.choke);
        assert_eq!(p.get(VOICES), 8.);
        assert_eq!(p.mode, PlayMode::Classic);
    }

    #[test]
    fn changing_sensitivity_keeps_edited_and_pinned_cuts_in_sorted_order() {
        let mut c = Chop::default();
        c.replace_transients([10., 20., 30., 40.]);
        c.toggle_manual(2);
        c.insert(5.);
        c.remove(1);
        c.move_to(3, 45.);
        c.replace_transients([4., 15., 30., 44.]);
        assert_eq!(
            c.positions().collect::<Vec<_>>(),
            [4., 5., 15., 30., 44., 45.]
        );
        c = Chop::decode(&c.encode()).unwrap();
        c.select_manual();
        assert_eq!(c.positions().collect::<Vec<_>>(), [5., 30., 45.]);
        c.replace_transients([]);
        assert_eq!(c.positions().collect::<Vec<_>>(), [5., 30., 45.]);
    }

    #[test]
    fn sixty_four_regions_and_beat_grid_respect_trim_and_limits() {
        let mut c = Chop::default();
        c.replace_regions(10., 90., 64);
        assert_eq!(c.positions().count(), 63);
        assert_eq!(c.positions().last(), Some(88.75));
        assert_eq!(c.first_key, 36);
        c.toggle_manual(62);
        let saved = c;
        assert!(!c.insert(50.1));
        assert!(!c.replace_beats(10., 90., 1.));
        assert!(!c.replace_beats(10., 90., f32::NAN));
        assert_eq!(c, saved);
        assert_eq!(Chop::decode(&c.encode()), Some(c));
        assert!(c.replace_beats(10., 90., 1.25));
        assert_eq!(c.positions().count(), 63);
        assert!(!c.is_manual(62));
        assert!(c.replace_beats(10., 90., 30.));
        assert_eq!(c.positions().collect::<Vec<_>>(), [40., 70.]);
    }

    #[test]
    fn old_projects_keep_note_48_fixed_pitch_and_stereo_snapping_when_resaved() {
        let c = Chop::decode("shot|false|true|125000,500000").unwrap();
        assert_eq!(c.first_key, 48);
        assert!(c.legacy_snap && !c.shot_keytrack && !c.retrig);
        assert!(c.is_manual(1));
        let mut p = SamplerParams::new_chop();
        p.chop = Chop::decode(&c.encode());
        p.sync_chop();
        assert_eq!(p.chop, Some(c));
        assert!(p.choke && !p.keytrack);
        let map = p.chop.as_mut().unwrap();
        assert!(map.legacy_envelope);
        map.select_page(Page::Slice);
        assert!(!map.legacy_envelope && map.legacy_snap);
        for raw in [
            "slice|false|true||v2|mono|region|65|true|true|75|8|1|0|false",
            "slice|false|true||v2|mono|region|36|true|true|75|8|1|1|false",
            "slice|false|true||v2|mono|beat|36|true|true|75|8|NaN|0|false",
            "slice|false|true||v2|poly|region|36|true|true|101|8|1|0|false",
        ] {
            assert!(Chop::decode(raw).is_none());
        }
    }
}
