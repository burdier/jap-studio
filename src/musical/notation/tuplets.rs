//! Only restore ratios supported by the original event boundaries.
use super::{Score, Tie, WHOLE, rhythm::Voice};
// A silent first division followed by two equal attacks (Brahms Op. 39).
pub(super) fn rest_triplet(pair: &Voice<'_>, score: &Score, cursor: i64) -> Option<(i64, i64)> {
    let (at, d) = pair[0][0].raw;
    let from = at - d;
    let end = pair[1][0].end;
    if ![80, 160, 320, 640, 1280].contains(&d)
        || from < cursor
        || from < score.first
        || (from - score.layout.pickup) % (3 * d / 2) != 0
        || end > score.end
        || end - from != 3 * d
        || pair[0][0].end != pair[1][0].start
        || (from - score.layout.pickup).div_euclid(score.meter.ticks_per_bar())
            != (end - 1 - score.layout.pickup).div_euclid(score.meter.ticks_per_bar())
        || pair.iter().enumerate().any(|(i, c)| {
            c.iter().any(|n| {
                n.raw != (at + i as i64 * d, d)
                    || n.mark.ticks != 0
                    || n.mark.tie == Tie::Split
                    || n.source.grace != 0
            })
        })
    {
        return None;
    }
    Some((from, WHOLE * 2 / (3 * d)))
}

pub(super) struct Tuplet {
    pub count: usize,
    pub normal: i64,
    pub den: i64,
    pub end: i64,
}

// Fit a complete group in raw ticks, allowing the last note to sustain
// beyond it. Editor coordinates stay on the existing display grid.
pub(super) fn tuplet(voice: &Voice<'_>, score: &Score) -> Option<Tuplet> {
    let first = voice[0][0];
    let (at, d) = first.raw;
    if first.start != at || at < score.first || d <= 0 {
        return None;
    }
    for (count, normal) in [(3usize, 2i64), (5, 4), (7, 4), (9, 8), (11, 8), (13, 8)] {
        let group = voice.get(..count)?;
        let den = (WHOLE * normal + d * count as i64 / 2) / (d * count as i64);
        if den < 2 || den > 128 || !(den as u64).is_power_of_two() {
            continue;
        }
        let span = WHOLE * normal / den;
        let end = at + span;
        let boundary = score.meters.partition_point(|&(tick, _)| tick <= at);
        let (origin, meter) = score.meters[..boundary]
            .last()
            .copied()
            .unwrap_or((score.layout.pickup, score.meter));
        let bar = meter.ticks_per_bar();
        if (at - origin) % (WHOLE / den) != 0
            || end > score.end
            || (at - origin).div_euclid(bar) != (end - 1 - origin).div_euclid(bar)
            || score
                .meters
                .get(boundary)
                .is_some_and(|&(tick, _)| tick < end)
        {
            continue;
        }
        let point = |i: usize| at + (i as i64 * span + count as i64 / 2) / count as i64;
        if group.iter().enumerate().all(|(i, c)| {
            (i == 0 || group[i - 1][0].end == c[0].start)
                && c.iter().all(|n| {
                    let finish = n.raw.0 + n.raw.1;
                    n.raw.0 == point(i)
                        && (finish == point(i + 1)
                            || (i + 1 == count
                                && finish > end
                                && n.end == finish
                                && n.mark.tie != Tie::Separate))
                        && n.mark.ticks == 0
                        && n.mark.tie != Tie::Split
                        && n.source.grace == 0
                        && (i + 1 < count || n.end >= end)
                })
        }) {
            return Some(Tuplet {
                count,
                normal,
                den,
                end,
            });
        }
    }
    None
}

pub(super) fn triplet_figure(ticks: i64) -> Option<i64> {
    matches!(ticks, 40 | 80 | 160 | 320 | 640 | 1280 | 2560).then(|| WHOLE * 2 / (ticks * 3))
}

// Accept mixed values and rests if each interval is a real triplet
// figure and their exact sum fills a binary duration.
pub(super) fn mixed(voice: &Voice<'_>, score: &Score) -> Option<(usize, i64)> {
    let at = voice[0][0].start;
    if at < score.first || at != voice[0][0].raw.0 {
        return None;
    }
    let mut cursor = at;
    for (i, c) in voice.iter().take(24).enumerate() {
        let (start, d) = c[0].raw;
        if c.iter().any(|n| {
            n.raw != (start, d)
                || n.mark.ticks != 0
                || n.mark.tie == Tie::Split
                || n.source.grace > 0
                || n.start.abs_diff(start) > 15
                || n.end.abs_diff(start + d) > 15
        }) {
            return None;
        }
        if start != cursor {
            triplet_figure(start - cursor)?;
        }
        triplet_figure(d)?;
        cursor = start + d;
        if cursor > score.end || cursor - at > 3840 {
            return None;
        }
        let next = voice.get(i + 1).map_or(score.end, |c| c[0].raw.0);
        for span in [120, 240, 480, 960, 1920, 3840] {
            let end = at + span;
            if end < cursor || end > next || end > score.end {
                continue;
            }
            if end == cursor || triplet_figure(end - cursor).is_some() {
                return Some((i + 1, end));
            }
        }
    }
    None
}
