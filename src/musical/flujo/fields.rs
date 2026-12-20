//! Native port of FlujoModel.predict(notes, meters, "fields"). All time units
//! here are quarter notes. Keep the exact JS feature order and f32 rounding.
use super::{Input, Prediction};
use crate::musical::time::{Meter, PPQ};
use std::sync::OnceLock;

#[derive(Clone, Copy)]
struct Node {
    feature: i8,
    left: i16,
    right: i16,
    cut: f64,
    value: f64,
}
struct Forest {
    roots: Vec<usize>,
    nodes: Vec<Node>,
}
impl Forest {
    fn load() -> Self {
        // Preorder trees, 21 bytes per node: signed feature (-1 = leaf),
        // two relative i16 child indices, f64 threshold and f64 node value.
        let mut roots = Vec::new();
        let mut nodes = Vec::new();
        let mut last = 0;
        for b in include_bytes!("../../../assets/flujo14/fields.bin").chunks_exact(21) {
            let i = nodes.len();
            if i == last {
                roots.push(i);
                last += 1;
            }
            let node = Node {
                feature: b[0] as i8,
                left: i16::from_le_bytes([b[1], b[2]]),
                right: i16::from_le_bytes([b[3], b[4]]),
                cut: f64::from_le_bytes(b[5..13].try_into().unwrap()),
                value: f64::from_le_bytes(b[13..21].try_into().unwrap()),
            };
            if node.feature >= 0 {
                last = last.max(i + node.right.max(node.left) as usize + 1);
            }
            nodes.push(node);
        }
        assert_eq!(roots.len(), 300);
        Self { roots, nodes }
    }
    fn run(&self, row: &[f64; 120]) -> ([f64; 4], f64) {
        let row = row.map(|v| v as f32);
        let mut z = [0.; 4];
        let mut pred = 0.;
        for &root in &self.roots {
            let mut k = root;
            loop {
                let n = self.nodes[k];
                if n.feature < 0 {
                    pred += n.value;
                    break;
                }
                let j = n.feature as usize;
                k += (if f64::from(row[j]) <= n.cut {
                    n.left
                } else {
                    n.right
                }) as usize;
                let category = match j {
                    0..72 if j % 8 < 4 => 2,
                    0..72 | 76..84 => 0,
                    72..76 | 89..92 => 2,
                    92..104 => 3,
                    _ => 1,
                };
                z[category] += self.nodes[k].value - n.value;
            }
        }
        (z, pred)
    }
}
fn log(x: f64) -> f64 {
    x.clamp(1. / 64., 16.).log2()
}
fn sd(values: impl Iterator<Item = f64>) -> f64 {
    let (mut s, mut z, mut n) = (0., 0., 0.);
    for v in values {
        s += v;
        z += v * v;
        n += 1.;
    }
    if n == 0. {
        return 0.;
    }
    (z / n - (s / n).powi(2)).max(0.).sqrt()
}
fn spread(x: [f64; 5]) -> f64 {
    let avg = [
        11.724960900641776,
        0.5053733382374048,
        10.976922437951371,
        0.5845560097714534,
        0.7069347850172907,
    ];
    let dev = [
        1.910797840319934,
        0.1654558243284389,
        2.0780329526199406,
        0.3119654265794086,
        0.16272498562721582,
    ];
    let coef = [
        0.8296278362990227,
        0.514691542897992,
        0.12377843760333956,
        0.9436845758944473,
        1.049857015664476,
    ];
    let mut target = 14.673895538267868;
    for j in 0..5 {
        target += coef[j] * ((x[j] - avg[j]) / dev[j]).clamp(-3., 3.);
    }
    target.clamp(9.659011060075738, 20.629185527973707)
}

#[derive(Clone, Copy)]
struct Note {
    t: f64,
    p: f64,
    d: f64,
    i: usize,
}
struct Group {
    l: usize,
    e: usize,
    t: f64,
    life: f64,
    short: f64,
    wide: f64,
    ld: f64,
    row: [f64; 9],
}
fn groups(a: &[Note]) -> Vec<Group> {
    let mut ends = a.iter().map(|n| n.t + n.d).collect::<Vec<_>>();
    ends.sort_by(f64::total_cmp);
    let mut groups = Vec::new();
    let mut l = 0;
    for chord in a.chunk_by(|x, y| x.t == y.t) {
        let t = chord[0].t;
        let e = l + chord.len();
        let held = l.saturating_sub(ends.partition_point(|v| *v <= t + 0.0001));
        let u = if l > 0 { t - a[l - 1].t } else { 4. };
        let v = a.get(e).map_or(4., |b| b.t - t);
        let (hi, lo) = (a[e - 1].p, a[l].p);
        let count = chord.len() as f64;
        let life = chord.iter().map(|n| n.d).fold(0., f64::max);
        let short = chord.iter().map(|n| n.d).fold(life, f64::min);
        let wide = chord.windows(2).map(|w| w[1].p - w[0].p).fold(0., f64::max);
        let ld = chord.iter().map(|n| log(n.d)).sum::<f64>() / count;
        let pcs = chord
            .iter()
            .fold(0u16, |bits, n| bits | (1 << (n.p as u8 % 12)));
        let center = chord.iter().map(|n| n.p).sum::<f64>() / count;
        let row = [
            hi,
            lo,
            center,
            log(count),
            hi - lo,
            log(life),
            -log((u + v) / 2.),
            (1. + held as f64).log2(),
            count - pcs.count_ones() as f64,
        ];
        groups.push(Group {
            l,
            e,
            t,
            life,
            short,
            wide,
            ld,
            row,
        });
        l = e;
    }
    groups
}
fn neighborhood(row: &mut [f64], note: Note, neighbors: impl Iterator<Item = Note>, dir: f64) {
    let (
        mut best,
        mut step,
        mut wait,
        mut same,
        mut nearby,
        mut above,
        mut below,
        mut leg,
        mut motion,
    ) = (100., 0., 9., 9_f64, 0., 0., 0., 8_f64, 0.);
    for b in neighbors.take(24) {
        let dt = (b.t - note.t).abs();
        if dt > 4. {
            break;
        }
        let diff = b.p - note.p;
        let dp = diff.abs();
        let w = 1. / (1. + 2. * dt);
        if dp == 0. {
            same = same.min(dt);
        } else if diff > 0. {
            above += w;
        } else {
            below += w;
        }
        if dp <= 5. {
            nearby += w;
            leg = leg.min((dt - if dir < 0. { b.d } else { note.d }).abs());
        }
        let cost = dp + 6. * dt;
        if cost < best {
            best = cost;
            step = diff * dir;
            wait = dt;
        }
        if diff != 0. {
            motion += diff.signum() * w / (1. + dp);
        }
    }
    row.copy_from_slice(&[
        log(same),
        nearby,
        above,
        below,
        motion,
        leg,
        step,
        log(wait),
    ]);
}

pub(super) fn analyze(input: &[Input], meters: &[(i64, Meter)]) -> Vec<Prediction> {
    static MODEL: OnceLock<Forest> = OnceLock::new();
    let model = MODEL.get_or_init(Forest::load);
    let mut result = vec![Prediction::default(); input.len()];
    let mut a = input
        .iter()
        .enumerate()
        .filter(|(_, v)| !v.muted)
        .map(|(i, v)| Note {
            t: v.tick as f64 / PPQ as f64,
            p: v.pitch as f64,
            d: v.duration as f64 / PPQ as f64,
            i,
        })
        .collect::<Vec<_>>();
    if a.is_empty() {
        return result;
    }
    a.sort_by_key(|n| (input[n.i].tick, input[n.i].pitch, input[n.i].duration));
    let gs = groups(&a);
    let n = a.len() as f64;
    let m = gs.len();
    let mut prefix = vec![[0.; 9]; m + 1];
    for (j, g) in gs.iter().enumerate() {
        for h in 0..9 {
            prefix[j + 1][h] = prefix[j][h] + g.row[h];
        }
    }
    let mean = |h: usize, l: usize, r: usize| (prefix[r][h] - prefix[l][h]) / (r - l) as f64;
    let pitch_avg = a.iter().map(|n| n.p).sum::<f64>() / n;
    let target = spread([
        sd(a.iter().map(|n| n.p)),
        gs.iter().filter(|g| g.e - g.l > 1).count() as f64 / m as f64,
        sd(gs.iter().map(|g| g.row[4])),
        sd(gs.windows(2).map(|w| log(w[1].t - w[0].t))),
        sd(gs.iter().map(|g| g.row[3])),
    ]);
    let mut av = [0.; 4];
    let mut center = 0.;
    let mut scores = Vec::with_capacity(a.len());
    let mut row = [0.; 120];
    let mut met = 0;
    for (j, g) in gs.iter().enumerate() {
        let (l, e, t) = (g.l, g.e, g.t);
        let prev = &gs[j.saturating_sub(1)];
        let next = &gs[(j + 1).min(m - 1)];
        let u = if j == 0 { 4. } else { t - prev.t };
        let v = if j + 1 == m { 4. } else { next.t - t };
        let [(sl, sr), (pl, pr), (rl, rr)] = [0.5, 3., 12.].map(|radius| {
            (
                gs.partition_point(|b| b.t < t - radius - 0.0001),
                gs.partition_point(|b| b.t <= t + radius + 0.0001),
            )
        });
        for h in 0..9 {
            let val = g.row[h];
            let avg = mean(h, 0, m);
            row[h * 8..h * 8 + 8].copy_from_slice(&[
                val,
                val - prev.row[h],
                next.row[h] - val,
                val - mean(h, sl, sr),
                mean(h, pl, pr) - avg,
                mean(h, rl, rr) - avg,
                val - avg,
                mean(h, j, pr) - mean(h, pl, j + 1),
            ]);
        }
        while met + 1 < meters.len() && meters[met + 1].0 <= input[a[l].i].tick {
            met += 1;
        }
        let (start, meter) = meters[met];
        let num = meter.numerator();
        let den = meter.denominator();
        let pulse = if num >= 6 && num % 3 == 0 && den == 8 {
            3.
        } else {
            1.
        } * 4.
            / den as f64;
        let elapsed = t - start as f64 / PPQ as f64;
        let pos = elapsed / pulse;
        let bar = elapsed / meter.beats_per_bar();
        let cos = |x: f64| (std::f64::consts::TAU * x).cos();
        row[72..84].copy_from_slice(&[
            log(u),
            log(v),
            log(a[e - 1].d),
            log(a[l].d),
            (t - gs[0].t).min(12.),
            (gs[m - 1].t - t).min(12.),
            cos(pos),
            cos(2. * pos),
            cos(bar),
            cos(2. * bar),
            (pr - pl) as f64,
            ((pr - j) as f64 / (j + 1 - pl) as f64).log2(),
        ]);
        let [hi, lo, cen, _, span, ..] = g.row;
        for i in l..e {
            let Note {
                p, d, i: original, ..
            } = a[i];
            let lower = if i > l { p - a[i - 1].p } else { 36. };
            let upper = if i + 1 < e { a[i + 1].p - p } else { 36. };
            row[84..104].copy_from_slice(&[
                p,
                p - pitch_avg,
                p - mean(2, pl, pr),
                p - mean(0, pl, pr),
                p - mean(1, pl, pr),
                log(d),
                log(d) - mean(5, 0, m),
                log(d / v),
                (i - l) as f64,
                (e - i - 1) as f64,
                p - cen,
                hi - p,
                p - lo,
                upper,
                lower,
                g.wide,
                (p - lo) / span.max(1.),
                log(d / g.life),
                log(d / g.short),
                log(d) - g.ld,
            ]);
            neighborhood(&mut row[104..112], a[i], a[..l].iter().rev().copied(), -1.);
            neighborhood(&mut row[112..120], a[i], a[e..].iter().copied(), 1.);
            let (z, pred) = model.run(&row);
            for k in 0..4 {
                av[k] += z[k] / n;
            }
            center += pred / n;
            scores.push(pred);
            let role = if l + 1 == e {
                0
            } else if i == l {
                1
            } else if i + 1 == e {
                3
            } else {
                2
            };
            result[original] = Prediction {
                parts: z,
                margin: 0,
                role,
            };
        }
    }
    let variance = scores.iter().map(|x| (x - center).powi(2) / n).sum::<f64>();
    let gain = (target / variance.sqrt().max(1e-7)).clamp(0.65, 2.5);
    for (note, score) in a.iter().zip(scores) {
        let z = &mut result[note.i];
        for (v, avg) in z.parts.iter_mut().zip(av) {
            *v = (*v - avg) * gain;
        }
        let vel = (64. + (score - center) * gain).round().clamp(1., 127.) as u8;
        z.margin = MARGINS[z.role * 6
            + usize::from((vel.abs_diff(64) / 8).min(2)) * 2
            + usize::from(note.d >= 1.)];
    }
    result
}
// 75th percentile of absolute centered residuals in the validation split.
// Attack position × predicted contrast × duration. See docs/FLUJO14.md.
const MARGINS: [u8; 24] = [
    12, 18, 13, 17, 15, 19, 15, 18, 16, 17, 17, 17, 17, 19, 17, 18, 17, 17, 14, 16, 14, 17, 17, 18,
];
