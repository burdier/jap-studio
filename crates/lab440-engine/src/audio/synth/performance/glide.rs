//! Resolve legato once all attacks at the same sample have arrived. The circuit
//! owns the pitch trajectory, so scalar, SIMD and speculative renders share it.
use super::{EnvStage, LabPatch, Voice};

fn held(v: &Voice) -> bool {
    v.active && !v.deferred && v.stage == EnvStage::Sustain
}

pub(super) fn prepare(voices: &mut [Voice], patch: &LabPatch, amount: f32, rate: u32) {
    for i in 0..voices.len() {
        let new = &voices[i];
        if !held(new) || !new.circuit.units[0].fresh() {
            continue;
        }
        // Unrelated clips, live keys and other MPE members are separate lines.
        // With an ambiguous origin or a simultaneous chord, keep normal tuning.
        let source = new.note_id.map(|key| key.0);
        let mut peers = voices.iter().enumerate().filter(|(j, v)| {
            *j != i && held(v) && v.channel == new.channel && v.note_id.map(|key| key.0) == source
        });
        let Some((_, old)) = peers.next() else {
            continue;
        };
        if old.circuit.units[0].fresh() || peers.next().is_some() {
            continue;
        }
        let offset = old.circuit.units[0].glide_pitch() - f32::from(new.note);
        if offset.abs() < 0.0001 {
            continue;
        }
        // Match the existing Glide time constant, interpolating in semitones.
        let seconds = 0.015 + amount * amount * 0.38;
        let decay = (-1. / (seconds * rate as f32)).exp();
        let stack = &mut voices[i].circuit;
        for (unit, level) in stack.units.iter_mut().zip(stack.levels) {
            if level != 0. {
                unit.glide_from(patch, offset, decay);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        audio::synth::{Checkpoint, NativeSynthEngine as Engine, NoteAction},
        devices::lab440 as lab,
    };

    fn engine(glide: f32) -> Engine {
        let mut p = lab::preset(0);
        p.glide = glide;
        p.set_param(lab::MPE, 1.);
        Engine::new(p, 48000)
    }

    fn render(s: &mut Engine, n: usize) -> Vec<f32> {
        let mut l = vec![0.; n];
        s.render(&mut l, &mut vec![0.; n]);
        l
    }

    fn pitch(s: &Engine, key: u8) -> f32 {
        s.voices
            .iter()
            .find(|v| held(v) && v.note == key)
            .unwrap()
            .circuit
            .units[0]
            .glide_pitch()
    }

    #[test]
    fn a_slide_changes_audio_and_survives_a_checkpoint_and_uneven_blocks() {
        let mut dry = engine(0.);
        let mut slide = engine(0.5);
        for s in [&mut dry, &mut slide] {
            s.note_on(57, 100, 0.);
            render(s, 300);
            s.note_on(69, 100, 0.);
        }
        assert_ne!(render(&mut dry, 512), render(&mut slide, 512));
        assert_eq!(pitch(&dry, 69), 69.);
        assert!((57.0..59.0).contains(&pitch(&slide, 69)));
        let mut cp = Checkpoint::new(48000);
        cp.save(&slide);
        let mut shadow = slide.shadow();
        cp.restore(&mut shadow);
        let mut actual = render(&mut shadow, 97);
        actual.extend(render(&mut shadow, 415));
        assert_eq!(actual, render(&mut slide, 512));
        assert!(pitch(&slide, 69) > 59.);
    }

    #[test]
    fn chords_pedal_and_independent_sources_never_borrow_pitch() {
        let mut s = engine(1.);
        s.midi(0x91, 48, 90);
        render(&mut s, 24);
        s.midi(0x92, 61, 90);
        s.midi(0x91, 64, 90);
        s.midi(0x91, 67, 90);
        render(&mut s, 16);
        s.midi(0xb2, 64, 127);
        s.midi(0x82, 61, 0);
        s.midi(0x92, 68, 90);
        s.note_on(50, 100, 0.);
        render(&mut s, 16);
        s.scheduled_mpe(
            (None, 1),
            72,
            NoteAction::On {
                velocity: 90,
                pan: 0,
                slide: 64,
                pressure: 0,
                cents: None,
            },
        );
        render(&mut s, 16);
        for note in [64, 67, 68, 72] {
            assert_eq!(pitch(&s, note), f32::from(note));
        }
    }
}
