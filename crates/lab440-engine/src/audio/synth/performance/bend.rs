//! Keep wheel position independent of its sensitivity. A range edit must also
//! reach new notes if the controller never sends another pitch message.
use super::{LabPatch, NativeSynthEngine};

impl NativeSynthEngine {
    fn bend_range_cents(&self, channel: u8) -> u16 {
        self.members[channel as usize]
            .range_cents
            .unwrap_or_else(|| {
                if channel == 0 {
                    200
                } else {
                    LabPatch::member_bend_range(&self.params).clamp(1., 96.) as u16 * 100
                }
            })
    }

    pub(super) fn set_bend_sensitivity(&mut self, channel: u8, cc: u8, value: u8) {
        let previous = self.bend_range_cents(channel);
        // RPN 0 stores semitones and cents independently, in either order.
        let range = if cc == 6 {
            u16::from(value) * 100 + previous % 100
        } else {
            previous / 100 * 100 + u16::from(value.min(99))
        };
        self.members[channel as usize].range_cents = Some(range.min(9600));
        self.apply_lab_bend(channel);
    }

    pub(super) fn apply_lab_bend(&mut self, channel: u8) {
        let range = f32::from(self.bend_range_cents(channel));
        let state = &mut self.members[channel as usize];
        if channel == 0 {
            self.pitch_bend_ratio = (state.bend * (range / 100.) / 12.).exp2();
            return;
        }
        state.cents = state.bend * range;
        for voice in &mut self.voices {
            if voice.is_member(channel) {
                voice.mpe_cents = state.cents;
            }
        }
    }

    pub(in crate::audio::synth) fn refresh_lab_bend_range(&mut self) {
        // The manager and channels with explicit RPN sensitivity ignore the
        // patch setting. A wheel at rest is unaffected by any range change.
        for channel in 1..16 {
            let state = &self.members[channel];
            if state.range_cents.is_none() && state.bend != 0. {
                self.apply_lab_bend(channel as u8);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::lab;
    use super::*;
    use crate::audio::synth::NoteAction;

    fn engine() -> NativeSynthEngine {
        let mut patch = lab::preset(0);
        patch.set_param(lab::MPE, 1.);
        patch.set_param(lab::BEND_RANGE, 47. / 95.);
        NativeSynthEngine::new(patch, 48000)
    }

    fn cents(s: &NativeSynthEngine, note: u8) -> f32 {
        s.voices
            .iter()
            .find(|v| v.active && v.note == note)
            .unwrap()
            .mpe_cents
    }

    #[test]
    fn held_wheel_tracks_rpn_in_both_orders_and_through_zero_range() {
        let mut s = engine();
        s.midi(0x91, 60, 100);
        s.midi(0xe1, 0, 96);
        s.midi(0xb1, 101, 0);
        s.midi(0xb1, 100, 0);
        assert_eq!(cents(&s, 60), 2400.);
        s.midi(0xb1, 38, 50);
        s.midi(0xb1, 6, 12);
        assert_eq!(cents(&s, 60), 625.);
        s.midi(0xb1, 6, 0);
        s.midi(0xb1, 38, 0);
        assert_eq!(cents(&s, 60), 0.);
        s.midi(0xb1, 6, 12);
        s.midi(0x91, 64, 100);
        assert_eq!(cents(&s, 60), 600.);
        assert_eq!(cents(&s, 64), 600.);
    }

    #[test]
    fn patch_range_leaves_explicit_channels_pedal_and_release_tails_alone() {
        let mut s = engine();
        s.midi(0xe1, 0, 96);
        s.midi(0x91, 60, 100);
        s.midi(0x81, 60, 0);
        s.midi(0xb1, 64, 127);
        s.midi(0x91, 61, 100);
        s.midi(0x81, 61, 0);
        s.midi(0x91, 62, 100);
        s.midi(0xe2, 0, 32);
        s.midi(0xb2, 101, 0);
        s.midi(0xb2, 100, 0);
        s.midi(0xb2, 6, 7);
        s.midi(0x92, 63, 100);
        s.control_param(lab::BEND_RANGE, 11. / 95.);
        assert_eq!(cents(&s, 62), 600.);
        s.control_param_normalized(lab::BEND_RANGE, 23. / 95.);
        assert_eq!(cents(&s, 62), 1200.);
        let mut patch = s.params.lab;
        patch[lab::offset(lab::BEND_RANGE)] = 1. / 95.;
        s.apply_host_patch(&patch, 1., 0., 1.);
        assert_eq!(cents(&s, 62), 100.);
        assert_eq!(cents(&s, 63), -350.);
        assert_eq!(cents(&s, 60), 2400.);
        assert_eq!(cents(&s, 61), 2400.);
    }

    #[test]
    fn manager_range_changes_match_a_wheel_resend_without_erasing_note_pitch() {
        let render = |resend| {
            let mut s = engine();
            s.scheduled_mpe(
                (None, 1),
                60,
                NoteAction::On {
                    velocity: 105,
                    pan: 0,
                    slide: 64,
                    pressure: 0,
                    cents: Some(-33),
                },
            );
            s.midi(0xe0, 0, 96);
            let (mut l, mut r) = ([0.; 256], [0.; 256]);
            s.render(&mut l, &mut r);
            s.midi(0xb0, 101, 0);
            s.midi(0xb0, 100, 0);
            s.midi(0xb0, 6, 12);
            s.midi(0xb0, 38, 50);
            if resend {
                s.midi(0xe0, 0, 96);
            }
            assert_eq!(cents(&s, 60), -33.);
            assert!((12. * s.pitch_bend_ratio.log2() - 6.25).abs() < 1e-5);
            s.render(&mut l, &mut r);
            assert!(l.iter().any(|x| x.abs() > 1e-6));
            (l.map(f32::to_bits), r.map(f32::to_bits))
        };
        assert_eq!(render(false), render(true));
    }
}
