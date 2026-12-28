//! Block-based mixing over a shared range. Pre-rolls from zero to preserve MIDI/FX state.
use super::{Snapshot, StemBuffers};
use crate::audio::playback::Mix;
use elevate::devices::{Device, utility::Utility};
use elevate::export::ExportOptions;
use elevate::{ProcessSpec, StereoFrame};
use std::sync::atomic::{AtomicBool, Ordering};

pub(super) fn frame_at(seconds: f64, rate: u32) -> Result<u64, String> {
    let frames = (seconds * rate as f64).round();
    if !frames.is_finite() || frames < 0.0 || frames >= u64::MAX as f64 {
        return Err("Export time out of range".into());
    }
    Ok(frames as u64)
}

#[derive(Clone, Copy)]
pub(super) struct RenderRange {
    pub start: u64,
    pub content_end: u64,
    pub end: u64,
}

fn range(
    snapshot: &Snapshot,
    options: &ExportOptions,
    natural_end: u64,
) -> Result<RenderRange, String> {
    let bpm = snapshot.bpm;
    if !bpm.is_finite() || bpm <= 0.0 {
        return Err("Invalid tempo".into());
    }
    let end_beat = natural_end as f64 * bpm / (60.0 * f64::from(options.sample_rate));
    let end = options
        .length_beats
        .map_or(end_beat, |length| options.start_beat + length);
    if end <= options.start_beat {
        return Err("Range contains no content; use -start and -length".into());
    }
    let start = frame_at(
        options.start_beat * 60.0 / snapshot.bpm,
        options.sample_rate,
    )?;
    let content_end = frame_at(end * 60.0 / snapshot.bpm, options.sample_rate)?;
    let end = content_end
        .checked_add(frame_at(options.tail_seconds, options.sample_rate)?)
        .ok_or("Tail out of range")?;
    if content_end <= start {
        return Err("Range is shorter than one sample".into());
    }
    Ok(RenderRange {
        start,
        content_end,
        end,
    })
}

pub(super) fn render(
    mut snapshot: Snapshot,
    options: &ExportOptions,
    taps: &mut StemBuffers,
    cancel: &AtomicBool,
    mut consume: impl FnMut(
        &[StereoFrame],
        &StemBuffers,
        std::ops::Range<usize>,
        u32,
    ) -> Result<(), String>,
) -> Result<(), String> {
    let drum_beats = snapshot
        .drums
        .as_ref()
        .and_then(|d| d.score.as_ref())
        .map_or(0.0, |s| {
            s.pattern.length().0 as f64 / elevate::musical::time::PPQ as f64
        });
    let racks: Vec<_> = snapshot
        .inputs
        .iter()
        .filter_map(|input| input.rack.clone().map(|rack| (input.id, rack)))
        .collect();
    let mut mix = Mix::prepare(
        std::mem::take(&mut snapshot.inputs),
        snapshot.drums.take(),
        options.sample_rate,
        snapshot.bpm,
        snapshot.meter,
    )?;
    let drum_io = mix.take_drum_io();
    let finite_drum_end = drum_io.as_ref().map_or(0, |(live, _)| {
        live.state
            .read(|d| if d.loops() { 0 } else { d.arrangement_end() })
    });
    // Preserve fixed selections and user-specified tails. In automatic mode
    // drain the processors without feeding them additional instrument input.
    let natural_end = mix
        .content_end()
        .saturating_sub(mix.output_latency())
        .max(finite_drum_end)
        .max(frame_at(
            drum_beats * 60.0 / snapshot.bpm,
            options.sample_rate,
        )?);
    let mut range = range(&snapshot, options, natural_end)?;
    if options.length_beats.is_none() && options.tail_seconds == 0. {
        range.end = range.end.max(mix.end.saturating_sub(mix.output_latency()));
        if options.includes_master_fx()
            && let Some(master) = &snapshot.master_rack
        {
            range.end = range
                .end
                .saturating_add(master.hay_tail(options.sample_rate, snapshot.bpm));
        }
    }
    let drain = options.length_beats.is_none() && options.tail_seconds == 0.0 && drum_io.is_some();
    let spec = ProcessSpec::new(options.sample_rate as f64).map_err(|e| e.to_string())?;
    let mut utility = Utility::new(spec).map_err(|e| e.to_string())?;
    utility
        .set_parameter(Utility::GAIN, snapshot.utility.gain)
        .map_err(|e| e.to_string())?;
    utility
        .set_bypassed(
            !options.includes_master_fx()
                || !snapshot.utility.inserted
                || snapshot.utility.bypassed,
        )
        .map_err(|e| e.to_string())?;
    utility.reset();
    let master_rack = options
        .includes_master_fx()
        .then(|| snapshot.master_rack.clone())
        .flatten();
    let master_fx_ctl = crate::audio::fx_gain::FxGain::new(if options.includes_master_fx() {
        snapshot.master_fx_gain
    } else {
        1.0
    });
    master_fx_ctl.set_rack(master_rack.clone(), options.sample_rate);
    let mut master_fx = master_fx_ctl.prepare();
    let RenderRange {
        start,
        content_end,
        end,
    } = range;
    // Print the requested *audible* range. The mix end already includes
    // track PDC. Allow the master and the last compensated sample to drain.
    let master_wait = master_rack
        .as_ref()
        .map_or(0, |rack| rack.latency_samples());
    let delay = mix.output_latency().saturating_add(master_wait);
    let start = start
        .checked_add(delay)
        .ok_or("Export start out of range")?;
    let mut end = end.checked_add(delay).ok_or("Export end out of range")?;
    let mut pending = 0u64;
    let mut align = Vec::new();
    for &stem in taps.keys() {
        let wait = master_wait.saturating_add(mix.stem_wait(stem));
        if wait == 0 {
            continue;
        }
        pending = pending.saturating_add(wait);
        if pending > 16 * 1024 * 1024 {
            return Err("Stem delay compensation exceeds available memory".into());
        }
        align.push((
            stem,
            crate::audio::effects::CompensationDelay::new(wait as usize),
        ));
    }
    let mut position = 0;
    let mut block = [[0.0; 2]; 256];
    while position < end || (drain && mix.has_drum_one_shot_tail()) {
        if cancel.load(Ordering::Relaxed) {
            return Err("Export cancelled".into());
        }
        if position == content_end {
            mix.finish_input();
        }
        let boundary = if position < content_end {
            content_end
        } else {
            if position >= end {
                position.saturating_add(256)
            } else {
                end
            }
        };
        let count = (boundary - position).min(block.len() as u64) as usize;
        let block = &mut block[..count];
        let stems = (!taps.is_empty()).then_some(&mut *taps);
        if let Some((live, _)) = &drum_io {
            live.state.read(|d| {
                mix.render_block(
                    position,
                    block,
                    None,
                    Some(d),
                    position >= content_end,
                    stems,
                )
            });
        } else {
            mix.render_block(position, block, None, None, position >= content_end, stems);
        }
        // Apply the Master FX chain only to the Master mix (individual stems stay clean).
        if options.includes_master_fx() {
            let ctx = crate::audio::vst3::TransportContext::new(
                position,
                options.sample_rate,
                snapshot.bpm,
                snapshot.meter,
                None,
            )
            .ok()
            .map(|mut c| {
                c.playing = position < content_end;
                c
            });
            master_fx.process_timed(&master_fx_ctl, block, ctx);
        }
        for (stem, line) in &align {
            if let Some(bus) = taps.get_mut(stem) {
                line.process(&mut bus[..count]);
            }
        }
        // Utility is a linear stereo gain. The same coefficient is applied to all outputs.
        let mut gains = [[1.; 2]; 256];
        utility.process(&mut gains[..count]);
        for bus in std::iter::once(&mut *block).chain(taps.values_mut().map(|s| &mut s[..count])) {
            for (frame, gain) in bus.iter_mut().zip(&gains) {
                frame[0] *= gain[0];
                frame[1] *= gain[1];
            }
        }
        if block.iter().flatten().any(|sample| !sample.is_finite()) {
            return Err("Render produced non-finite samples".into());
        }
        if mix.vsts.iter().any(|plugin| plugin.failed()) {
            return Err(format!("Instrument failed near frame {position}"));
        }
        if let Some((id, _)) = racks.iter().find(|(_, rack)| rack.failed()) {
            return Err(format!("Track {id:?} FX failed near frame {position}"));
        }
        if master_rack.as_ref().is_some_and(|rack| rack.failed()) {
            return Err(format!("Master FX failed near frame {position}"));
        }
        let skip = start.saturating_sub(position).min(count as u64) as usize;
        let progress = (100.0 * (position + count as u64) as f64 / end as f64).min(100.) as u32;
        consume(block, taps, skip..count, progress)?;
        position += count as u64;
        if delay > 0 && drain && position >= content_end && mix.has_drum_one_shot_tail() {
            end = end.max(position.saturating_add(delay).saturating_add(256));
        }
    }
    Ok(())
}
