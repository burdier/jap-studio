//! Worker owning the snapshot, C instances, and files. Output memory is bounded per block.
use super::{
    ExportJob, LoudnessSummary, Report, Snapshot, Stem, StemBuffers,
    files::{Batch, track_name},
    lame,
    mastering::{self, ExportMeter, TruePeakLimiter},
    render, sndfile,
    stage::{self, StageFile},
};
use elevate::export::{ExportOptions, Format, Target};
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicU32, Ordering},
    mpsc,
};

enum Encoder {
    Pcm(sndfile::Writer),
    Mp3(lame::Writer),
}
impl Encoder {
    fn write(&mut self, samples: &[f32]) -> Result<(), String> {
        match self {
            Self::Pcm(w) => w.write(samples),
            Self::Mp3(w) => w.write(samples),
        }
    }
    fn finish(self) -> Result<(), String> {
        match self {
            Self::Pcm(w) => w.finish(),
            Self::Mp3(w) => w.finish(),
        }
    }
}

pub(crate) fn start(
    mut snapshot: Snapshot,
    options: ExportOptions,
    plugins: super::Plugins,
) -> Result<ExportJob, String> {
    options.validate()?;
    let (sender, result) = mpsc::channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let progress = Arc::new(AtomicU32::new(0));
    let (worker_cancel, worker_progress) = (cancel.clone(), progress.clone());
    std::thread::Builder::new()
        .name("hay-export".into())
        .spawn(move || {
            let result = plugins
                .prepare(
                    &mut snapshot.inputs,
                    &mut snapshot.master_rack,
                    options.sample_rate,
                    &worker_cancel,
                )
                .and_then(|()| run(snapshot, options, &worker_cancel, &worker_progress));
            let _ = sender.send(result);
        })
        .map_err(|e| e.to_string())?;
    Ok(ExportJob {
        result,
        cancel,
        progress,
    })
}

pub(super) fn run(
    mut snapshot: Snapshot,
    options: ExportOptions,
    cancel: &AtomicBool,
    progress: &AtomicU32,
) -> Result<Report, String> {
    options.validate()?;
    if options.tracks.iter().any(|&i| i >= snapshot.tracks.len()) {
        return Err("Track selection out of range".into());
    }
    if cancel.load(Ordering::Relaxed) {
        return Err("Export cancelled".into());
    }
    let includes = |id| {
        snapshot
            .tracks
            .iter()
            .position(|(track, _)| *track == id)
            .is_some_and(|i| options.includes_track(i))
    };
    let buses: std::collections::HashSet<_> = snapshot
        .inputs
        .iter()
        .filter(|input| includes(input.id))
        .filter_map(|input| input.parent)
        .collect();
    snapshot
        .inputs
        .retain(|input| includes(input.id) || buses.contains(&input.id));
    crate::audio::apply_preplay(&mut snapshot.inputs)?;
    let mut targets = Vec::new();
    for (i, (id, name)) in snapshot.tracks.iter().enumerate() {
        if snapshot.inputs.iter().any(|t| {
            (t.id == *id || (options.tracks.contains(&i) && t.parent == Some(*id)))
                && (!t.clips.is_empty()
                    || t.midi.as_ref().is_some_and(|m| {
                        !m.clips.is_empty() || m.hilo.as_ref().is_some_and(|h| !h.clips.is_empty())
                    }))
        }) {
            targets.push((
                format!("{}-{:02}-{}", options.name, i + 1, track_name(name)),
                Some(Stem::Track(*id)),
            ));
        }
    }
    if let Some(drums) = &snapshot.drums
        && let Some(score) = &drums.score
    {
        for (i, piece) in drums.kit.pieces.iter().enumerate() {
            if score
                .pattern
                .notes()
                .iter()
                .any(|n| n.instrument == piece.id)
            {
                targets.push((
                    format!(
                        "{}-Drums-{:02}-{}",
                        options.name,
                        i + 1,
                        track_name(&piece.name)
                    ),
                    Some(Stem::Drum(piece.id)),
                ));
            }
        }
    }
    if targets.is_empty() {
        return Err("No audio or MIDI content in the selected tracks".into());
    }
    if options.target == Target::Master {
        targets.clear();
        targets.push((options.name.clone(), None));
    }
    let mut taps: StemBuffers = targets
        .iter()
        .filter_map(|(_, id)| id.map(|id| (id, [[0.; 2]; 256])))
        .collect();
    let mut batch = Batch::new();
    let mut outputs = Vec::new();
    // Validate all destinations and codecs before rendering or publishing any file.
    for (name, _) in &targets {
        let mut encoders = Vec::new();
        for &format in &options.formats {
            let path = options
                .directory
                .join(format!("{name}.{}", format.extension()));
            let file = batch.create(&path)?;
            encoders.push(if format == Format::Mp3 {
                Encoder::Mp3(lame::Writer::new(file, &options)?)
            } else {
                Encoder::Pcm(sndfile::Writer::new(file, format, &options)?)
            });
        }
        outputs.push(encoders);
    }
    let channels = if options.mono { 1 } else { 2 };
    let mut overs = 0u64;
    let mut silent_outputs = Vec::new();
    let mut loudness = LoudnessSummary::default();

    if let Some(target_lufs) = options.normalize_lufs {
        // Two-pass export using a temporary raw f32 file: bounded memory even for long sessions.
        let mut stages: Vec<(StageFile, ExportMeter)> = targets
            .iter()
            .map(|_| {
                Ok((
                    StageFile::create()?,
                    ExportMeter::new(channels, options.sample_rate)?,
                ))
            })
            .collect::<Result<_, String>>()?;
        render::render(
            snapshot,
            &options,
            &mut taps,
            cancel,
            |master, taps, range, percent| {
                for ((name, id), (stage, meter)) in targets.iter().zip(&mut stages) {
                    let bus = match id {
                        Some(id) => &taps[id][..],
                        None => master,
                    };
                    let mut samples = [0.0; 1024];
                    let size = pack_frames(&bus[range.clone()], options.mono, &mut samples)
                        .map_err(|reason| format!("{name}: {reason}"))?;
                    if size > 0 {
                        meter.push_interleaved(&samples[..size])?;
                        stage.write(&samples[..size])?;
                    }
                }
                progress.store((percent * 70) / 100, Ordering::Relaxed);
                Ok(())
            },
        )?;
        let total_samples: u64 = stages
            .iter()
            .map(|(s, _)| s.total_samples())
            .sum::<u64>()
            .max(1);
        let mut processed_samples = 0u64;
        let mut byte_buf = [0u8; 4096];
        let mut chunk = Vec::with_capacity(1024);
        let mut processed = Vec::with_capacity(1024);
        for (idx, ((stage, pre_meter), encoders)) in stages.iter_mut().zip(&mut outputs).enumerate()
        {
            let gain_db =
                mastering::normalization_gain_db(pre_meter.integrated_lufs(), target_lufs);
            let pre_gain = 10.0_f32.powf((gain_db / 20.0) as f32);
            let mut post_meter = ExportMeter::new(channels, options.sample_rate)?;
            let mut limiter = options
                .true_peak_limit_db
                .map(|tp| TruePeakLimiter::new(channels, options.sample_rate, tp));
            let mut reader = stage.rewind_reader()?;
            loop {
                if cancel.load(Ordering::Relaxed) {
                    return Err("Export cancelled".into());
                }
                let read = stage::read_f32_chunk(&mut reader, &mut byte_buf, &mut chunk)?;
                if read == 0 {
                    break;
                }
                let out_slice: &[f32] = if let Some(lim) = &mut limiter {
                    lim.process_interleaved(&chunk, pre_gain, &mut processed);
                    &processed
                } else {
                    for s in &mut chunk {
                        *s *= pre_gain;
                    }
                    &chunk
                };
                emit_samples(out_slice, &mut post_meter, &mut overs, encoders)?;
                processed_samples += read as u64;
                let p2 = 70 + ((processed_samples * 30) / total_samples).min(30) as u32;
                progress.store(p2, Ordering::Relaxed);
            }
            let max_gr = if let Some(lim) = &mut limiter {
                lim.flush(&mut processed);
                emit_samples(&processed, &mut post_meter, &mut overs, encoders)?;
                lim.max_gain_reduction_db()
            } else {
                0.0
            };
            if post_meter.samples != pre_meter.samples {
                return Err(format!(
                    "{}: frame count changed during normalization",
                    targets[idx].0
                ));
            }
            if !post_meter.has_signal {
                silent_outputs.push(targets[idx].0.clone());
            }
            let summary = post_meter.summary(gain_db, max_gr);
            if idx == 0 {
                loudness = summary;
            } else {
                loudness.merge_stem(&summary);
            }
        }
    } else {
        // Single streaming pass: live EBU R128 metering and optional True Peak limiter.
        let mut pipelines: Vec<(ExportMeter, Option<TruePeakLimiter>)> = targets
            .iter()
            .map(|_| {
                Ok((
                    ExportMeter::new(channels, options.sample_rate)?,
                    options
                        .true_peak_limit_db
                        .map(|tp| TruePeakLimiter::new(channels, options.sample_rate, tp)),
                ))
            })
            .collect::<Result<_, String>>()?;
        let mut limited = Vec::with_capacity(1024);
        let mut expected_samples = 0_u64;
        render::render(
            snapshot,
            &options,
            &mut taps,
            cancel,
            |master, taps, range, percent| {
                expected_samples += (range.len() * channels) as u64;
                for (((name, id), encoders), (meter, limiter)) in
                    targets.iter().zip(&mut outputs).zip(&mut pipelines)
                {
                    let bus = match id {
                        Some(id) => &taps[id][..],
                        None => master,
                    };
                    let mut samples = [0.0; 1024];
                    let size = pack_frames(&bus[range.clone()], options.mono, &mut samples)
                        .map_err(|reason| format!("{name}: {reason}"))?;
                    if size > 0 {
                        let out_slice: &[f32] = if let Some(lim) = limiter {
                            lim.process_interleaved(&samples[..size], 1.0, &mut limited);
                            &limited
                        } else {
                            &samples[..size]
                        };
                        emit_samples(out_slice, meter, &mut overs, encoders)?;
                    }
                }
                progress.store(percent, Ordering::Relaxed);
                Ok(())
            },
        )?;
        for (idx, (encoders, (meter, limiter))) in
            outputs.iter_mut().zip(&mut pipelines).enumerate()
        {
            let max_gr = if let Some(lim) = limiter {
                lim.flush(&mut limited);
                emit_samples(&limited, meter, &mut overs, encoders)?;
                lim.max_gain_reduction_db()
            } else {
                0.0
            };
            if meter.samples != expected_samples {
                return Err(format!(
                    "{}: frame count changed during export",
                    targets[idx].0
                ));
            }
            if !meter.has_signal {
                silent_outputs.push(targets[idx].0.clone());
            }
            let summary = meter.summary(0.0, max_gr);
            if idx == 0 {
                loudness = summary;
            } else {
                loudness.merge_stem(&summary);
            }
        }
    }
    for encoders in outputs {
        for encoder in encoders {
            encoder.finish()?;
        }
    }
    if cancel.load(Ordering::Relaxed) {
        return Err("Export cancelled".into());
    }
    let paths = batch.commit()?;
    Ok(Report {
        silent_outputs,
        paths,
        overs,
        loudness,
    })
}

fn pack_frames(
    frames: &[[f32; 2]],
    mono: bool,
    samples: &mut [f32; 1024],
) -> Result<usize, &'static str> {
    if frames.len() > samples.len() / if mono { 1 } else { 2 } {
        return Err("Oversized render block");
    }
    let mut size = 0;
    for &[left, right] in frames {
        // Check before summing. Opposite runaway channels can cancel to zero in mono.
        if ![left, right]
            .into_iter()
            .all(crate::audio::safety::valid_bus_sample)
        {
            return Err("Invalid or excessive bus level before encoding");
        }
        if mono {
            samples[size] = left * 0.5 + right * 0.5;
            size += 1;
        } else {
            samples[size] = left;
            samples[size + 1] = right;
            size += 2;
        }
    }
    Ok(size)
}

fn emit_samples(
    samples: &[f32],
    meter: &mut ExportMeter,
    overs: &mut u64,
    encoders: &mut [Encoder],
) -> Result<(), String> {
    if samples.is_empty() {
        return Ok(());
    }
    meter.push_interleaved(samples)?;
    *overs += samples.iter().filter(|x| x.abs() > 1.0).count() as u64;
    for encoder in encoders.iter_mut() {
        encoder.write(samples)?;
    }
    Ok(())
}

#[test]
fn mono_does_not_conceal_broken_channels() {
    let mut pcm = [0.; 1024];
    for mono in [true, false] {
        assert!(pack_frames(&[[80., -80.]], mono, &mut pcm).is_err());
        assert!(pack_frames(&[[0., f32::NAN]], mono, &mut pcm).is_err());
        assert!(pack_frames(&[[0., 0.]; 1025], mono, &mut pcm).is_err());
        assert!(pack_frames(&[[1.25, -0.25]], mono, &mut pcm).is_ok());
    }
}
