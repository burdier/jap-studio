//! GPUI-independent instruments. The UI only sends notes and queries state.
//! SoundFont piano and sfizz sampler; both share the event player.

pub(crate) mod piano;
pub(crate) mod piano_params;
pub(crate) mod sampler;
pub(crate) mod synth;
pub(crate) mod vst;

pub(crate) use piano::Piano;

/// UI-side keys in original attack order, including velocity for the Play handoff.
#[derive(Default)]
struct HeldKeys(Vec<(u8, u8)>);

impl HeldKeys {
    fn insert(&mut self, note: u8, velocity: u8) -> bool {
        if note > 127 || self.contains(&note) {
            return false;
        }
        self.0.push((note, velocity));
        true
    }
    fn contains(&self, note: &u8) -> bool {
        self.0.iter().any(|(n, _)| n == note)
    }
    fn remove(&mut self, note: &u8) -> bool {
        let Some(i) = self.0.iter().position(|(n, _)| n == note) else {
            return false;
        };
        self.0.remove(i);
        true
    }
    fn len(&self) -> usize {
        self.0.len()
    }
    fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    fn clear(&mut self) {
        self.0.clear();
    }
}

#[test]
fn play_handoff_preserves_each_attack_and_skips_released_notes() {
    let mut piano = Piano::new();
    assert!(piano.note_on_shared(67, 112));
    assert!(piano.note_on_shared(62, 38));
    assert!(piano.note_on_shared(60, 41));
    assert!(!piano.note_on_shared(67, 52));
    assert!(piano.note_off_shared(62));
    assert_eq!(piano.handoff_held_notes(), vec![(67, 112), (60, 41)]);
    assert!(piano.note_off_shared(67));
    assert_eq!(piano.handoff_held_notes(), vec![(60, 41)]);
}
