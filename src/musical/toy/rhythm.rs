//! Generate gestures on the project grid. Learned statistics are read-only.
use super::super::time::Meter;
use super::{Feel, Pattern, Recipe, weights};

pub(super) struct Dice(u32);
impl Dice {
    pub fn new(seed: u32, bar: usize) -> Self {
        let mut x = seed.wrapping_add((bar as u32 + 1).wrapping_mul(0x9e3779b9));
        x = (x ^ (x >> 16)).wrapping_mul(0x7feb352d);
        Self(x ^ (x >> 15))
    }
    pub fn below(&mut self, limit: i32) -> i32 {
        self.0 = self.0.wrapping_mul(1664525).wrapping_add(1013904223);
        ((u64::from(self.0) * limit as u64) >> 32) as i32
    }
}

#[derive(Clone, Copy)]
pub(super) struct Rhythm {
    pub mask: u16,
    pub divisions: i64,
    compound: bool,
}

impl Rhythm {
    // Reuse the four-beat training grid without shifting the accents in other meters.
    fn position(self, slot: i64) -> usize {
        let s = slot as usize;
        match self.divisions {
            12 if self.compound => (s / 6) * 8 + [0, 1, 2, 3, 5, 6][s % 6],
            10 | 14 => (s * 2) % 16,
            9 | 15 if self.compound => ((s / 3) * 4 + s % 3) % 16,
            _ => s,
        }
    }

    pub fn hits(self, bar: i64) -> impl Iterator<Item = (i64, i64, usize)> {
        let mut pending = self.mask;
        std::iter::from_fn(move || {
            if pending == 0 {
                return None;
            }
            let slot = i64::from(pending.trailing_zeros());
            pending &= pending - 1;
            let next = i64::from(pending.trailing_zeros()).min(self.divisions);
            let start = slot * bar / self.divisions;
            Some((
                start,
                next * bar / self.divisions - start,
                self.position(slot),
            ))
        })
    }
}

fn bucket(n: u32) -> usize {
    match n {
        0..=3 => 0,
        4..=6 => 1,
        _ => 2,
    }
}

// Densities are in tenths of an onset per common-time bar. Retain both
// the recent direction and the learned conditional mean, not just a loop.
fn density(recipe: Recipe, i: usize, last: bool, history: [u16; 2], dice: &mut Dice) -> i32 {
    let [wild, gravity, movement] = recipe.amounts();
    let base = match recipe.feel {
        Feel::Space => 10 + movement * 3 / 10,
        Feel::Answer => 14 + movement * 5 / 10,
        Feel::Tension => {
            20 + movement * 6 / 10 + if last && i > 0 { -12 } else { [0, 6, 18, 0][i] }
        }
    };
    let mut target = base;
    if i > 0 {
        let b = history[1].count_ones();
        let a = if i == 1 { b } else { history[0].count_ones() };
        let expected = i32::from(weights::NEXT[bucket(a)][bucket(b)]);
        let trend = (b as i32 - a as i32).clamp(-2, 2);
        let memory = ((a + 2 * b) as i32 * 10 / 3 + expected) / 2 + trend * 2;
        target += (memory - base) * (18 + gravity / 3) / 100;
    }
    let spread = 3 + wild / 7;
    (target + dice.below(2 * spread + 1) - spread).clamp(10, 96)
}

pub(super) fn plan(
    recipe: Recipe,
    meter: Meter,
    melody: &Pattern,
    i: usize,
    last: bool,
    history: [u16; 2],
    dice: &mut Dice,
) -> Rhythm {
    let bar = meter.ticks_per_bar();
    let origin = bar * i as i64;
    let [wild, gravity, _] = recipe.amounts();
    // Preserve ternary and odd meters instead of forcing four equal beats.
    let mut divisions = i64::from(meter.numerator());
    while divisions < 9 {
        divisions *= 2;
    }
    divisions = divisions.min(16);
    let available =
        (((melody.length().0 - origin) * divisions + bar - 1) / bar).clamp(1, divisions);
    let target = density(recipe, i, last, history, dice);
    let count = ((i64::from(target) * available + 80) / 160).clamp(1, available);
    let mut attacks = 0_u16;
    let mut occupied = 0_u16;
    for n in melody.notes() {
        let start = n.start.0 - origin;
        if start >= bar {
            break;
        }
        let end = start + n.duration.0;
        if end <= 0 {
            continue;
        }
        let a = ((start * divisions + bar / 2).div_euclid(bar)).clamp(-1, divisions);
        if a >= 0 && a < divisions && start >= 0 {
            attacks |= 1 << a;
        }
        let l = start.max(0) * divisions / bar;
        let r = (end.min(bar) * divisions + bar - 1) / bar;
        occupied |= (((1u32 << r) - 1) ^ ((1u32 << l) - 1)) as u16;
    }
    let grid = Rhythm {
        mask: 0,
        divisions,
        compound: meter.denominator() >= 8 && meter.numerator() >= 6 && meter.numerator() % 3 == 0,
    };
    let mut scores = [0_i32; 16];
    for s in 0..available {
        let pos = grid.position(s);
        let bit = 1 << s;
        let lead = attacks & bit != 0;
        let previous = history[1] & bit != 0;
        let returning = history[0] & bit != 0;
        let weight = i32::from(weights::HIT[lead as usize][pos]);
        let mut score = weight * (120 - wild) + wild * 32;
        if s == 0 {
            score += match recipe.feel {
                Feel::Answer => 0,
                Feel::Space => 1000,
                _ => 1800,
            };
        }
        if previous || returning {
            let pull = if returning && previous {
                8
            } else if returning {
                5
            } else {
                3
            };
            score += score * gravity * pull / 100;
        }
        if recipe.feel == Feel::Answer {
            if lead {
                score /= 10;
            } else if occupied & bit != 0 {
                score /= 3;
            }
        }
        scores[s as usize] = score.max(1);
    }
    let mut mask = 0u16;
    for _ in 0..count {
        let mut draw = dice.below(scores.iter().sum());
        for s in 0..available as usize {
            draw -= scores[s];
            if draw < 0 {
                mask |= 1 << s;
                scores[s] = 0;
                // Keep space between hits unless the user wants bursts.
                for near in [s.wrapping_sub(1), s + 1] {
                    if let Some(w) = scores.get_mut(near) {
                        *w = (*w * (20 + wild / 2) / 100).max(i32::from(*w > 0));
                    }
                }
                break;
            }
        }
    }
    Rhythm { mask, ..grid }
}
