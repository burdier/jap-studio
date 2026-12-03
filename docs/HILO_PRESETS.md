# Thread (Hilo) Preset: File Contract (PR-10)

A preset describes **a Thread (Hilo) group and its branches**. It is not a
project: it does not store clips, transport position, MIDI arm states, sounding
voices, or physical output settings. Loading it prepares new instances and
publishes the entire group only after validating resources, plugins, FX, and
connections.

## File and Version

The planned extension is `.hayhilo`. The file will contain a header with
signature `HAYHILO`, major version `1`, manifest length, and binary block
lengths. The manifest uses a Loro document, matching the existing musical
projection. Opaque plugin states live in separate blocks; no blob is interpreted
as Lua or copied into an audio callback. An unknown major version is rejected
without modifying the session. Size limits and checksum are verified before
allocating or loading any instance.

## Identity and Contents

| Field | Contract |
|---|---|
| `group` | Name, mode (`layer`/`round_robin`), and Weave sequence of 1–64 steps |
| `branches` | Ordered list of 2–16 branches with name, track type, level, pan, mute, solo, and FX |
| `instrument.type` | Stable type identifier (`hay.piano`, `hay.sampler`, or VST3 CID), never the session's `InstrumentId` |
| `instrument.state` | Serializable parameters and reference to a VST3 state block when supported by the plugin |
| `resource` | Reference to a SoundFont, sample, or bundle with path and fingerprint; the external file is not implicitly embedded |
| `lua` | Package ID and version, plus allowed parameters; neither a VM nor source code outside the package is stored |
| `connections` | Local branch indices and typed ports; cycles, types, and limits are validated before publishing |

The `TrackId`, `InstrumentId`, and `FxId` values in the file are
**preset-local**. Every load assigns fresh IDs and remaps all internal
references. Duplicating a Thread uses the same in-memory loading path, so the
two copies never share mutable state for instruments, FX, or scripts. Branch
order is part of the sound: changing it changes the meaning of the Weave
sequence.

## Capture and Restoration

VST3 state capture is requested on the component/controller owner thread while
the processor is stopped. Component and controller `getState` blobs are saved
separately; during restoration they are loaded before activating the processor,
and the controller is synchronized. An operation never queries an `IComponent`
while the callback is processing it. A plugin that does not implement the
required state must declare it and block the entire preset, without substituting
another instrument.

Loading checks version, size, references, plugins, resources, and topology;
prepares each instance outside the callback; assigns IDs; and validates a
complete candidate before replacing the group. If anything fails, it reports the
missing resource or type and keeps the current group. Saving writes a temporary
file in the same directory and publishes the complete file via atomic rename.

## Current Status

This format is a contract for the next increment. `ProjectDoc` already stores a
Thread's mode, sequence, and musical structure, but the UI does not yet save
presets or full sessions. The VST3 host does not yet expose state capture and
restoration; its external resources and Lua instances require the preparation
path described above.
