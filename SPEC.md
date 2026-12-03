# Hay / Elevate — High-Level Specification

**Vision.** Native DAW in Rust + GPUI, keyboard-operable and user-extensible.
Elevate lets you build musical tools by connecting reusable pieces.
We will develop the engine in small steps, reviewing each function together and reusing DSP libraries.
The guiding philosophy is **always at the top of [README.md](README.md)**: plugins from the ground up,
components composed of primitives, real mappings, REAPER-style invocable actions, and observable events.
The piano is the first concrete instrument; the formal plugin registry and the action/event bus
remain pending.

## Elevate Vocabulary

- **Plugin:** extension that registers capabilities with the host: primitives, components, parameters, and actions.
- **Primitive:** unit of audio/control signal processing or generation. The current contract
  implements stereo audio transformations; control sources such as LFOs are a future goal.
- **Parameter:** value that governs an operation, with an identifier, unit, bounds, and initial value.
- **Component:** composition of primitive instances with connections and exposed parameters.
  It may be a chain or, later, a graph; composing does not always imply summing signals.
- **Control / view:** visual or keyboard representation bound to a parameter or action.
  Its appearance belongs to the design system; processing also works without a UI.
- **Mapping:** effective connection from a source to an addressable parameter, with range, depth,
  and an explicit relationship to the base value. Example: `LFO.output → jeyeq.filter.res`.
- **Action:** requested operation executable from different inputs; **event:** notification
  of a result, change, or error. Continuous modulation belongs to signal processing.

## Families by What Changes in the Waveform

| Property | Candidate operations |
| --- | --- |
| Amplitude and its evolution | **Volume**, applied envelope, compression, limiting |
| Frequency / pitch | Frequency shifting, pitch shifting |
| Timbre / spectrum / shape | Filtering, equalization, saturation, waveshaping |
| Phase / polarity | Polarity inversion, phase rotation |
| Time / duration | Delay, time-stretching |
| Spatial distribution | Panning, balance, stereo width |

An operation may belong to multiple families. An LFO generates control; an analyzer observes.
In **jeyeq**, a filter and a volume could compose `input → filter → Volume → output`;
frequency and Q/resonance are parameters of the filter, not independent processors just because they have knobs.

## Contract and First Increment

`Volume` uses **FunDSP** for stereo gain and smoothing. It exposes `gain` between `0` and `2`
(`1` = unity / no change), bypass, and metadata. `Component` connects instances in series, each with
a local stable ID. Events target that ID and a parameter. Audio is processed in blocks,
separate from GPUI. Built-in and third-party components will share the same contract;
for now, extensions are compiled Rust. The plugin host/registry, shared action catalog,
event emission, and mappings do not exist yet. WASM/C++/JS adapters are later plans.

## Interface and Configuration

Arrangement with track controls on the left: name, pan, volume, mute/solo/arm, and `|+|`
for effects/instruments; timeline on the right. This iteration excludes the Browser
and bottom Device Chain. The sequencer is a module of the DAW. Interaction will include a visible mode,
Vim motions, and visual labels to jump to controls; the computer keyboard already plays notes
in the Instrument view. External MIDI keyboard support will be defined separately.
`~/.jaybu.profile` holds visual tokens for future importable themes and a theme picker.
`~/.hayrc` is reserved for preferences and mappings. Bars, tempo, subdivisions, and triplets
belong to the musical time domain, independent of the visual grid and DSP primitives.

## Status and Evolution

**Implemented:** Arrangement with GPUI canvas (lanes, ruler, cursor, zoom, and scroll), mono/stereo
clip import with Symphonia, waveform, CPAL output, and Volume/bypass controls.
Sample piano using RustySynth and the Upright Piano KW SoundFont, signal path
`note → SoundFont → Volume → Master → CPAL`, computer keyboard, and clickable keys.
Elevate keeps its headless library, serial chain, and offline demo. It also exports
`musical`: tick-based patterns, constant-tempo timing, and a frame-window scheduler.
The Pattern view edits notes/velocity across four slots and loops them via a frame-based plan,
transport inside the callback, and synthesized percussion. Clip, piano, and pattern
open mutually exclusive streams. Mixer is still a mock. The piano is decoupled from the view:
`src/instruments/piano.rs` owns the player and sustained notes, and the UI renders the
descriptor from `elevate::catalog`. The `[+]` button, `a` key, and `:add` open a headless
picker for instruments, primitives, components, and actions; picking the piano assigns it to
the target track via `musical::track`. Code is separated into `src/ui/`, `src/instruments/`,
`src/audio/`, `src/musical/`, and `src/catalog.rs`; `main.rs` only starts the application.
**Current limits:** 120 BPM, one clip in memory, one pattern, a single piano instance that
moves between tracks, percussion without samples, immutable plan during playback, picker
without a plugin host or instance creation, output at the file's original or device default
sample rate; no resampling, multitrack mixing, external MIDI, recording, or saving.
Upcoming libraries will be chosen together with the user.
**Priority:** native sequencer inspired by Hydrogen. A musical engine independent of its views,
a single transport, and a shared CPAL output. Allow multiple piano instances per track,
unify audio and RT communication, replace synthesis with drum samples, allow hot plan updates,
and add configurable looping and versioned persistence.
Hydrogen serves as reference only; there is no FFI integration or code borrowed from it.
Debugger, plugin hosting, and scripting will come later. Inspection will use snapshots.

Implementation and run guide: [README.md](README.md).
Current contracts: [Architecture](docs/ARCHITECTURE.md).
Next work: [Prototype](docs/PROTOTYPE.md).
