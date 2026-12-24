//! MIDI messages and routing server (server/client architecture).
//! Controllers (computer keyboard, hardware MIDI, XY pad) publish `MidiMessage`
//! to `MidiServer` without knowing who is listening. The server maintains the
//! active client (`MidiTarget`) and tracks held notes per client: if the active
//! client changes while notes are held, the server automatically emits `NoteOff`
//! to the previous client so no instrument or sequencer is left with stuck or phantom notes.
use super::{model::InstrumentId, track::HiloMode, weave::WeaveRule};
use std::collections::{HashMap, HashSet};

const MAX_PENDING_NOTES: usize = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MidiMessage {
    NoteOn {
        note: u8,
        velocity: u8,
    },
    NoteOff {
        note: u8,
    },
    ControlChange {
        cc: u8,
        value: u8,
    },
    /// 14-bit pitch bend centered at 0 (`-8192..=8191`).
    PitchBend {
        bend: i16,
    },
    ProgramChange {
        program: u8,
    },
    AllNotesOff,
}

impl MidiMessage {
    /// Decodes live MIDI 1.0 bytes using `wmidi`.
    /// Treats `NoteOn` with velocity 0 as `NoteOff`, and CC 120/123 as `AllNotesOff`.
    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        let parsed = wmidi::MidiMessage::try_from(bytes).ok()?;
        match parsed {
            wmidi::MidiMessage::NoteOn(_, note, velocity) => {
                let note = u8::from(note);
                let velocity = u8::from(velocity);
                if velocity == 0 {
                    Some(Self::NoteOff { note })
                } else {
                    Some(Self::NoteOn { note, velocity })
                }
            }
            wmidi::MidiMessage::NoteOff(_, note, _) => Some(Self::NoteOff {
                note: u8::from(note),
            }),
            wmidi::MidiMessage::ControlChange(_, cc, value) => {
                let cc = u8::from(cc);
                let value = u8::from(value);
                if cc == 120 || cc == 123 {
                    Some(Self::AllNotesOff)
                } else {
                    Some(Self::ControlChange { cc, value })
                }
            }
            wmidi::MidiMessage::PitchBendChange(_, bend) => {
                let raw = u16::from(bend);
                Some(Self::PitchBend {
                    bend: (raw as i32 - 8192).clamp(-8192, 8191) as i16,
                })
            }
            wmidi::MidiMessage::ProgramChange(_, program) => Some(Self::ProgramChange {
                program: u8::from(program),
            }),
            wmidi::MidiMessage::Reset => Some(Self::AllNotesOff),
            _ => None,
        }
    }

    /// Preserves the source channel to pair repeated hardware MIDI notes.
    pub fn input_from_bytes(bytes: &[u8]) -> Option<MidiInputEvent> {
        let message = Self::from_bytes(bytes)?;
        let channel = bytes
            .first()
            .copied()
            .filter(|status| (0x80..=0xef).contains(status))
            .map_or(0, |status| status & 0x0f);
        Some(MidiInputEvent { channel, message })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MidiInputEvent {
    pub channel: u8,
    pub message: MidiMessage,
}

/// Identity of any client capable of receiving MIDI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MidiTarget {
    Instrument(InstrumentId),
    Sequencer,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RoutedMidi {
    pub target: MidiTarget,
    pub message: MidiMessage,
}

/// Central MIDI server: decouples senders (controllers) from clients
/// (instruments, sequencer).
#[derive(Debug, Default)]
pub struct MidiServer {
    active_targets: Vec<MidiTarget>,
    held: HashSet<(MidiTarget, u8)>,
    mode: HiloMode,
    next_branch: usize,
    weave_rule: Option<WeaveRule>,
    note_owners: HashMap<(u8, u8), Vec<Vec<MidiTarget>>>,
    pending_notes: usize,
    capacity_exceeded: bool,
    sustain_inputs: [bool; 16],
    sustained_targets: HashSet<MidiTarget>,
}

impl MidiServer {
    pub fn new(initial: Option<MidiTarget>) -> Self {
        Self {
            active_targets: initial.into_iter().collect(),
            held: HashSet::new(),
            mode: HiloMode::Layer,
            next_branch: 0,
            weave_rule: None,
            note_owners: HashMap::new(),
            pending_notes: 0,
            capacity_exceeded: false,
            sustain_inputs: [false; 16],
            sustained_targets: HashSet::new(),
        }
    }

    pub fn active_target(&self) -> Option<MidiTarget> {
        self.active_targets.first().copied()
    }

    /// Keys still owned after routing, including overlapping MIDI channels.
    pub fn held_keys(&self) -> impl Iterator<Item = (MidiTarget, u8)> + '_ {
        self.held.iter().copied()
    }

    pub fn active_targets(&self) -> &[MidiTarget] {
        &self.active_targets
    }

    /// Publishes a rule prepared outside audio; changing it releases previous
    /// notes before resetting to the first step.
    pub fn set_weave_rule(&mut self, rule: Option<WeaveRule>) -> Result<Vec<RoutedMidi>, String> {
        if rule
            .as_ref()
            .is_some_and(|rule| !rule.valid_for(self.active_targets.len()))
        {
            return Err("Weave: rule references a nonexistent branch".into());
        }
        if self.weave_rule == rule {
            return Ok(Vec::new());
        }
        let released = self.release_all();
        self.weave_rule = rule;
        self.next_branch = 0;
        Ok(released)
    }

    /// Switches the client subscribed to MIDI input. If the previous client had
    /// held notes, returns `NoteOff` messages directed to that previous client.
    pub fn focus(&mut self, target: Option<MidiTarget>) -> Vec<RoutedMidi> {
        self.focus_targets_mode(target, HiloMode::Layer)
    }

    /// Changes a Thread's distribution mode. Changing modes releases active notes
    /// before publishing the new route, avoiding NoteOff on a different branch.
    pub fn focus_targets_mode(
        &mut self,
        targets: impl IntoIterator<Item = MidiTarget>,
        mode: HiloMode,
    ) -> Vec<RoutedMidi> {
        let changed = self.mode != mode;
        let mut released = if changed {
            self.release_all()
        } else {
            Vec::new()
        };
        self.mode = mode;
        if changed {
            self.next_branch = 0;
        }
        released.extend(self.focus_targets(targets));
        released
    }

    /// Subscribes one or more clients simultaneously (e.g. two MIDI-armed tracks).
    /// Releases only notes held by clients that are no longer active.
    pub fn focus_targets(
        &mut self,
        targets: impl IntoIterator<Item = MidiTarget>,
    ) -> Vec<RoutedMidi> {
        let mut next = Vec::new();
        for target in targets {
            if !next.contains(&target) {
                next.push(target);
            }
        }
        if self.active_targets == next {
            return Vec::new();
        }
        self.capacity_exceeded = false;
        self.next_branch = 0;
        let mut released = Vec::new();
        for &previous in &self.active_targets.clone() {
            if !next.contains(&previous) {
                released.extend(self.release_target(previous));
            }
        }
        if self.sustain_inputs.contains(&true) {
            for &target in &next {
                if !self.active_targets.contains(&target) {
                    self.sustained_targets.insert(target);
                    released.push(RoutedMidi {
                        target,
                        message: MidiMessage::ControlChange { cc: 64, value: 127 },
                    });
                }
            }
        }
        self.active_targets = next;
        if self
            .weave_rule
            .as_ref()
            .is_some_and(|rule| !rule.valid_for(self.active_targets.len()))
        {
            self.weave_rule = None;
        }
        released
    }

    /// Publishes messages to the server.
    /// - `NoteOn` goes to all active clients and is recorded under their ownership.
    /// - `NoteOff` goes to the clients that started that note (even if focus changed),
    ///   preventing the previous instrument from getting stuck notes.
    /// - `AllNotesOff` releases all clients with active notes.
    pub fn publish(&mut self, messages: impl IntoIterator<Item = MidiMessage>) -> Vec<RoutedMidi> {
        self.publish_inputs(messages.into_iter().map(|message| MidiInputEvent {
            channel: 0,
            message,
        }))
    }

    pub fn publish_inputs(
        &mut self,
        inputs: impl IntoIterator<Item = MidiInputEvent>,
    ) -> Vec<RoutedMidi> {
        self.publish_with_members(inputs, &[])
    }

    /// Ordinary clients merge simultaneous equal keys. MPE clients need each
    /// channel's release, even while another channel still owns the same key.
    pub fn publish_with_members(
        &mut self,
        inputs: impl IntoIterator<Item = MidiInputEvent>,
        members: &[MidiTarget],
    ) -> Vec<RoutedMidi> {
        let mut routed = Vec::new();
        for MidiInputEvent { channel, message } in inputs {
            match message {
                MidiMessage::NoteOn { note, velocity } => {
                    if self.capacity_exceeded {
                        continue;
                    }
                    if !self.active_targets.is_empty() {
                        if self.pending_notes == MAX_PENDING_NOTES {
                            routed.extend(self.release_all());
                            self.capacity_exceeded = true;
                            continue;
                        }
                        let targets: Vec<_> = if self.mode == HiloMode::RoundRobin {
                            let index = self
                                .weave_rule
                                .as_ref()
                                .map(|rule| rule.branch_at(self.next_branch))
                                .unwrap_or(self.next_branch % self.active_targets.len());
                            let target = self.active_targets[index];
                            self.next_branch = self.next_branch.wrapping_add(1);
                            vec![target]
                        } else {
                            self.active_targets.clone()
                        };
                        self.note_owners
                            .entry((channel.min(15), note))
                            .or_default()
                            .push(targets.clone());
                        self.pending_notes += 1;
                        for target in targets {
                            self.held.insert((target, note));
                            routed.push(RoutedMidi {
                                target,
                                message: MidiMessage::NoteOn { note, velocity },
                            });
                        }
                    }
                }
                MidiMessage::NoteOff { note } => {
                    if self.capacity_exceeded {
                        continue;
                    }
                    let key = (channel.min(15), note);
                    if let Some(owners) = self.note_owners.get_mut(&key).and_then(Vec::pop) {
                        self.pending_notes -= 1;
                        if self.note_owners[&key].is_empty() {
                            self.note_owners.remove(&key);
                        }
                        for target in owners {
                            let still_owned =
                                self.note_owners.iter().any(|(&(_, held_note), slots)| {
                                    held_note == note
                                        && slots.iter().any(|slot| slot.contains(&target))
                                });
                            if still_owned {
                                if !members.contains(&target)
                                    || self.note_owners.get(&key).is_some_and(|owners| {
                                        owners.iter().any(|slot| slot.contains(&target))
                                    })
                                {
                                    continue;
                                }
                            } else {
                                self.held.remove(&(target, note));
                            }
                            routed.push(RoutedMidi {
                                target,
                                message: MidiMessage::NoteOff { note },
                            });
                        }
                    }
                }
                MidiMessage::ControlChange { cc, value } => {
                    if cc == 64 {
                        self.sustain_inputs[usize::from(channel.min(15))] = value >= 64;
                        let held = self.sustain_inputs.contains(&true);
                        for &target in &self.active_targets {
                            if held == self.sustained_targets.contains(&target) {
                                continue;
                            }
                            if held {
                                self.sustained_targets.insert(target);
                            } else {
                                self.sustained_targets.remove(&target);
                            }
                            routed.push(RoutedMidi {
                                target,
                                message: MidiMessage::ControlChange {
                                    cc: 64,
                                    value: if held { 127 } else { 0 },
                                },
                            });
                        }
                        continue;
                    }
                    for &target in &self.active_targets {
                        routed.push(RoutedMidi {
                            target,
                            message: MidiMessage::ControlChange { cc, value },
                        });
                    }
                }
                MidiMessage::PitchBend { bend } => {
                    for &target in &self.active_targets {
                        routed.push(RoutedMidi {
                            target,
                            message: MidiMessage::PitchBend { bend },
                        });
                    }
                }
                MidiMessage::ProgramChange { program } => {
                    for &target in &self.active_targets {
                        routed.push(RoutedMidi {
                            target,
                            message: MidiMessage::ProgramChange { program },
                        });
                    }
                }
                MidiMessage::AllNotesOff => {
                    routed.extend(self.release_all());
                }
            }
        }
        routed
    }

    /// Releases all held notes for a specific client.
    pub fn release_target(&mut self, target: MidiTarget) -> Vec<RoutedMidi> {
        let mut released = Vec::new();
        if self.sustained_targets.remove(&target) {
            released.push(RoutedMidi {
                target,
                message: MidiMessage::ControlChange { cc: 64, value: 0 },
            });
        }
        for owners in self.note_owners.values_mut() {
            for slot in owners {
                slot.retain(|owner| *owner != target);
            }
        }
        let mut notes: Vec<u8> = self
            .held
            .iter()
            .filter_map(|&(owner, note)| (owner == target).then_some(note))
            .collect();
        notes.sort_unstable();
        for &note in &notes {
            self.held.remove(&(target, note));
        }
        released.extend(notes.into_iter().map(|note| RoutedMidi {
            target,
            message: MidiMessage::NoteOff { note },
        }));
        released
    }

    /// Releases all held notes for all registered clients.
    pub fn release_all(&mut self) -> Vec<RoutedMidi> {
        self.next_branch = 0;
        self.note_owners.clear();
        self.pending_notes = 0;
        self.capacity_exceeded = false;
        self.sustain_inputs.fill(false);
        let mut released: Vec<_> = self
            .active_targets
            .iter()
            .filter(|target| self.sustained_targets.contains(target))
            .map(|&target| RoutedMidi {
                target,
                message: MidiMessage::ControlChange { cc: 64, value: 0 },
            })
            .collect();
        self.sustained_targets.clear();
        let mut entries: Vec<(MidiTarget, u8)> = self.held.drain().collect();
        entries.sort_by_key(|&(target, note)| {
            (
                note,
                self.active_targets
                    .iter()
                    .position(|candidate| *candidate == target)
                    .unwrap_or(usize::MAX),
            )
        });
        released.extend(entries.into_iter().map(|(target, note)| RoutedMidi {
            target,
            message: MidiMessage::NoteOff { note },
        }));
        released
    }

    /// Exposes the voice registry overflow state.
    /// The server silences output and waits for Stop/AllNotesOff before accepting more notes.
    pub fn capacity_exceeded(&self) -> bool {
        self.capacity_exceeded
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn independent_members_and_merged_receivers_can_be_layered() {
        let a = MidiTarget::Instrument(InstrumentId(1));
        let b = MidiTarget::Instrument(InstrumentId(2));
        let mut server = MidiServer::new(None);
        server.focus_targets([a, b]);
        let input = |channel, message| MidiInputEvent { channel, message };
        let on = MidiMessage::NoteOn {
            note: 60,
            velocity: 100,
        };
        let off = MidiMessage::NoteOff { note: 60 };
        assert_eq!(
            server
                .publish_with_members([input(1, on), input(2, on)], &[a])
                .len(),
            4
        );
        let first = server.publish_with_members([input(2, off)], &[a]);
        assert_eq!(
            first,
            vec![RoutedMidi {
                target: a,
                message: off
            }]
        );
        assert_eq!(server.publish_with_members([input(1, off)], &[a]).len(), 2);
        assert!(server.release_all().is_empty());
    }

    #[test]
    fn layer_keeps_channel_owners_when_one_target_leaves() {
        let a = MidiTarget::Instrument(InstrumentId(41));
        let b = MidiTarget::Instrument(InstrumentId(42));
        let mut server = MidiServer::new(None);
        server.focus_targets([a, b]);
        let input = |channel, message| MidiInputEvent { channel, message };
        for channel in [0, 1] {
            let on = server.publish_inputs([input(
                channel,
                MidiMessage::NoteOn {
                    note: 60,
                    velocity: 100,
                },
            )]);
            assert_eq!(on.len(), 2);
        }
        assert_eq!(
            server.focus_targets([b]),
            vec![RoutedMidi {
                target: a,
                message: MidiMessage::NoteOff { note: 60 }
            }]
        );
        assert!(
            server
                .publish_inputs([input(0, MidiMessage::NoteOff { note: 60 })])
                .is_empty()
        );
        assert_eq!(
            server.publish_inputs([input(1, MidiMessage::NoteOff { note: 60 })]),
            vec![RoutedMidi {
                target: b,
                message: MidiMessage::NoteOff { note: 60 }
            }]
        );
        assert!(server.release_all().is_empty());
    }

    #[test]
    fn round_robin_owner_registry_is_bounded_and_fails_silent() {
        let a = MidiTarget::Instrument(InstrumentId(41));
        let b = MidiTarget::Instrument(InstrumentId(42));
        let mut server = MidiServer::new(None);
        server.focus_targets_mode([a, b], HiloMode::RoundRobin);
        for _ in 0..MAX_PENDING_NOTES {
            server.publish([MidiMessage::NoteOn {
                note: 60,
                velocity: 100,
            }]);
        }
        assert_eq!(server.pending_notes, MAX_PENDING_NOTES);
        let released = server.publish([MidiMessage::NoteOn {
            note: 60,
            velocity: 100,
        }]);
        assert_eq!(released.len(), 2);
        assert!(
            released
                .iter()
                .all(|event| matches!(event.message, MidiMessage::NoteOff { note: 60 }))
        );
        assert!(server.capacity_exceeded());
        assert_eq!(server.pending_notes, 0);
        assert!(
            server
                .publish([MidiMessage::NoteOn {
                    note: 61,
                    velocity: 100
                }])
                .is_empty()
        );
        assert!(
            server
                .publish([MidiMessage::NoteOff { note: 60 }])
                .is_empty()
        );
        server.publish([MidiMessage::AllNotesOff]);
        assert!(!server.capacity_exceeded());
        assert_eq!(
            server
                .publish([MidiMessage::NoteOn {
                    note: 62,
                    velocity: 100
                }])
                .len(),
            1
        );
    }

    #[test]
    fn sustain_is_released_before_retiring_a_branch_and_restored_to_new_targets() {
        let a = MidiTarget::Instrument(InstrumentId(41));
        let b = MidiTarget::Instrument(InstrumentId(42));
        let c = MidiTarget::Instrument(InstrumentId(43));
        let mut server = MidiServer::new(None);
        server.focus_targets_mode([a, b], HiloMode::RoundRobin);
        server.publish([MidiMessage::ControlChange { cc: 64, value: 127 }]);
        server.publish([MidiMessage::NoteOn {
            note: 60,
            velocity: 100,
        }]);
        assert_eq!(
            server.focus_targets([b, c]),
            vec![
                RoutedMidi {
                    target: a,
                    message: MidiMessage::ControlChange { cc: 64, value: 0 }
                },
                RoutedMidi {
                    target: a,
                    message: MidiMessage::NoteOff { note: 60 }
                },
                RoutedMidi {
                    target: c,
                    message: MidiMessage::ControlChange { cc: 64, value: 127 }
                },
            ]
        );
        assert!(
            server
                .publish([MidiMessage::NoteOff { note: 60 }])
                .is_empty()
        );
        assert_eq!(
            server.publish([MidiMessage::AllNotesOff]),
            vec![
                RoutedMidi {
                    target: b,
                    message: MidiMessage::ControlChange { cc: 64, value: 0 }
                },
                RoutedMidi {
                    target: c,
                    message: MidiMessage::ControlChange { cc: 64, value: 0 }
                },
            ]
        );
    }

    #[test]
    fn releasing_one_input_channel_does_not_release_another_channels_sustain() {
        let target = MidiTarget::Instrument(InstrumentId(41));
        let mut server = MidiServer::new(Some(target));
        let input = |channel, message| MidiInputEvent { channel, message };
        assert_eq!(
            server
                .publish_inputs([input(0, MidiMessage::ControlChange { cc: 64, value: 127 })])
                .len(),
            1
        );
        assert!(
            server
                .publish_inputs([input(1, MidiMessage::ControlChange { cc: 64, value: 127 })])
                .is_empty()
        );
        assert!(
            server
                .publish_inputs([input(0, MidiMessage::ControlChange { cc: 64, value: 0 })])
                .is_empty()
        );
        assert_eq!(
            server.publish_inputs([input(1, MidiMessage::ControlChange { cc: 64, value: 0 })]),
            vec![RoutedMidi {
                target,
                message: MidiMessage::ControlChange { cc: 64, value: 0 }
            }]
        );
    }

    #[test]
    fn tejer_live_route_is_identical_for_batched_and_split_input() {
        let targets = [41, 42, 43].map(|id| MidiTarget::Instrument(InstrumentId(id)));
        let mut input = vec![MidiInputEvent {
            channel: 2,
            message: MidiMessage::ControlChange { cc: 64, value: 127 },
        }];
        for note in 60..66 {
            input.push(MidiInputEvent {
                channel: 2,
                message: MidiMessage::NoteOn {
                    note,
                    velocity: 100,
                },
            });
        }
        input.push(MidiInputEvent {
            channel: 2,
            message: MidiMessage::PitchBend { bend: 2048 },
        });
        for note in (60..66).rev() {
            input.push(MidiInputEvent {
                channel: 2,
                message: MidiMessage::NoteOff { note },
            });
        }
        input.push(MidiInputEvent {
            channel: 2,
            message: MidiMessage::ControlChange { cc: 64, value: 0 },
        });
        let mut whole = MidiServer::new(None);
        whole.focus_targets_mode(targets, HiloMode::RoundRobin);
        let expected = whole.publish_inputs(input.iter().copied());
        let owners: Vec<_> = expected
            .iter()
            .filter_map(|event| {
                matches!(event.message, MidiMessage::NoteOn { .. }).then_some(event.target)
            })
            .collect();
        assert_eq!(
            owners,
            [
                targets[0], targets[1], targets[2], targets[0], targets[1], targets[2]
            ]
        );
        for partition in [1, 2, 3, 5] {
            let mut split = MidiServer::new(None);
            split.focus_targets_mode(targets, HiloMode::RoundRobin);
            let actual: Vec<_> = input
                .chunks(partition)
                .flat_map(|chunk| split.publish_inputs(chunk.iter().copied()))
                .collect();
            assert_eq!(actual, expected);
            assert!(split.release_all().is_empty());
        }
    }

    #[test]
    fn prepared_weave_routes_three_branches_and_releases_original_owners() {
        let targets = [1, 2, 3].map(|n| MidiTarget::Instrument(InstrumentId(n)));
        let mut server = MidiServer::new(None);
        server.focus_targets_mode(targets, HiloMode::RoundRobin);
        server
            .set_weave_rule(Some(WeaveRule::new(vec![0, 2, 1]).unwrap()))
            .unwrap();
        let owners: Vec<_> = (60..66)
            .map(|note| {
                server.publish([MidiMessage::NoteOn {
                    note,
                    velocity: 100,
                }])[0]
                    .target
            })
            .collect();
        assert_eq!(
            owners,
            [
                targets[0], targets[2], targets[1], targets[0], targets[2], targets[1]
            ]
        );
        for note in (60..66).rev() {
            assert_eq!(
                server.publish([MidiMessage::NoteOff { note }])[0].target,
                owners[(note - 60) as usize]
            );
        }
        assert!(
            server
                .set_weave_rule(Some(WeaveRule::new(vec![3]).unwrap()))
                .is_err()
        );
    }

    #[test]
    fn round_robin_releases_the_branch_that_received_each_press() {
        let a = MidiTarget::Instrument(InstrumentId(41));
        let b = MidiTarget::Instrument(InstrumentId(42));
        let mut server = MidiServer::new(None);
        server.focus_targets_mode([a, b], HiloMode::RoundRobin);
        assert_eq!(
            server.publish([MidiMessage::NoteOn {
                note: 60,
                velocity: 100
            }])[0]
                .target,
            a
        );
        assert_eq!(
            server.publish([MidiMessage::NoteOn {
                note: 60,
                velocity: 100
            }])[0]
                .target,
            b
        );
        assert_eq!(
            server.publish([MidiMessage::NoteOff { note: 60 }])[0].target,
            b
        );
        assert_eq!(
            server.publish([MidiMessage::NoteOff { note: 60 }])[0].target,
            a
        );
        assert!(server.release_all().is_empty());
    }

    #[test]
    fn round_robin_repeated_pitch_waits_for_last_press_on_the_same_branch() {
        let a = MidiTarget::Instrument(InstrumentId(41));
        let b = MidiTarget::Instrument(InstrumentId(42));
        let mut server = MidiServer::new(None);
        server.focus_targets_mode([a, b], HiloMode::RoundRobin);
        for _ in 0..3 {
            server.publish([MidiMessage::NoteOn {
                note: 60,
                velocity: 100,
            }]);
        }
        assert!(
            server
                .publish([MidiMessage::NoteOff { note: 60 }])
                .is_empty()
        );
        assert_eq!(
            server.publish([MidiMessage::NoteOff { note: 60 }])[0].target,
            b
        );
        assert_eq!(
            server.publish([MidiMessage::NoteOff { note: 60 }])[0].target,
            a
        );
        assert!(server.release_all().is_empty());
    }

    #[test]
    fn round_robin_pairs_repeated_pitch_with_its_input_channel() {
        let a = MidiTarget::Instrument(InstrumentId(41));
        let b = MidiTarget::Instrument(InstrumentId(42));
        let mut server = MidiServer::new(None);
        server.focus_targets_mode([a, b], HiloMode::RoundRobin);
        let input = |channel, message| MidiInputEvent { channel, message };
        assert_eq!(
            server.publish_inputs([input(
                0,
                MidiMessage::NoteOn {
                    note: 60,
                    velocity: 100
                }
            )])[0]
                .target,
            a
        );
        assert_eq!(
            server.publish_inputs([input(
                1,
                MidiMessage::NoteOn {
                    note: 60,
                    velocity: 100
                }
            )])[0]
                .target,
            b
        );
        assert_eq!(
            server.publish_inputs([input(0, MidiMessage::NoteOff { note: 60 })]),
            vec![RoutedMidi {
                target: a,
                message: MidiMessage::NoteOff { note: 60 }
            }]
        );
        assert_eq!(
            server.publish_inputs([input(1, MidiMessage::NoteOff { note: 60 })]),
            vec![RoutedMidi {
                target: b,
                message: MidiMessage::NoteOff { note: 60 }
            }]
        );
        assert!(server.release_all().is_empty());
    }

    #[test]
    fn removed_branch_discards_its_late_release_on_the_original_channel() {
        let a = MidiTarget::Instrument(InstrumentId(41));
        let b = MidiTarget::Instrument(InstrumentId(42));
        let mut server = MidiServer::new(None);
        server.focus_targets_mode([a, b], HiloMode::RoundRobin);
        let input = |channel, message| MidiInputEvent { channel, message };
        server.publish_inputs([input(
            0,
            MidiMessage::NoteOn {
                note: 60,
                velocity: 100,
            },
        )]);
        server.publish_inputs([input(
            1,
            MidiMessage::NoteOn {
                note: 60,
                velocity: 100,
            },
        )]);
        assert_eq!(
            server.focus_targets_mode([b], HiloMode::RoundRobin),
            vec![RoutedMidi {
                target: a,
                message: MidiMessage::NoteOff { note: 60 }
            }]
        );
        assert!(
            server
                .publish_inputs([input(0, MidiMessage::NoteOff { note: 60 })])
                .is_empty()
        );
        assert_eq!(
            server.publish_inputs([input(1, MidiMessage::NoteOff { note: 60 })]),
            vec![RoutedMidi {
                target: b,
                message: MidiMessage::NoteOff { note: 60 }
            }]
        );
    }

    #[test]
    fn removing_one_round_robin_branch_keeps_the_other_note_held() {
        let a = MidiTarget::Instrument(InstrumentId(41));
        let b = MidiTarget::Instrument(InstrumentId(42));
        let mut server = MidiServer::new(None);
        server.focus_targets_mode([a, b], HiloMode::RoundRobin);
        server.publish([MidiMessage::NoteOn {
            note: 60,
            velocity: 100,
        }]);
        server.publish([MidiMessage::NoteOn {
            note: 62,
            velocity: 100,
        }]);
        assert_eq!(
            server.focus_targets_mode([b], HiloMode::RoundRobin),
            vec![RoutedMidi {
                target: a,
                message: MidiMessage::NoteOff { note: 60 },
            }]
        );
        assert_eq!(
            server.publish([MidiMessage::NoteOff { note: 62 }])[0].target,
            b
        );
        assert!(
            server
                .publish([MidiMessage::NoteOff { note: 60 }])
                .is_empty()
        );
    }

    #[test]
    fn late_release_of_removed_branch_does_not_release_same_pitch_on_another() {
        let a = MidiTarget::Instrument(InstrumentId(41));
        let b = MidiTarget::Instrument(InstrumentId(42));
        let mut server = MidiServer::new(None);
        server.focus_targets_mode([a, b], HiloMode::RoundRobin);
        for _ in 0..2 {
            server.publish([MidiMessage::NoteOn {
                note: 60,
                velocity: 100,
            }]);
        }
        assert_eq!(
            server.focus_targets_mode([a], HiloMode::RoundRobin),
            vec![RoutedMidi {
                target: b,
                message: MidiMessage::NoteOff { note: 60 },
            }]
        );
        assert!(
            server
                .publish([MidiMessage::NoteOff { note: 60 }])
                .is_empty()
        );
        assert_eq!(
            server.publish([MidiMessage::NoteOff { note: 60 }]),
            vec![RoutedMidi {
                target: a,
                message: MidiMessage::NoteOff { note: 60 },
            }]
        );
    }

    #[test]
    fn switching_focus_releases_notes_on_the_previous_client() {
        let piano = MidiTarget::Instrument(InstrumentId(1));
        let seq = MidiTarget::Sequencer;
        let mut server = MidiServer::new(Some(piano));

        let routed = server.publish([MidiMessage::NoteOn {
            note: 60,
            velocity: 100,
        }]);
        assert_eq!(
            routed,
            vec![RoutedMidi {
                target: piano,
                message: MidiMessage::NoteOn {
                    note: 60,
                    velocity: 100
                }
            }]
        );

        let handoff = server.focus(Some(seq));
        assert_eq!(
            handoff,
            vec![RoutedMidi {
                target: piano,
                message: MidiMessage::NoteOff { note: 60 }
            }]
        );
        assert_eq!(server.active_target(), Some(seq));
        assert!(
            server
                .publish([MidiMessage::NoteOff { note: 60 }])
                .is_empty()
        );
    }

    #[test]
    fn retrigger_after_focus_change_keeps_the_new_owner() {
        let piano = MidiTarget::Instrument(InstrumentId(1));
        let sampler = MidiTarget::Instrument(InstrumentId(2));
        let mut server = MidiServer::new(Some(piano));
        server.publish([MidiMessage::NoteOn {
            note: 60,
            velocity: 100,
        }]);
        assert_eq!(server.focus(Some(sampler))[0].target, piano);
        assert_eq!(
            server.publish([MidiMessage::NoteOn {
                note: 60,
                velocity: 80
            }])[0]
                .target,
            sampler
        );
        assert_eq!(
            server.publish([MidiMessage::NoteOff { note: 60 }]),
            vec![RoutedMidi {
                target: sampler,
                message: MidiMessage::NoteOff { note: 60 },
            }]
        );
        assert!(server.release_all().is_empty());
    }

    #[test]
    fn stop_discards_the_late_physical_note_off() {
        let target = MidiTarget::Instrument(InstrumentId(2));
        let mut server = MidiServer::new(Some(target));
        server.publish([MidiMessage::NoteOn {
            note: 64,
            velocity: 90,
        }]);
        assert_eq!(server.release_all().len(), 1);
        assert!(
            server
                .publish([MidiMessage::NoteOff { note: 64 }])
                .is_empty()
        );
        assert_eq!(
            server.publish([MidiMessage::NoteOn {
                note: 64,
                velocity: 90
            }])[0]
                .target,
            target
        );
        assert_eq!(
            server.publish([MidiMessage::NoteOff { note: 64 }])[0].target,
            target
        );
    }

    #[test]
    fn without_active_client_messages_are_dropped_cleanly() {
        let mut server = MidiServer::new(None);
        let routed = server.publish([MidiMessage::NoteOn {
            note: 64,
            velocity: 90,
        }]);
        assert!(routed.is_empty());
    }

    #[test]
    fn raw_midi_bytes_parse_notes_cc_and_pitch_bend() {
        assert_eq!(
            MidiMessage::from_bytes(&[0x90, 60, 100]),
            Some(MidiMessage::NoteOn {
                note: 60,
                velocity: 100
            })
        );
        assert_eq!(
            MidiMessage::from_bytes(&[0x90, 60, 0]),
            Some(MidiMessage::NoteOff { note: 60 })
        );
        assert_eq!(
            MidiMessage::from_bytes(&[0xB0, 64, 127]),
            Some(MidiMessage::ControlChange { cc: 64, value: 127 })
        );
        assert_eq!(
            MidiMessage::from_bytes(&[0xE0, 0x00, 0x40]),
            Some(MidiMessage::PitchBend { bend: 0 })
        );
        assert_eq!(
            MidiMessage::input_from_bytes(&[0x91, 60, 100]),
            Some(MidiInputEvent {
                channel: 1,
                message: MidiMessage::NoteOn {
                    note: 60,
                    velocity: 100
                },
            })
        );
        assert_eq!(
            MidiMessage::input_from_bytes(&[0x81, 60, 0]),
            Some(MidiInputEvent {
                channel: 1,
                message: MidiMessage::NoteOff { note: 60 }
            })
        );
    }

    #[test]
    fn two_active_targets_receive_notes_and_partial_unfocus_releases_only_removed() {
        let a = MidiTarget::Instrument(InstrumentId(1));
        let b = MidiTarget::Instrument(InstrumentId(2));
        let mut server = MidiServer::new(None);
        assert!(server.focus_targets([a, b]).is_empty());
        assert_eq!(server.active_targets(), &[a, b]);

        let on = server.publish([MidiMessage::NoteOn {
            note: 60,
            velocity: 100,
        }]);
        assert_eq!(
            on,
            vec![
                RoutedMidi {
                    target: a,
                    message: MidiMessage::NoteOn {
                        note: 60,
                        velocity: 100
                    }
                },
                RoutedMidi {
                    target: b,
                    message: MidiMessage::NoteOn {
                        note: 60,
                        velocity: 100
                    }
                },
            ]
        );

        let handoff = server.focus_targets([b]);
        assert_eq!(
            handoff,
            vec![RoutedMidi {
                target: a,
                message: MidiMessage::NoteOff { note: 60 }
            }]
        );
        assert_eq!(
            server.publish([MidiMessage::NoteOff { note: 60 }]),
            vec![RoutedMidi {
                target: b,
                message: MidiMessage::NoteOff { note: 60 }
            }]
        );
    }
}
