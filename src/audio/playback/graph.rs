//! Prepare structural edits on a worker and exchange complete graphs between
//! blocks. The stream, clock, metronome and master bus outlive every graph.
use super::*;
use crate::audio::{piano::VoiceSource, vst3::SharedInstrument};
use std::sync::mpsc::{self, TryRecvError};

#[derive(PartialEq)]
pub(super) enum Source {
    Piano(std::path::PathBuf, crate::audio::piano::PianoSettings),
    Sampler(usize, Box<elevate::devices::sampler::SamplerParams>),
    Synth,
    Vst(usize),
}

impl Source {
    pub fn of(source: &VoiceSource) -> Self {
        match source {
            VoiceSource::Piano(p) => Self::Piano(p.path.clone(), p.settings),
            VoiceSource::Sampler(s) => Self::Sampler(
                Arc::as_ptr(&s.asset) as usize,
                Box::new(s.params.region_config()),
            ),
            VoiceSource::Synth(_) => Self::Synth,
            VoiceSource::Vst(v) => Self::Vst(Arc::as_ptr(v) as usize),
        }
    }
}

pub(super) struct Previous {
    pub tracks: HashMap<TrackId, (usize, Arc<TrackControl>)>,
    pub score: Arc<score::Score>,
    pub delays: Arc<Publication<mix::MasterDelays>>,
}

pub(super) struct Render {
    pub mix: Mix,
    pub edits: score::AudioEdits,
    pub retire: Arc<Publication<[bool; MAX_TRACKS]>>,
    pub drums: Option<Arc<Publication<DrumBlock>>>,
}

pub(super) struct Receiver {
    pub active: Box<Render>,
    next: rtrb::Consumer<Box<Render>>,
    retired: Producer<Box<Render>>,
}

impl Receiver {
    pub fn install(&mut self, frame: u64) -> bool {
        if self.retired.is_full() {
            return false;
        }
        let Ok(mut next) = self.next.pop() else {
            return false;
        };
        next.mix.inherit(&mut self.active.mix, frame);
        if next.drums.is_none() {
            std::mem::swap(&mut self.active.drums, &mut next.drums);
        }
        let old = std::mem::replace(&mut self.active, next);
        // Only this producer can occupy the slot checked above.
        let _ = self.retired.push(old);
        true
    }
}

struct Request {
    inputs: Vec<TrackInput>,
    drums: Option<DrumInput>,
    meter: Meter,
}

pub(super) struct Updates {
    send: Producer<Box<Render>>,
    retired: rtrb::Consumer<Box<Render>>,
    queued: Option<Request>,
    task: Option<mpsc::Receiver<Result<Mix, String>>>,
    leaving: Vec<Arc<SharedInstrument>>,
}

impl Updates {
    pub fn new(render: Render) -> (Self, Receiver) {
        let (send, next) = RingBuffer::new(1);
        let (out, retired) = RingBuffer::new(1);
        (
            Self {
                send,
                retired,
                task: None,
                queued: None,
                leaving: Vec::new(),
            },
            Receiver {
                active: Box::new(render),
                next,
                retired: out,
            },
        )
    }

    pub fn preparing(&self) -> bool {
        self.queued.is_some() || self.task.is_some()
    }

    pub fn release_routes(&mut self) {
        for vst in self.leaving.drain(..) {
            vst.leave_arrangement();
        }
    }
}

impl Player {
    pub fn sync_tempo(&mut self, bpm: f64, loop_range: Option<(f64, f64)>) -> Result<(), String> {
        if (self.beats_per_second * 60.0 - bpm).abs() > 1e-6 {
            self.set_bpm(bpm, loop_range)?;
        }
        Ok(())
    }

    pub fn poll_edits(&mut self) -> Result<bool, String> {
        if let Ok(mut retired) = self.retired_controls.try_lock() {
            while let Ok(old) = retired.pop() {
                drop(old);
            }
        }
        let installed = self.poll_graph()?;
        if !self.graph.preparing() {
            self.edits
                .poll(self.sample_rate, self.beats_per_second * 60.)?;
        }
        if let Some((drums, _)) = self.drums.as_mut() {
            drums.poll()?;
        }
        Ok(installed)
    }

    /// Stable tracks only need new musical events. A routing change also
    /// prepares the new buses, delay lines and any missing voices.
    pub fn queue_arrangement(
        &mut self,
        inputs: Vec<TrackInput>,
        drums: Option<DrumInput>,
        meter: Meter,
        structural: bool,
    ) {
        let rebuild = structural
            || self.graph.preparing()
            || drums.is_some()
            || inputs.iter().any(|input| {
                let Some(old) = self.track_control(input.id) else {
                    return true;
                };
                old.instrument != input.midi.as_ref().map(|m| m.instrument)
                    || old.source != input.midi.as_ref().map(|m| Source::of(&m.source))
                    || old.parent.map(|i| self.tracks[i].id) != input.parent
                    || old.is_return != input.is_return
            });
        if rebuild {
            self.edits.discard_pending();
            self.graph.queued = Some(Request {
                inputs,
                drums,
                meter,
            });
        } else {
            self.edits.queue(inputs);
        }
    }

    pub(super) fn poll_graph(&mut self) -> Result<bool, String> {
        if let Ok(old) = self.graph.retired.pop() {
            self.graph.release_routes();
            drop(old);
        }
        if self.graph.send.is_full() || !self.graph.leaving.is_empty() {
            return Ok(false);
        }
        if let Some(task) = &self.graph.task {
            let result = match task.try_recv() {
                Ok(result) => result,
                Err(TryRecvError::Empty) => return Ok(false),
                Err(TryRecvError::Disconnected) => Err("Mix preparation interrupted".into()),
            };
            self.graph.task = None;
            if self.graph.queued.is_none() {
                self.publish_graph(result?)?;
                return Ok(true);
            }
        }
        if let Some(Request {
            mut inputs,
            drums,
            meter,
        }) = self.graph.queued.take()
        {
            let previous = Previous {
                score: self.edits.current.clone(),
                delays: self.delays.clone(),
                tracks: self.retire.read(|retired| {
                    self.tracks
                        .iter()
                        .enumerate()
                        .filter(|(index, _)| !retired[*index])
                        .map(|(index, track)| (track.id, (index, track.clone())))
                        .collect()
                }),
            };
            let rate = self.sample_rate;
            let bpm = self.beats_per_second * 60.;
            let (tx, rx) = mpsc::sync_channel(1);
            self.graph.task = Some(rx);
            std::thread::spawn(move || {
                let result = apply_preplay(&mut inputs).and_then(|()| {
                    Mix::prepare_graph(inputs, drums, rate, bpm, meter, Some(&previous))
                });
                let _ = tx.send(result);
            });
        }
        Ok(false)
    }

    fn publish_graph(&mut self, mut mix: Mix) -> Result<(), String> {
        let vsts = mix.vsts.clone();
        let mut entered: Vec<&Arc<SharedInstrument>> = Vec::new();
        for vst in &vsts {
            if self.vsts.iter().any(|v| Arc::ptr_eq(v, vst)) {
                continue;
            }
            if let Err(error) = vst.enter_arrangement() {
                for v in entered {
                    v.leave_arrangement();
                }
                return Err(error);
            }
            entered.push(vst);
        }
        let tracks: Vec<_> = mix.tracks.iter().map(|t| t.control.clone()).collect();
        let delays = mix.delays.clone();
        let drums = mix.take_drum_io();
        let retire = Arc::new(Publication::new([false; MAX_TRACKS]));
        let (edits, audio) = score::Edits::new(mix.score.clone());
        let next = Box::new(Render {
            mix,
            edits: audio,
            retire: retire.clone(),
            drums: drums.as_ref().map(|(live, _)| live.state.clone()),
        });
        if self.graph.send.push(next).is_err() {
            for v in entered {
                v.leave_arrangement();
            }
            return Err("Mix queue is full".into());
        }
        self.graph.leaving = self
            .vsts
            .drain(..)
            .filter(|old| !vsts.iter().any(|v| Arc::ptr_eq(old, v)))
            .collect();
        self.vsts = vsts;
        self.track_indices = tracks.iter().enumerate().map(|(i, t)| (t.id, i)).collect();
        self.tracks = tracks;
        self.delays = delays;
        self.retire = retire;
        self.edits = edits;
        if drums.is_some() {
            self.drums = drums;
        }
        Ok(())
    }
}

#[cfg(test)]
mod piano_tests {
    use super::{Source, VoiceSource};
    use crate::instruments::{Piano, piano::ChoppinPreset, piano_params::ParamId};

    #[test]
    fn choppin_preset_replaces_the_voice_but_room_changes_do_not() {
        let mut piano = Piano::new();
        let source = |p: &Piano| Source::of(&VoiceSource::Piano(p.export_snapshot().unwrap()));
        let grand = source(&piano);
        piano.set_param(ParamId::ReverbSend, 77.);
        assert!(source(&piano) == grand);
        piano.set_choppin_preset(ChoppinPreset::Original);
        assert!(source(&piano) != grand);
    }
}
