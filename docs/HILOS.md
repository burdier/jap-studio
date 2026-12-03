# Threads (Hilos): Identity and Branch Contract (PR-07, Fixed Route)

A **Thread** (Hilo) is a musical container for a track. It receives MIDI events,
sends them to instrument branches, and sums audio from the branches on the
existing transport. It is neither an OS thread nor a plugin instance. The
initial implementation may traverse branches sequentially within the same audio
callback.

## Identities

| Identity | What it represents | Rule |
|---|---|---|
| `TrackId` | Container track or child track used as a branch | Stable across reordering; a branch belongs to a single container |
| `InstrumentId` | Concrete instrument instance | Never shared across branches; two copies of a plugin have distinct IDs and state |
| `FxId` | Node in a branch's FX chain | Preserves existing series/parallel semantics and bypass state |
| `NoteId` | Note in a MIDI clip | Its NoteOn and NoteOff stay on the same branch, even after other notes |
| Port | Typed input or output of a route | Its identity belongs to the Thread's plan; it does not replace the IDs above |

A plugin type or class describes **what to load**; `InstrumentId` identifies
**which instance sounds**. A branch's display name can change without altering
any connection. Duplicating a branch requires a new instrument before publishing
the plan; copying an `InstrumentId` would produce two owners of the same voice.

## Ports and Routing

The minimal route supports two domains:

| Port | Data | Valid connections |
|---|---|---|
| `Events` | MIDI events with channel, note, and frame offset | Thread input → instrument input |
| `Audio` | Stereo frames at the output sample rate | Instrument output or clip audio → branch FX → summer |

An **instrument branch** converts `Events` into `Audio`. An **audio branch**
receives `Audio` and does not consume notes. Existing FX receive and return
`Audio`; their series/parallel containers preserve current ordering and summing.
An `Audio → Events` wire, a cycle, or a reference to a nonexistent ID
invalidates the plan. Full validation and preparation happen outside the
callback. If they fail, the last valid plan is kept and the error is reported
without publishing a partial route.

The prepared plan fixes the order, resources, and buffers for each branch. The
callback only processes the block's events, executes branches in that order, and
sums their outputs. It does not open plugins, decode files, allocate buffers, or
call GPUI timers. All branches read the same absolute frame, BPM, time
signature, and transport loop. **Thread does not promise multicore execution.**

## Note Distribution

`Layer` sends every NoteOn to all enabled instrument branches. `RoundRobin`
sends each NoteOn to the next enabled branch in the visible branch order,
wrapping back to the start after the last one. Each NoteOff returns to the
branch or branches that received that NoteOn. The mapping uses `NoteId` for
clips; for physical MIDI, which carries no such ID, a per-pitch stack is
maintained for repeated keypresses. CCs and global controls are broadcast to
instrument branches; an audio branch does not receive MIDI.

For this PR, round robin is a simple input option on the Thread. **Weave**
(Tejer) can later add richer rules, patterns, probabilities, and musical state
without changing note ownership or the transport.

## Level, Bypass, and Lifecycle

Each branch retains its own level, pan, FX, and mute. Changing a branch's level
does not affect its siblings. Muting a branch keeps processing its voice and
tails at zero output gain, allowing it to be unmuted without rebuilding.
Removing a branch from live MIDI targets releases only its notes. In this first
pass, any structural edit stops Play and releases all notes before publishing
the new plan; it does not yet preserve sound tails from a removed branch.
Validation occurs before committing the edit, and no plugin destruction or
expensive work runs in the callback.

The UI and Lua describe the same composition by IDs. Both go through the same
validation before committing. Saving a musical document does not imply saving
external resources or plugin state until those contracts exist.

## PR-07 Closing Criteria

- Two distinct instruments play layered inside a container track, and their
  levels can be adjusted independently.
- Round robin alternates NoteOn and returns NoteOff to the original branch,
  including for repeated notes of the same pitch.
- An invalid route leaves the active plan intact. Disarming a live MIDI branch
  does not release another branch's notes; structural edits stop Play.
- Lua and Track FX display and edit the same Thread; audio tests do not require
  opening a physical device.

## Fixed-Route Closure

All four criteria above are implemented. `musical::hilo` validates the route;
`musical::arrangement_midi::hilo` preserves the branch for NoteOff;
`audio::playback::mix` sums two SoundFont voices with independent levels plus
WAV; `track.template.hilo` and Track FX edit the group via the same IDs. The
tests `fixed_route_has_typed_ports_and_rejects_invalid_branches`,
`round_robin_keeps_each_release_on_its_note_on_branch`,
`layer_hilo_sums_two_soundfonts_and_wav_with_independent_branch_levels`, and
`round_robin_template_groups_existing_instruments` cover these contracts without
opening a physical device.

PR-07 closure applies to this fixed topology, which is usable and audible.
Editable port connections (PR-12), creating instances from Lua (PR-10), and
preserving tails when removing a branch (PR-09) require follow-up increments;
they are not presented here as implemented capabilities. Visible status is
tracked in [`PROTOTYPE.md`](PROTOTYPE.md) and [`index.html`](../index.html).
