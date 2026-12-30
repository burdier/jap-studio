//! Six physical strings shared between live MIDI, clip notes and the editor.
//! Each string owns one event ID, so releases cannot damp a stolen voice.
mod groove;
use super::{NoteAction, SynthParams};
use crate::devices::synth::guitar as ctl;
use guitar_phys_core::{
    GuitarEngine, GuitarEvent as E, GuitarParamId as P,
    allocator::StringAllocator,
    generated_profiles::{PROFILE_NYLON_CLASSICAL, PROFILE_STEEL_BRIGHT_PICK},
    string_wg::{Articulation as A, PickDirection as D},
};

type Key = (Option<u64>, u64);
#[derive(Clone, Copy)]
struct Held {
    key: Option<Key>,
    channel: u8,
    note: u8,
    id: u64,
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
    next_id: u64,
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
        &PROFILE_STEEL_BRIGHT_PICK
    }));
    e.prepare(rate as f32, 256);
    for (id, v) in [
        (P::BodyBrightness, 0.72),
        (P::PickHardness, if nylon { 0.54 } else { 0.69 }),
        (P::PickPosition, 0.147),
        (P::StringDamping, 0.39),
        (P::TuningDrift, 0.85),
        (P::RoomMix, 0.16),
        (P::FingerMix, if nylon { 0.7 } else { 0.22 }),
        (P::PickNoise, 0.26),
        (P::SqueakLevel, 0.13),
        (P::FretBuzz, 0.1),
        (P::SympatheticLevel, 0.16),
        (P::PalmMuteDepth, 0.5),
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
            next_id: 1024,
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
    pub fn active(&self) -> usize {
        let m = &self.models[self.model];
        (m.active_string_mask().count_ones() as usize).max(usize::from(
            self.playing || self.stroke.is_some() || !m.is_silent(),
        ))
    }
    fn clear(&mut self) {
        self.models[self.model].reset(13879);
        self.held.fill(None);
        self.allocator.reset();
        self.stroke = None;
    }
    pub fn stop(&mut self) {
        self.clear();
        self.playing = false;
        self.pedal.fill(false);
        self.bend.fill(0.);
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
    fn pluck(&mut self, s: usize, f: i32, velocity: f32) -> u64 {
        if !(0..=24 - self.capo as i32).contains(&f) {
            return 0;
        }
        self.held[s] = None;
        self.next_id = self.next_id.wrapping_add(1).max(1024);
        self.allocator.record_fret(s, f);
        self.models[self.model].handle_event(E::NoteOn {
            event_id: self.next_id,
            pitch_semitones: (ctl::OPEN[s] + self.capo) as f32 + f as f32,
            velocity,
            articulation: A::Normal,
            string: Some(s as u8 + 1),
            fret: Some(f),
            pick_direction: D::Down,
            harmonic_node: 0,
        });
        self.next_id
    }
    fn start(&mut self, key: Option<Key>, channel: u8, note: u8, velocity: u8, cents: i16) {
        if note < 40 || note > 88 - self.capo {
            return;
        }
        let m = &self.models[self.model];
        let (s, f) = self.allocator.choose(
            (note + self.capo) as f32,
            &m.effective_open_midi(),
            m.active_string_mask(),
            24 - self.capo as i32,
        );
        let id = self.pluck(s, f, velocity.min(127) as f32 / 127.);
        self.held[s] = Some(Held {
            key,
            channel,
            note,
            id,
            sustained: false,
            ramp: None,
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
                    release_velocity: 0.52,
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
        let pattern = &self.patterns[self.style];
        while let Some(&(t, mut ev)) = pattern.get(self.cursor) {
            if t > self.frame {
                return t - self.frame;
            }
            if let E::NoteOn {
                ref mut pitch_semitones,
                string: Some(s),
                ..
            } = ev
            {
                *pitch_semitones += self.capo as f32;
                self.held[s as usize - 1] = None;
            }
            self.models[self.model].handle_event(ev);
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
