# Track Visualizations and Modulation

## Implemented Increment: Hay Spectrum

In `[+]`, search for **Hay Spectrum**, or run `:fx.spectrum`. It inserts after the
selected node (or inside it if it is a container) and appears in the existing FX tree.
You can arrange `Spectrum → VST3 → Spectrum` and compare both panels below the tree.
Renaming, duplicating, moving, deleting, and bypassing use the same FX actions.
`< >` cycles through spectrum, waveform, logarithmic spectrogram, linear spectrogram, and
peak/RMS level; `↺` clears that instance's measurements. Actions:
`fx.spectrum.next`, `fx.spectrum.previous`, `fx.spectrum.reset`.

The spectrogram views are inspired by
[resonators](https://github.com/jhartquist/resonators); they are implemented using the
already installed RealFFT without adding that dependency or claiming equivalence to
Resonate/CQT. 2048-sample FFT: logarithmic scaling does not increase low-frequency
resolution. Time is horizontal and frequency is vertical; intensity range −80…0 dBFS,
using theme colors. History spans 128 windows, so its time span varies with the actual
sample rate. Level shows per-channel peak/RMS, with no VU or LUFS calibration. The piano
uses the same panel.

Works across current audio clip, piano, sampler, and VST3 instrument signal paths.
Insertion on groups is rejected because group audio buses do not exist yet; standalone
drum pattern audition does not pass through Track FX. This does not add multitrack
mixing, sidechains, track header views, free LFO routing, or a second transport. Nodes
persist in Loro; view mode, history, and capture stay transient visual state.
The queue drops measurements when full and discards discontinuous history, preserving
audio. For Utility chains without VST3, the scalar output ramp is preserved and a copy
with the target gains is tapped, avoiding level changes when inserting the analyzer.

Build verified with `cargo check --all-targets --locked`; tests were not run.

## Standalone Spectro (Design for Future Increments)

**Spectro** will be a Hay analysis device, not part of the piano. It is placed at any
point in a track or bus chain, or connected as a tap without altering audio. It receives
stereo audio and, optionally, a control signal to overlay an LFO/automation curve. Its
metering modules produce snapshots for spectrum, waveform, peak/RMS, and—once integration
and calibration are defined—LUFS. Its current panel becomes a view of the device; the
same snapshot can be displayed in track headers, mixer channel strips, or an expanded
window. An EQ's frequency response curve comes from the EQ's parameters and renders as a
separate layer, not from Spectro.

Routing is expressed using typed ports and stable addresses:

```text
SignalPort = Audio(channels) | Note | Control | Telemetry
SignalSource = Track(TrackId) | Bus(BusId) | DeviceOutput(DeviceId, PortId)
SignalRoute { source, destination: (DeviceId, PortId) }
ProcessEvent { frame_offset, ParameterValue | ParameterModulation | Note | Transport }
```

Route and topology edits happen outside the callback. The engine receives a prepared
plan, processes by blocks/frames, and publishes bounded telemetry back to the UI; it never
sends GPUI types or heap allocations to the audio thread. The current
`Device::process(&mut [StereoFrame])` and FX chain have neither ports nor multiple inputs:
enabling free routing, sidechains, and placing Spectro anywhere **does require extending
that infrastructure**. The first increment can be a stereo pre/post FX tap without
introducing the full general graph.

This internal contract draws inspiration from **CLAP** and **VST3** buses/events, without
exposing their types inside `musical` or the UI. The host translates audio ports,
note/transport events, and parameters from each format into Hay's contract. CLAP
distinguishes base parameter values from modulation; for VST3, the adapter delivers
changes through per-block parameter queues. Native plugin IDs live inside the adapter,
mapped to stable project IDs.

## UI Decision

An optional visual slot per track header. The user picks **None**, **VU/Peak**,
**Spectrum**, **Waveform**, **EQ Curve**, or **Modulation Curve** from the track menu.
All modes share the frame and controls of `ui/components/spectrum.rs`, while each consumes
different data. The slot hides when a track is collapsed and scales with the existing
track height. Selection is per `TrackId`, not per row.

The panel does not query CPAL, `Piano`, `FxChain`, or the audio callback. It consumes a
visual snapshot: mode, values, units, color, availability state, and revision. A track
without an available audio tap displays "No signal available", never a fake meter.
Global appearance preferences belong in the user profile; per-track selection belongs in
the project once project persistence covers it. Until then, it lives in
`TrackPresentation` for the session.

The same compact slot exists **inside the Track header and the mixer channel header**:
`Track header [Level/Visualizer]` and `Mixer channel [Insert visual FX]`.
**Insert visual FX** adds Spectro to that track's chain and opens its view; if already
present, it binds to the existing view. Each surface stores its own mode and size, while
both subscribe to the same `DeviceId` and snapshot. Switching from Spectrum to Level does
not create another processor or alter audio. The insert button uses the existing FX
action/catalog, and later the host adapter will allow displaying telemetry from CLAP/VST3
plugins when exposed; the UI keeps the same internal port and event contract.

## Audio Data

- **VU/Peak:** per-channel peak and RMS measured after the track chain. True VU requires
  its own reference/calibration and integration time; until those are defined, the visible
  label must be "Level"/"Peak", not VU.
- **Spectrum/Waveform:** reuse `audio/analyzer` and its bounded queue; FFT and downsampling
  stay outside the callback. Activate taps only for visible views.
- **EQ/Filter curve:** compute frequency response directly from the processor's parameters,
  even without audio. Measured spectrum can appear behind it as an optional layer.
- The piano already supplies spectrum data. Other track types wait for a shared mixing
  path with per-track metering; never wire one track header to another track's output.

## Modulation Contract

Existing MIDI Learn already maps notes and CCs to several mixer and piano controls. To
extend mapping, a physical button triggers an action on its press edge, and a knob writes
the base value of a parameter address. An LFO can target that same address with its own
depth. Loro will store the route, rhythmic division, and depth. Each engine evaluates the
curve against its audio clock—including during export—so only one edit needs to be sent
when the LFO changes.

An LFO source is neither an audio effect nor a visualization. It lives in project state
and outputs a normalized bipolar control signal in `[-1, 1]` driven by transport frames.
Its identity is stable (`ModSourceId`), as is the target address:

```text
ParameterAddress { track: TrackId, device: Instrument(InstrumentId) | Fx(FxId) | Track,
                   parameter: ParameterId }
ModRoute { source: ModSourceId, target: ParameterAddress,
           depth: -1..1, enabled: bool }
Lfo { shape, rate: Hertz | BeatDivision, phase, retrigger, polarity }
```

Each parameter retains a **base value**. At each control interval, the engine sums
modulation in the normalized domain, clamps to the valid range, and converts to real
units. Cutoff conversion must be logarithmic; booleans and enums are not modulated in the
first increment. Route changes are prepared off the audio thread and published through the
engine's safe publication mechanism. The UI renders the base value, modulated range, and
effective value separately.

For a user-drawn curve, the LFO shape can be an immutable list of `(phase 0..1, value -1..1)`
points with declared interpolation. Editing produces a new version; the engine never
receives mutable points from GPUI. The panel graph can display the intended shape without
waiting for audio samples.

## Proposed Interaction

1. Create **Hay LFO** in the track's device/modulator tree.
2. Drag its handle onto a parameter control or choose **Map LFO** from the parameter's
   context menu. Both entry points invoke the same routing action.
3. Show a ring/indicator beside the control; clicking opens bipolar depth, rate/division,
   shape, and an option to remove the route.
4. Selecting **Modulation Curve** in the header's visual slot shows the shape and excursion
   of the chosen parameter. The view only observes state.

## LFO Library

`fundsp 0.23`, already a project dependency, provides `prelude32::lfo`, a time-based
control generator with interpolation between control samples. It is useful for prototyping
free-form shapes and is MIT/Apache-2.0 licensed. It does not cover route identity,
parameter conversion, or synchronization to Hay's transport. Do not add another dependency
now; evaluate `fundsp` against a small custom evaluator when implementing the first
frame-synchronized route.

## Implementation Order

1. Extract the current panel into a compact variant and add per-`TrackId` visual selection
   to the track menu. Wire only genuinely available data.
2. Add per-track peak/RMS metering once the engine has a shared mixing path; then enable
   Level, spectrum, and waveform in all headers.
3. Define `ParameterAddress` and normalized parameter conversion; implement a free-running
   sine LFO → filter cutoff as the first end-to-end route.
4. Add musical divisions, additional shapes, and a curve editor; enable visual mapping and
   the modulation curve in track headers and in Hey EQ.
