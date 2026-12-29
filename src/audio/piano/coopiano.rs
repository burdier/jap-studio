//! Owner of a preallocated Coopiano engine. Construction and destruction are worker-only.
mod pedals;
use std::{ffi::c_void, ptr::NonNull};

pub(crate) const SOURCE: &str = "builtin:coopiano";

/// IDs shared with coopiano.cpp and ProjectPiano.preset. Never reorder old IDs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub(crate) enum ChoppinPreset {
    Original = 0,
    #[default]
    Grand = 1,
    Felt = 2,
    Vocal = 3,
    Pop = 4,
    Cinema = 5,
}

impl ChoppinPreset {
    pub const ALL: [Self; 6] = [
        Self::Grand,
        Self::Felt,
        Self::Vocal,
        Self::Pop,
        Self::Cinema,
        Self::Original,
    ];

    pub fn from_project(id: u32) -> Result<Self, String> {
        Self::ALL
            .into_iter()
            .find(|p| *p as u32 == id)
            .ok_or_else(|| format!("Unknown Choppin preset {id}"))
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Grand => "Grand",
            Self::Felt => "Felt",
            Self::Vocal => "Vocal",
            Self::Pop => "Pop",
            Self::Cinema => "Cinema",
            Self::Original => "Original",
        }
    }
}

unsafe extern "C" {
    fn jap_grand_new(rate: u32, voices: usize, preset: u8) -> *mut c_void;
    fn jap_grand_delete(ptr: *mut c_void);
    fn jap_grand_midi(ptr: *mut c_void, status: u8, key: u8, value: u8);
    fn jap_grand_reset(ptr: *mut c_void);
    fn jap_grand_process(ptr: *mut c_void, left: *mut f32, right: *mut f32, frames: usize) -> bool;
}

// One damper per key and channel, as in instrument::Engine. A pressed
// sostenuto can have an empty capture. Further CC66 messages must not add
// keys played after the pedal went down.
#[derive(Clone, Copy, Default)]
struct Sostenuto {
    pressed: u128,
    captured: Option<u128>,
}

pub(crate) struct Coopiano {
    ptr: NonNull<c_void>,
    sostenuto: Box<[Sostenuto; 16]>,
    pedals: [pedals::Pedal; 3],
    volume: f32,
    expression: f32,
    pan: f32,
    pub master: f32,
    gain: Option<[f32; 2]>,
    slew: f32,
    pub failed: bool,
}

// The adapter has one exclusive owner, no thread affinity and no GUI callbacks.
// Only immutable key data are shared. MIDI and audio always require &mut self.
unsafe impl Send for Coopiano {}

impl Drop for Coopiano {
    fn drop(&mut self) {
        unsafe { jap_grand_delete(self.ptr.as_ptr()) };
    }
}

impl Coopiano {
    #[cfg(test)]
    pub fn new(rate: u32, voices: usize) -> Result<Self, String> {
        Self::with_preset(rate, voices, ChoppinPreset::default())
    }
    pub fn with_preset(rate: u32, voices: usize, preset: ChoppinPreset) -> Result<Self, String> {
        if !matches!(rate, 44100 | 48000 | 88200 | 96000) {
            return Err(format!(
                "Choppin requires 44.1, 48, 88.2 or 96 kHz (device is {rate} Hz)"
            ));
        }
        let ptr = NonNull::new(unsafe { jap_grand_new(rate, voices, preset as u8) })
            .ok_or("Could not prepare Choppin's hammer and string model")?;
        Ok(Self {
            ptr,
            sostenuto: Box::default(),
            pedals: Default::default(),
            volume: 1.,
            expression: 1.,
            pan: 0.,
            master: 0.7,
            gain: None,
            slew: 1. - (-1. / (rate as f32 * 0.005)).exp(),
            failed: false,
        })
    }
    pub fn midi(&mut self, status: u8, key: u8, value: u8) {
        if key > 127 || value > 127 {
            return;
        }
        let channel = status & 15;
        let keys = &mut self.sostenuto[usize::from(channel)];
        match status & 0xf0 {
            0x90 if value != 0 => keys.pressed |= 1u128 << key,
            0x80 | 0x90 => {
                let bit = 1u128 << key;
                keys.pressed &= !bit;
                if keys.captured.unwrap_or(0) & bit != 0 {
                    return;
                }
            }
            0xb0 => match key {
                7 => self.volume = value as f32 / 100.,
                11 => self.expression = value as f32 / 127.,
                10 => self.pan = (value as f32 - 64.) / if value > 64 { 63. } else { 64. },
                66 if value >= 64 => {
                    keys.captured.get_or_insert(keys.pressed);
                    return;
                }
                66 | 121 => {
                    let released = keys.captured.take().unwrap_or(0) & !keys.pressed;
                    self.release_keys(channel, released);
                    if key == 66 {
                        return;
                    }
                    self.expression = 1.;
                    self.pan = 0.;
                }
                120 => return self.reset(),
                123 => {
                    let released = std::mem::take(&mut keys.pressed);
                    if let Some(captured) = keys.captured {
                        self.release_keys(channel, released & !captured);
                        return;
                    }
                }
                _ => {}
            },
            _ => {}
        }
        // The string model receives the full travel of CC64 and CC67.
        unsafe { jap_grand_midi(self.ptr.as_ptr(), status, key, value) };
        if status & 0xf0 == 0xb0 && key == 121 {
            self.reset_pedal_channel(channel);
        }
    }
    fn release_keys(&mut self, channel: u8, mut notes: u128) {
        // Releasing into the current CC64 position keeps both half-pedalling
        // and subsequent pedal catches in the same physical voice.
        while notes != 0 {
            let note = notes.trailing_zeros() as u8;
            unsafe { jap_grand_midi(self.ptr.as_ptr(), 0x80 | channel, note, 64) };
            notes &= notes - 1;
        }
    }
    pub fn reset(&mut self) {
        unsafe { jap_grand_reset(self.ptr.as_ptr()) };
        self.sostenuto.fill(Sostenuto::default());
        self.pedals = Default::default();
        self.gain = None;
    }
    pub fn render(&mut self, left: &mut [f32], right: &mut [f32]) {
        if left.len() != right.len() {
            left.fill(0.);
            right.fill(0.);
            self.failed = true;
            return;
        }
        let gain = self.master * self.volume * self.expression;
        let target = [
            gain * (1. - self.pan.max(0.)),
            gain * (1. + self.pan.min(0.)),
        ];
        let smooth = self.gain.get_or_insert(target);
        for (l, r) in left.chunks_mut(1024).zip(right.chunks_mut(1024)) {
            // The two exclusive slices cannot alias and have the same length.
            if self.failed
                || !unsafe {
                    jap_grand_process(self.ptr.as_ptr(), l.as_mut_ptr(), r.as_mut_ptr(), l.len())
                }
            {
                self.failed = true;
                l.fill(0.);
                r.fill(0.);
                continue;
            }
            for (a, b) in l.iter_mut().zip(r) {
                for ch in 0..2 {
                    smooth[ch] += (target[ch] - smooth[ch]) * self.slew;
                }
                *a *= smooth[0];
                *b *= smooth[1];
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    pub(super) fn capture(p: &mut Coopiano, frames: usize) -> Vec<f32> {
        let mut left = vec![0.; frames];
        let mut right = vec![0.; frames];
        p.render(&mut left, &mut right);
        assert!(!p.failed && left.iter().chain(&right).all(|x| x.is_finite()));
        left
    }
    pub(super) fn energy(a: &[f32]) -> f32 {
        a.iter().map(|x| x * x).sum()
    }
    #[test]
    fn physical_dynamics_pedal_release_and_independent_resets() {
        let mut dry = Coopiano::new(48000, 64).unwrap();
        let mut held = Coopiano::new(48000, 64).unwrap();
        dry.midi(0x90, 60, 40);
        held.midi(0x90, 60, 110);
        let soft = capture(&mut dry, 7001);
        let loud = capture(&mut held, 7001);
        assert!(energy(&soft) > 0. && energy(&loud) > energy(&soft) * 1.5);
        dry.reset();
        dry.midi(0x90, 60, 110);
        let attack = capture(&mut dry, 7001);
        assert_eq!(attack, loud);
        held.midi(0xb0, 64, 127);
        for piano in [&mut held, &mut dry] {
            piano.midi(0x80, 60, 64);
        }
        let ringing = capture(&mut held, 32000);
        let damped = capture(&mut dry, 32000);
        assert!(energy(&ringing[16000..]) > energy(&damped[16000..]) * 1.2);
        dry.reset();
        assert_eq!(energy(&capture(&mut dry, 2000)), 0.);
        held.midi(0xb0, 64, 0);
        let released = capture(&mut held, 96000);
        assert!(energy(&released[80000..]) < energy(&ringing[16000..]) * 0.05);
    }
    #[test]
    fn grand_keeps_a_quieter_after_ring_and_a_brighter_forte() {
        let mut piano = Coopiano::new(48000, 8).unwrap();
        let mut strike = |key, velocity, frames| {
            piano.reset();
            piano.midi(0xb0, 91, 40);
            piano.midi(0x90, key, velocity);
            capture(&mut piano, frames)
        };
        // Keep the key down. An early damper could also give a quiet tail.
        let middle = strike(60, 108, 177600);
        let tail = energy(&middle[55200..69600]) / (3.0 * energy(&middle[288..5088]));
        assert!((0.001..0.016).contains(&tail), "C4 tail {tail}");
        // At 3.5 s the slower polarization should still be audible.
        let late = energy(&middle[163200..177600]) / (3.0 * energy(&middle[288..5088]));
        assert!(late > 0.0001 && late < tail, "C4 decay {tail} to {late}");
        // First-difference energy relative to attack energy is independent
        // of gain. A louder copy of the quiet attack cannot pass this test.
        let brightness = |x: &[f32]| {
            let onset = &x[240..5520];
            onset.windows(2).map(|w| (w[1] - w[0]).powi(2)).sum::<f32>() / energy(onset)
        };
        let soft = brightness(&strike(84, 40, 6000));
        let firm = brightness(&strike(84, 108, 6000));
        assert!(firm > soft * 1.05, "C6 attacks {soft} and {firm}");
    }

    #[test]
    fn mic_position_favors_nearby_register_and_preserves_center() {
        let mut piano = Coopiano::new(48000, 64).unwrap();
        piano.midi(0x90, 40, 88);
        let original = capture(&mut piano, 10000);
        let mut sample = |key, x, y| {
            piano.reset();
            piano.midi(0xb0, 16, x);
            piano.midi(0xb0, 17, y);
            piano.midi(0x90, key, 88);
            capture(&mut piano, 10000)
        };
        assert_eq!(sample(40, 64, 64), original);
        assert!(energy(&sample(40, 0, 12)) > energy(&sample(40, 127, 12)) * 1.4);
        assert!(energy(&sample(86, 127, 12)) > energy(&sample(86, 0, 12)) * 1.4);
        assert!(energy(&sample(60, 64, 0)) > energy(&sample(60, 64, 127)) * 1.4);
    }
    // Look for the fundamental in a narrow band around the requested A4 bend.
    fn tone(samples: &[f32], hz: f64) -> f64 {
        let c = 2. * (std::f64::consts::TAU * hz / 48000.).cos();
        let (mut prev, mut older) = (0., 0.);
        for &x in samples {
            (prev, older) = (f64::from(x) + c * prev - older, prev);
        }
        prev * prev + older * older - c * prev * older
    }
    #[test]
    fn sustained_pitch_wheel_range_return_and_cc1_vibrato() {
        let mut piano = Coopiano::new(48000, 16).unwrap();
        piano.midi(0xb0, 91, 0);
        piano.midi(0x90, 69, 96);
        capture(&mut piano, 6000);
        for (lo, hi, hz) in [(127, 127, 493.88), (0, 0, 392.), (0, 64, 440.)] {
            piano.midi(0xe0, lo, hi);
            let audio = capture(&mut piano, 14400);
            let window = &audio[4800..];
            let power = tone(window, hz);
            assert!(
                power > 1.0e-6
                    && power > tone(window, hz + 15.) * 4.
                    && power > tone(window, hz - 15.) * 4.,
                "{hz}"
            );
        }
        piano.midi(0xb0, 101, 0);
        piano.midi(0xb0, 100, 0);
        piano.midi(0xb0, 6, 12);
        piano.midi(0xe0, 127, 127);
        let up = capture(&mut piano, 14400);
        assert!(tone(&up[4800..], 880.) > 4. * tone(&up[4800..], 440.));
        piano.midi(0xe0, 0, 64);
        piano.midi(0xb0, 1, 127);
        let vib = capture(&mut piano, 28800);
        let mut high = false;
        let mut low = false;
        for w in vib[4800..].chunks_exact(2400) {
            high |= tone(w, 452.) > tone(w, 428.) * 3.;
            low |= tone(w, 428.) > tone(w, 452.) * 3.;
        }
        assert!(low && high);
        piano.midi(0xb0, 1, 0);
        let flat = capture(&mut piano, 14400);
        assert!(tone(&flat[4800..], 440.) > 4. * tone(&flat[4800..], 452.));
    }
    #[test]
    fn unsupported_device_rate_is_not_silently_transposed() {
        assert!(Coopiano::new(32000, 64).is_err());
    }
}

#[cfg(test)]
mod loudness_tests;

#[cfg(test)]
mod pedal_tests;
