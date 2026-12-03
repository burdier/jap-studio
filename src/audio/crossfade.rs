//! Crossfade gain ramps shared by playback, export, and peak metering.
use super::AudioClip;
use elevate::musical::clip::ClipId;
use std::collections::HashMap;

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Ramp {
    Cross(LinkRamp),
    Edge {
        start: f64,
        scale: f64,
        tension: f32,
        outgoing: bool,
    },
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) struct LinkRamp {
    active: (u64, u64),
    first: u64,
    last: u64,
    pivot: u64,
    left_scale: f32,
    right_scale: f32,
    incoming: bool,
    returns: bool,
}

impl Ramp {
    pub fn gain(&self, frame: u64) -> f32 {
        match *self {
            Self::Cross(curve) => curve.gain(frame),
            Self::Edge {
                start,
                scale,
                tension,
                outgoing,
            } => {
                let t = ((frame as f64 - start) * scale) as f32;
                elevate::musical::sample_edit::ClipFade::curve(
                    if outgoing { 1. - t } else { t },
                    tension,
                )
            }
        }
    }
}
impl LinkRamp {
    pub fn gain(&self, frame: u64) -> f32 {
        if frame < self.active.0
            || frame >= self.active.1
            || frame < self.first
            || frame > self.last
        {
            return 1.;
        }
        let x = if self.returns {
            if frame <= self.pivot {
                (frame - self.first) as f32 * self.left_scale
            } else {
                (self.last - frame) as f32 * self.right_scale
            }
        } else if frame <= self.pivot {
            0.5 * (frame - self.first) as f32 * self.left_scale
        } else {
            1. - 0.5 * (self.last - frame) as f32 * self.right_scale
        };
        if self.incoming { x } else { 1. - x }
    }
}

pub(crate) fn prepare<'a>(
    clips: impl Iterator<Item = &'a AudioClip> + Clone,
    rate: u32,
    bpm: f64,
) -> HashMap<ClipId, Vec<Ramp>> {
    let mut result = HashMap::<ClipId, Vec<Ramp>>::new();
    let rate_f = f64::from(rate);
    for clip in clips.clone().filter(|clip| !clip.props.muted) {
        let origin =
            (clip.start_beat * 60. / bpm * rate_f).round() - (clip.trim_start * rate_f).round();
        for (side, fade) in clip
            .processing
            .edit
            .fades
            .into_iter()
            .enumerate()
            .filter(|(_, f)| f.active())
        {
            let first = (fade.start_us as f64 * rate_f / 1e6).round();
            let last = (fade.end_us as f64 * rate_f / 1e6).round() - 1.;
            result.entry(clip.id).or_default().push(Ramp::Edge {
                start: origin + first,
                scale: 1. / (last - first).max(1.),
                tension: fade.tension(),
                outgoing: side == 1,
            });
        }
    }
    if !clips.clone().any(|c| c.processing.edit.crossfade.is_some()) {
        return result;
    }
    let span = |c: &AudioClip| {
        let start = (c.start_beat / (bpm / 60.) * f64::from(rate)).round() as u64;
        (
            start,
            start.saturating_add((c.length_seconds() * f64::from(rate)).round() as u64),
        )
    };
    let mut families = HashMap::<_, Vec<&AudioClip>>::new();
    for c in clips.clone().filter(|c| !c.props.muted) {
        families
            .entry((c.track, c.crossfade_root()))
            .or_default()
            .push(c);
    }
    // Only pieces that remain contiguous in both the arrangement and the source join the curve.
    let mut extents = HashMap::new();
    for pieces in families.values_mut() {
        pieces.sort_unstable_by_key(|c| (span(c).0, c.id.value()));
        let mut run = 0;
        for end in 1..=pieces.len() {
            if let Some(next) = pieces.get(end) {
                let prev = pieces[end - 1];
                if span(prev).1.abs_diff(span(next).0) <= 1
                    && ((prev.trim_start + prev.length_seconds() - next.trim_start)
                        * f64::from(rate))
                    .abs()
                        <= 1.
                {
                    continue;
                }
            }
            let extent = (span(pieces[run]).0, span(pieces[end - 1]).1);
            for c in &pieces[run..end] {
                extents.insert(c.id, extent);
            }
            run = end;
        }
    }
    for to in clips.filter(|c| !c.props.muted) {
        let Some(link) = to.processing.edit.crossfade else {
            continue;
        };
        let Some(sources) = families.get(&(to.track, link.from)) else {
            continue;
        };
        let b = extents[&to.id];
        let t = span(to);
        for from in sources {
            if from.id == to.id {
                continue;
            }
            let f = span(from);
            let active = (f.0.max(t.0), f.1.min(t.1));
            if active.0 >= active.1 {
                continue;
            }
            let a = extents[&from.id];
            let first = a.0.max(b.0);
            let Some(last) = a.1.min(b.1).checked_sub(1) else {
                continue;
            };
            if last.saturating_sub(first) < 2 {
                continue;
            }
            let pivot = first
                + (((last - first) as f64 * f64::from(link.center) / 100.).round() as u64)
                    .clamp(1, last - first - 1);
            let reverse = a > b;
            let returns = if reverse { b.1 > a.1 } else { a.1 > b.1 };
            let ramp = LinkRamp {
                active,
                first,
                last,
                pivot,
                left_scale: 1. / (pivot - first) as f32,
                right_scale: 1. / (last - pivot) as f32,
                incoming: reverse,
                returns,
            };
            result.entry(from.id).or_default().push(Ramp::Cross(ramp));
            result.entry(to.id).or_default().push(Ramp::Cross(LinkRamp {
                incoming: !reverse,
                ..ramp
            }));
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::AudioFile;
    use elevate::musical::{
        clip::ClipProps,
        sample_edit::{ClipFade, Crossfade},
    };
    use std::sync::Arc;

    fn make_clip(id_seed: u64, start_beat: f64, trim_start: f64, secs: f64) -> AudioClip {
        let rate = 1000u32;
        let frames = vec![[1.0_f32, 1.0_f32]; ((trim_start + secs + 1.0) * 1000.0) as usize];
        AudioClip {
            id: ClipId::restore(id_seed).unwrap(),
            file: Arc::new(AudioFile {
                name: format!("c{id_seed}"),
                source_path: None,
                sample_rate: rate,
                frames,
                peaks: vec![],
                max_peak: 1.0,
            }),
            source_path_override: None,
            name: format!("c{id_seed}"),
            track: 0,
            start_beat,
            trim_start,
            trim_len: Some(secs),
            props: ClipProps::default(),
            processing: Default::default(),
        }
    }

    #[test]
    fn edge_fade_in_and_out_attenuate_trimmed_clip_accurately() {
        // 120 BPM => 1 beat = 0.5 s = 500 frames @ 1000 Hz.
        // Clip starts at beat 2 (frame 1000), trim_start = 0.25 s (250_000 us), duration = 1.0 s (1000 frames).
        let mut clip = make_clip(10, 2.0, 0.25, 1.0);
        clip.processing.edit.fades = [
            ClipFade {
                start_us: 250_000,
                end_us: 450_000, // 200 ms fade in
                bend: 0,
            },
            ClipFade {
                start_us: 1_050_000,
                end_us: 1_250_000, // 200 ms fade out
                bend: 0,
            },
        ];
        let map = prepare([&clip].into_iter(), 1000, 120.0);
        let ramps = &map[&clip.id];
        assert_eq!(ramps.len(), 2);
        let gain_at = |frame: u64| ramps.iter().fold(1.0_f32, |g, r| g * r.gain(frame));
        assert!(gain_at(1000) < 0.01, "start should begin at 0");
        assert!((gain_at(1100) - 0.5).abs() < 0.02, "mid fade-in ~0.5");
        assert!(
            (gain_at(1500) - 1.0).abs() < 0.001,
            "body without attenuation"
        );
        assert!((gain_at(1900) - 0.5).abs() < 0.02, "mid fade-out ~0.5");
        assert!(gain_at(1999) < 0.01, "end should reach 0");
    }

    #[test]
    fn crossfade_ramps_sum_to_unity_across_overlap() {
        let a = make_clip(1, 0.0, 0.0, 2.0); // frames 0..2000
        let mut b = make_clip(2, 2.0, 0.0, 2.0); // frames 1000..3000 (overlap 1000..2000)
        b.processing.edit.crossfade = Some(Crossfade {
            from: a.id,
            center: 50,
        });
        let map = prepare([&a, &b].into_iter(), 1000, 120.0);
        let ra = &map[&a.id];
        let rb = &map[&b.id];
        for frame in [1000_u64, 1250, 1500, 1750, 1999] {
            let ga = ra.iter().fold(1.0_f32, |g, r| g * r.gain(frame));
            let gb = rb.iter().fold(1.0_f32, |g, r| g * r.gain(frame));
            assert!(
                (ga + gb - 1.0).abs() < 0.02,
                "at frame {frame}: ga={ga}, gb={gb} must sum to 1.0"
            );
        }
    }
}
