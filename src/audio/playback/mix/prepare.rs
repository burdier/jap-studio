//! Build routing, resources and worker pools outside the render callback.
use super::*;
impl Mix {
    pub fn prepare(
        inputs: Vec<TrackInput>,
        drums: Option<DrumInput>,
        rate: u32,
        bpm: f64,
        meter: Meter,
    ) -> Result<Self, String> {
        Self::prepare_sources(inputs, drums, rate, bpm, meter, None, None, false)
    }
    pub(in crate::audio::playback) fn prepare_graph(
        inputs: Vec<TrackInput>,
        drums: Option<DrumInput>,
        rate: u32,
        bpm: f64,
        meter: Meter,
        previous: Option<&graph::Previous>,
    ) -> Result<Self, String> {
        Self::prepare_sources(inputs, drums, rate, bpm, meter, previous, None, true)
    }

    pub(in crate::audio::playback) fn prepare_sources(
        inputs: Vec<TrackInput>,
        drums: Option<DrumInput>,
        rate: u32,
        bpm: f64,
        meter: Meter,
        previous: Option<&graph::Previous>,
        cache: Option<&PlaybackCache>,
        live: bool,
    ) -> Result<Self, String> {
        if (previous.is_none() && inputs.is_empty() && drums.is_none())
            || inputs.len() > MAX_TRACKS
            || inputs.iter().map(|t| t.clips.len()).sum::<usize>() > 4096
        {
            return Err(
                "Mix requires at least one source, up to 256 tracks, and 4096 clips".into(),
            );
        }
        let timing = TransportContext::new(0, rate, bpm, meter, None)?;
        let score = Arc::new(score::Score::prepare(
            &inputs,
            rate,
            bpm,
            previous.map(|p| p.score.as_ref()),
            cache,
        )?);
        let spec = ProcessSpec::new(rate as f64).map_err(|e| e.to_string())?;
        let mut tracks = Vec::with_capacity(inputs.len());
        let mut vsts = Vec::new();
        let end = score.end;
        let latencies: Vec<_> = inputs.iter().map(TrackInput::rack_latency).collect();
        let parents = track_parents(&inputs)?;
        let delays = match previous {
            Some(old) => old.delays.read(|prior| {
                MasterDelays::prepare(&latencies, &parents, Some(prior), |i| {
                    old.tracks.get(&inputs[i].id).map(|(index, _)| *index)
                })
            }),
            None => MasterDelays::prepare(&latencies, &parents, None, Some),
        }?;
        let delays = Arc::new(Publication::new(delays));
        let mut group_audio = vec![None; inputs.len()];
        for &parent in parents.iter().flatten() {
            group_audio[parent].get_or_insert_with(|| Box::new([[0.; 2]; 256]));
        }
        let id_to_index: std::collections::HashMap<TrackId, usize> = inputs
            .iter()
            .enumerate()
            .map(|(index, track)| (track.id, index))
            .collect();
        let is_return_flags: Vec<bool> = inputs.iter().map(|track| track.is_return).collect();
        let mut return_audio = vec![None; inputs.len()];
        let mut leaf_order = Vec::with_capacity(inputs.len());
        let mut group_order = Vec::new();
        let mut return_order = Vec::new();
        for index in 0..inputs.len() {
            if is_return_flags[index] {
                return_audio[index] = Some(Box::new([[0.; 2]; 256]));
                return_order.push(index);
            } else if group_audio[index].is_some() {
                group_order.push(index);
            } else {
                leaf_order.push(index);
            }
        }
        for ((input, latency), parent) in inputs.into_iter().zip(latencies).zip(parents) {
            if let Some(source) = &input.midi
                && let VoiceSource::Vst(shared) = &source.source
            {
                if vsts.iter().any(|other| Arc::ptr_eq(other, shared)) {
                    return Err("A single VST3 instance cannot feed two tracks at once".into());
                }
                vsts.push(shared.clone());
            }
            if input
                .rack
                .as_ref()
                .is_some_and(|rack| rack.rate != 0 && rack.rate != rate)
            {
                return Err(
                    "Output sample rate changed; reload the VST3 effects before playing".into(),
                );
            }
            let resolved_sends: Vec<(usize, f32)> = if input.is_return {
                Vec::new()
            } else {
                input
                    .sends
                    .iter()
                    .filter_map(|&(target, gain)| {
                        if !gain.is_finite() || gain <= 0.0 || target == input.id {
                            return None;
                        }
                        let &dest = id_to_index.get(&target)?;
                        is_return_flags
                            .get(dest)
                            .copied()
                            .filter(|&is_ret| is_ret)
                            .map(|_| (dest, gain.clamp(0.0, 2.0)))
                    })
                    .collect()
            };
            let has_ext_env = input.automation.modulation.has_external_env_source();
            let prior = previous.and_then(|p| p.tracks.get(&input.id));
            let instrument = input.midi.as_ref().map(|m| m.instrument);
            let source = input.midi.as_ref().map(|m| graph::Source::of(&m.source));
            let (midi, parallel_safe) = match (input.midi, prior) {
                (Some(_), Some((_, old)))
                    if old.instrument == instrument && old.source == source =>
                {
                    (None, old.parallel_safe)
                }
                (Some(m), _) => {
                    let voice = PreparedArrangementVoice::prepare_for_mix(
                        m.instrument,
                        m.source,
                        rate,
                        live,
                    )?;
                    let parallel = voice.parallel_safe();
                    (Some(voice), parallel)
                }
                (None, _) => (None, true),
            };
            let lfo_trace = match &midi {
                Some(v) => v.lfo_trace(),
                None => prior
                    .filter(|(_, old)| old.instrument == instrument && old.source == source)
                    .and_then(|(_, old)| old.lfo_trace.clone()),
            };
            let control = Arc::new(TrackControl {
                lfo_trace,
                source,
                parallel_safe,
                id: input.id,
                parent,
                is_return: input.is_return,
                sends: Publication::new(resolved_sends),
                source_audible: AtomicBool::new(input.source_audible),
                audible: AtomicBool::new(input.audible),
                rack_latency: AtomicU64::new(latency),
                instrument,
                gain: AtomicU32::new(input.gain.to_bits()),
                peak: AtomicU32::new(0),
                peak_l: AtomicU32::new(0),
                peak_r: AtomicU32::new(0),
                rms_l: AtomicU32::new(0),
                rms_r: AtomicU32::new(0),
                peak_hold: AtomicU32::new(0),
                pan: StereoPan::new(input.pan),
                fx: crate::audio::fx_gain::FxGain::for_track(
                    input.fx_gain,
                    prior.map(|(_, old)| &old.fx),
                ),
                automation: Publication::new(input.automation),
                has_external_env: AtomicBool::new(has_ext_env),
                env_meters: std::array::from_fn(|_| {
                    (AtomicU32::new(0), AtomicU32::new(0), AtomicU32::new(0))
                }),
            });
            control.fx.set_rack(input.rack, rate);
            let volume = Volume::with_gain(spec, input.gain).map_err(|e| e.to_string())?;
            let fx = control.fx.prepare();
            tracks.push(PreparedTrack {
                previous: prior.map(|(index, _)| *index),
                midi,
                retirement: Retirement::default(),
                control,
                volume,
                fx,
                env_state: TrackEnvState::default(),
                bus: Box::new([[0.; 2]; 256]),
                rendered_frames: 0,
            });
        }
        let mut leaf_parallel = Vec::with_capacity(leaf_order.len());
        let mut leaf_serial = Vec::new();
        for &index in &leaf_order {
            if tracks[index].control.parallel_safe {
                leaf_parallel.push(index);
            } else {
                leaf_serial.push(index);
            }
        }
        let pool = crate::audio::playback::pool::AudioPool::new(
            leaf_parallel
                .len()
                .max(group_order.len())
                .max(return_order.len()),
            live,
        );
        let (drums, drum_io) = match drums {
            Some(input) => {
                let (prepared, live, previews) = PreparedDrums::prepare(input, rate, bpm)?;
                (Some(prepared), Some((live, previews)))
            }
            None => (None, None),
        };
        let sidechain_buses: Vec<(TrackId, Box<[StereoFrame; 256]>)> = tracks
            .iter()
            .map(|t| (t.control.id, Box::new([[0.; 2]; 256])))
            .collect();
        let drum_bus = Box::new([[0.; 2]; 256]);
        Ok(Self {
            delays,
            tracks,
            vsts,
            leaf_order,
            leaf_parallel,
            leaf_serial,
            group_order,
            return_order,
            pool,
            group_audio,
            return_audio,
            sidechain_buses,
            drum_bus,
            drums,
            drum_io,
            end,
            score,
            timing,
            stopped_at: None,
            peak_decay: 1.0 / (0.24 * rate as f32),
        })
    }
}
