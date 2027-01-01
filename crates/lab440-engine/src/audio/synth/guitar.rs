//! Six physical strings shared between live MIDI, clip notes and the editor.
//! Each string owns one event ID, so releases cannot damp a stolen voice.
mod groove;
use super::{NoteAction, SynthParams};
use crate::devices::synth::guitar as ctl;
use guitar_phys_core::{
    GuitarEngine, GuitarEvent as E, GuitarParamId as P,
    allocator::StringAllocator,
    generated_profiles::{PROFILE_NYLON_CLASSICAL, PROFILE_STEEL_FINGERSTYLE},
    string_wg::{Articulation as A, PickDirection as D},
};

type Key = (Option<u64>, u64);
#[derive(Clone, Copy)]
struct Held {
    key: Option<Key>,
    channel: u8,
    note: u8,
    id: u64,
    fret: u8,
    sustained: bool,
    ramp: Option<super::MpePitchRamp>,
}

pub(super) struct Guitar {
    models: [Box<GuitarEngine>; 2],
    model: usize,
    capo: u8,
    allocator: StringAllocator,
    held: [Option<Held>; 6],
    pedal: [bool; 16],
    bend: [f32; 16],
    vibrato: [f32; 16],
    next_id: u64,
    strokes: [u32; 6],
    patterns: [Vec<(usize, E)>; 2],
    style: usize,
    playing: bool,
    cursor: usize,
    frame: usize,
    length: usize,
    stroke: Option<(usize, usize, usize)>,
    stagger: usize,
}

fn model(nylon: bool, rate: u32) -> Box<GuitarEngine> {
    let mut e = Box::new(GuitarEngine::new_const(if nylon {
        &PROFILE_NYLON_CLASSICAL
    } else {
        &PROFILE_STEEL_FINGERSTYLE
    }));
    e.prepare(rate as f32, 256);
    for (id, v) in [
        (P::BodyMix, if nylon { 0.81 } else { 0.66 }),
        (P::BodyBrightness, if nylon { 0.46 } else { 0.57 }),
        (P::MicBlend, 0.41),
        (P::StereoWidth, 0.42),
        (P::StringDamping, if nylon { 0.27 } else { 0.085 }),
        (P::TuningDrift, 1.35),
        (P::PitchGlide, 0.26),
        (P::RoomMix, 0.21),
        (P::FingerMix, if nylon { 0.83 } else { 0.42 }),
        (P::SqueakLevel, 0.20),
        (P::FretBuzz, 0.11),
        (P::SympatheticLevel, 0.26),
        (P::PalmMuteDepth, 0.58),
    ] {
        e.set_plain_parameter(id, v)
    }
    e.reset(13879);
    e
}

impl Guitar {
    pub fn new(rate: u32) -> Self {
        Self {
            models: [model(false, rate), model(true, rate)],
            model: 0,
            capo: 0,
            allocator: StringAllocator::new(),
            held: [None; 6],
            pedal: [false; 16],
            bend: [0.; 16],
            vibrato: [0.; 16],
            next_id: 1024,
            strokes: [0; 6],
            patterns: [groove::pattern(rate, 0), groove::pattern(rate, 1)],
            style: 0,
            playing: false,
            cursor: 0,
            frame: 0,
            length: (rate as f64 * 4.8).round() as usize,
            stroke: None,
            stagger: (rate as usize * 13) / 1000,
        }
    }
    pub fn phase(&self) -> f32 {
        self.frame as f32 / self.length as f32
    }
    pub fn midi_frets(&self) -> [Option<u8>; 6] {
        self.held.map(|slot| slot.map(|h| h.fret))
    }
    pub fn active(&self) -> usize {
        let m = &self.models[self.model];
        (m.active_string_mask().count_ones() as usize).max(usize::from(
            self.playing || self.stroke.is_some() || !m.is_silent(),
        ))
    }
    fn clear(&mut self) {
        self.models[self.model].reset(13879);
        self.held.fill(None);
        self.strokes.fill(0);
        self.allocator.reset();
        self.stroke = None;
    }
    pub fn stop(&mut self) {
        self.clear();
        self.playing = false;
        self.pedal.fill(false);
        self.bend.fill(0.);
        self.vibrato.fill(0.);
        self.frame = 0;
        self.cursor = 0;
    }
    pub fn sync(&mut self, p: &SynthParams) {
        let model = usize::from(p.body >= 0.5);
        let capo = ctl::capo(p);
        if model != self.model || capo != self.capo {
            self.clear();
            self.model = model;
            self.capo = capo;
            self.models[model].set_plain_parameter(P::Capo, capo as f32);
        }
        let style = usize::from(p.motion >= 0.5);
        if style != self.style {
            self.style = style;
            self.cursor = self.patterns[style].partition_point(|(t, _)| *t < self.frame);
        }
    }
    pub fn command(&mut self, id: u16, v: f32) {
        match id {
            ctl::PLAY => {
                self.stop();
                self.playing = v >= 0.5;
            }
            ctl::MUTE => self.stop(),
            ctl::PLUCK if (0.0..192.0).contains(&v) => {
                self.pluck(v as usize / 32, v as i32 % 32, 0.82);
            }
            ctl::STRUM if (0.0..4.0).contains(&v) => self.stroke = Some((v as usize, 5, 0)),
            _ => {}
        }
    }
    // Strike position is measured along the vibrating length. The same hand
    // position therefore moves proportionally closer to the middle as frets rise.
    fn strike(&mut self, mut event: E) {
        if let E::NoteOn {
            string: Some(string),
            fret: Some(f),
            ref mut pick_direction,
            velocity,
            ..
        } = event
        {
            let s = string as usize - 1;
            self.held[s] = None;
            self.allocator.record_fret(s, f);
            let stroke = self.strokes[s];
            self.strokes[s] = stroke.wrapping_add(1);
            // Bounded excursion of a few millimetres, repeatable on export.
            let offset =
                [0., 0.008, -0.004, 0.003, -0.009, 0.006, -0.002][(stroke as usize + s) % 7];
            let nylon = self.model == 1;
            if *pick_direction == D::Auto {
                *pick_direction = if s >= 3 && (nylon || velocity < 0.56) {
                    D::Thumb
                } else if nylon || velocity < 0.56 {
                    D::Finger
                } else if stroke % 2 == 0 {
                    D::Down
                } else {
                    D::Up
                };
            }
            let finger = matches!(*pick_direction, D::Thumb | D::Finger);
            let distance = if nylon { 0.183 } else { 0.288 } + 0.026 * (1. - velocity) + offset
                - 0.002 * s as f32;
            let pos = distance * 2f32.powf((f + self.capo as i32) as f32 / 12.);
            let model = &mut self.models[self.model];
            model.set_plain_parameter(
                P::PickPosition,
                pos.min(if nylon { 0.36 } else { 0.315 + offset }),
            );
            model.set_plain_parameter(
                P::PickHardness,
                if finger { 0.36 } else { 0.5 } + 0.17 * velocity + offset * 2.,
            );
            model.set_plain_parameter(
                P::PickNoise,
                if finger { 0.18 } else { 0.26 } + 0.07 * velocity,
            );
        }
        self.models[self.model].handle_event(event);
    }
    fn pluck(&mut self, s: usize, f: i32, velocity: f32) -> u64 {
        if !(0..=24 - self.capo as i32).contains(&f) {
            return 0;
        }
        self.next_id = self.next_id.wrapping_add(1).max(1024);
        self.strike(E::NoteOn {
            event_id: self.next_id,
            pitch_semitones: (ctl::OPEN[s] + self.capo) as f32 + f as f32,
            velocity,
            articulation: A::Normal,
            string: Some(s as u8 + 1),
            fret: Some(f),
            pick_direction: D::Auto,
            harmonic_node: 0,
        });
        self.next_id
    }
    fn start(&mut self, key: Option<Key>, channel: u8, note: u8, velocity: u8, cents: i16) {
        if note > 127 {
            return;
        }
        // Fit the input into the physical neck by whole octaves. Keep the
        // original key below, so a matching note-off still finds its string.
        let top = 88 - self.capo;
        let pitch = if note < 40 {
            40 + (note as i16 - 40).rem_euclid(12) as u8
        } else if note > top {
            top - (i16::from(top) - i16::from(note)).rem_euclid(12) as u8
        } else {
            note
        };
        let m = &self.models[self.model];
        // A decaying release is available for a re-pluck. Counting it as a
        // held note made repeated keys jump to a different string each time.
        let busy = self
            .held
            .iter()
            .enumerate()
            .fold(0u8, |mask, (s, h)| mask | ((h.is_some() as u8) << s));
        let (s, f) = self.allocator.choose(
            (pitch + self.capo) as f32,
            &m.effective_open_midi(),
            busy,
            24 - self.capo as i32,
        );
        let id = self.pluck(s, f, velocity.min(127) as f32 / 127.);
        self.held[s] = Some(Held {
            key,
            channel,
            note,
            id,
            fret: f as u8,
            sustained: false,
            ramp: None,
        });
        self.models[self.model].handle_event(E::Vibrato {
            event_id: id,
            depth_norm: self.vibrato[channel as usize],
        });
        self.models[self.model].handle_event(E::PitchBend {
            event_id: id,
            semitones: self.bend[channel as usize] + cents as f32 / 100.,
        });
    }
    fn release(&mut self, key: Option<Key>, channel: u8, note: u8) {
        for slot in &mut self.held {
            if let Some(h) = slot
                && (h.key, h.channel, h.note) == (key, channel, note)
            {
                if self.pedal[channel as usize] {
                    h.sustained = true;
                    continue;
                }
                self.models[self.model].handle_event(E::NoteOff {
                    event_id: h.id,
                    release_velocity: if h.fret == 0 { 0.17 } else { 0.41 },
                });
                *slot = None;
            }
        }
    }
    pub fn scheduled(&mut self, key: Key, note: u8, action: NoteAction) {
        match action {
            NoteAction::On {
                velocity, cents, ..
            } if velocity != 0 => self.start(Some(key), 0, note, velocity, cents.unwrap_or(0)),
            NoteAction::Ramp {
                from_cents,
                to_cents,
                frames,
            } => {
                for h in self
                    .held
                    .iter_mut()
                    .flatten()
                    .filter(|h| h.key == Some(key))
                {
                    h.ramp = Some(super::MpePitchRamp {
                        from_cents: from_cents as f32,
                        to_cents: to_cents as f32,
                        duration: frames,
                        elapsed: 0,
                    });
                }
            }
            _ => self.release(Some(key), 0, note),
        }
    }
    pub fn midi(&mut self, cmd: u8, a: u8, b: u8) {
        let channel = cmd & 15;
        let c = channel as usize;
        match cmd & 0xf0 {
            0x90 if b != 0 => self.start(None, channel, a, b, 0),
            0x80 | 0x90 => self.release(None, channel, a),
            0xb0 if a == 1 => {
                self.vibrato[c] = b.min(127) as f32 / 127.;
                for h in self.held.iter().flatten().filter(|h| h.channel == channel) {
                    self.models[self.model].handle_event(E::Vibrato {
                        event_id: h.id,
                        depth_norm: self.vibrato[c],
                    });
                }
            }
            0xb0 if a == 64 => {
                self.pedal[c] = b >= 64;
                if b < 64 {
                    for h in self
                        .held
                        .into_iter()
                        .flatten()
                        .filter(|h| h.channel == channel && h.sustained)
                    {
                        self.release(h.key, channel, h.note);
                    }
                }
            }
            0xb0 if a == 120 || a == 123 => self.stop(),
            0xe0 => {
                let semitones = (b as f32 * 128. + a as f32 - 8192.) / 4096.;
                self.bend[c] = semitones;
                for h in self.held.iter().flatten().filter(|h| h.channel == channel) {
                    self.models[self.model].handle_event(E::PitchBend {
                        event_id: h.id,
                        semitones,
                    });
                }
            }
            _ => {}
        }
    }
    // The waveguide smooths bend targets internally. Update long clip ramps
    // at fixed sample offsets, independently of the host buffer length.
    fn update_bends(&mut self, mut count: usize) -> usize {
        for h in self.held.iter_mut().flatten() {
            let Some(ramp) = h.ramp else {
                continue;
            };
            let end = ramp.elapsed >= ramp.duration;
            if end || ramp.elapsed % 16 == 0 {
                let amount = if end {
                    1.
                } else {
                    ramp.elapsed as f32 / ramp.duration as f32
                };
                let cents = ramp.from_cents + (ramp.to_cents - ramp.from_cents) * amount;
                self.models[self.model].handle_event(E::PitchBend {
                    event_id: h.id,
                    semitones: self.bend[h.channel as usize] + cents / 100.,
                });
            }
            if end {
                h.ramp = None;
            } else {
                count =
                    count.min((ramp.duration - ramp.elapsed).min(16 - ramp.elapsed % 16) as usize);
            }
        }
        for h in self.held.iter_mut().flatten() {
            if let Some(ramp) = &mut h.ramp {
                ramp.elapsed += count as u64;
            }
        }
        count
    }
    fn advance_pattern(&mut self) -> usize {
        while let Some(&(t, mut ev)) = self.patterns[self.style].get(self.cursor) {
            if t > self.frame {
                return t - self.frame;
            }
            if let E::NoteOn {
                ref mut pitch_semitones,
                ..
            } = ev
            {
                *pitch_semitones += self.capo as f32;
            }
            self.strike(ev);
            self.cursor += 1;
        }
        self.length - self.frame
    }
    pub fn render(&mut self, l: &mut [f32], r: &mut [f32], gain: f32) {
        let n = l.len().min(r.len());
        let mut i = 0;
        while i < n {
            let mut count = n - i;
            if self.playing {
                count = count.min(self.advance_pattern());
            }
            while let Some((chord, s, 0)) = self.stroke {
                let fret = groove::SHAPES[chord][s];
                if fret >= 0 {
                    self.pluck(s, fret, 0.62 + 0.025 * s as f32);
                }
                self.stroke = s
                    .checked_sub(1)
                    .map(|next| (chord, next, if fret >= 0 { self.stagger } else { 0 }));
            }
            if let Some((_, _, delay)) = &mut self.stroke {
                count = count.min(*delay);
            }
            count = self.update_bends(count);
            if let Some((_, _, delay)) = &mut self.stroke {
                *delay -= count;
            }
            let end = i + count;
            let m = &mut self.models[self.model];
            if m.is_silent() {
                l[i..end].fill(0.);
                r[i..end].fill(0.);
            } else {
                m.process_block(&mut l[i..end], &mut r[i..end]);
                for v in l[i..end].iter_mut().chain(&mut r[i..end]) {
                    *v *= gain;
                }
            }
            if self.playing {
                self.frame += count;
                if self.frame == self.length {
                    self.frame = 0;
                    self.cursor = 0;
                }
            }
            i = end;
        }
    }
}
