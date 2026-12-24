# Lua Audio Components

## Hay Comp DSP

Click **DSP** in the Hay Comp header. Each instance starts with **IN → Comp → OUT**. A dot next to DSP in the closed header means this instance has an applied patch.

1. Click the **IN** label and choose **+ HP** to filter the input. Click **Comp** and choose **+ Sat** to saturate the compressed signal. Inserting a block moves the selected block's outgoing wires to the new block.
2. Select a block by its name and adjust the knobs below the graph. The extra blocks and their controls are drafts until **Apply**. The original compressor knobs marked **Live** still control the playing compressor directly.
3. Drag the right dot of **Comp** to the left dot of **OUT**, or click the two dots in that order. This adds a parallel path around **Sat**. Repeat to remove that wire. **Clear wires** keeps the blocks. **Remove block** reconnects its neighbors.
4. Click **Apply** to hear the patch. The current graph keeps playing during incomplete edits. **Undo** steps back through draft changes. **Revert** returns to the applied graph. **Close DSP** discards pending wiring and extra block edits. **Factory**, then **Apply**, restores the original path and keeps the compressor settings.
5. Save the project or FX chain preset to keep the sound. Each copy has its own graph. Use a build that supports DSP patches to reopen and edit the project. Older builds may omit the patch when saving.

The six available blocks are Gain, LP (low-pass), HP (high-pass), Sat (saturation), Echo and Reverb. Up to five extra blocks and twelve stereo cables are available. Parallel inputs are averaged equally at each junction. All paths must go through Comp so its lookahead affects them equally. Use its existing Dry/Wet control for parallel compression. Feedback loops, unconnected blocks and invalid settings cannot be applied. The sidechain and the compressor's parameter identifiers remain unchanged.

Applying a changed patch prepares fresh processors, so delay and reverb tails can restart. This version connects native audio processors. Editing their source code, third-party plugins, MIDI cables and modulation cables are outside this editor.

## Hay Comp panel

1. Insert **Hay Comp** on a track or the master. Expand its rack card and click **Edit**.
2. Select a knob with **‹** and **›**. Hidden knobs stay in this list. **←** and **→** move it in the layout. Use **Visible**, **Label** (1–12 characters) and **Color** to customize it. Leave at least one knob visible.
3. **GR** and **Curve** toggle the visualizations. **Pressure** adds a macro. Turning it from 0% to 100% lowers Threshold from −6 to −30 dB and raises Ratio from 1:1 to 3:1. Double-click resets both to the midpoint. A dash means the two values no longer lie on the same macro curve.
4. **Save** applies your layout to every Hay Comp on this computer. **Cancel** drops only the layout preview. **Factory** previews the bundled layout. Use **Save** afterwards to keep it. **Reload** replaces the current preview with the profile on disk. Invalid input leaves the preview intact.

Rearranging the panel leaves the mix alone. Turning a knob, including Pressure, edits the project's real FX parameters immediately, even while previewing. Canceling a layout does not undo those sound edits. Automate Threshold and Ratio directly. The macro has no separate automation lane.

### Version 1 profile

The [bundled JSON](../assets/scripts/components/panels/compressor.json) defines the initial layout. Saving writes `hay-daw/components/panels/hay.fx.compressor.json` below the user's configuration directory (on Linux, normally `~/.config`). You can edit that copy and press **Reload** without restarting Jap. The app loads the profile at startup and falls back to the bundled layout on error. The project file and other users' layouts are independent.

Each knob binds to its existing Lua control by `key`. Array order sets its position. Optional fields are `hidden`, `label` and `accent` (auto, amber, cyan, accent). The Pressure section accepts two endpoints per parameter within the existing control ranges. A lower threshold must pair with a higher ratio. Files are limited to 16 KiB. The loader rejects unknown fields, duplicate or missing knobs, new parameter keys and incompatible versions. Mode switches, routing, sidechain controls and DSP stay native. This format currently targets Hay Comp only.

## Initial PR-03 contract

Status: **implemented in PR-03**. This document defines the first verifiable capability
of PR-03: describing a stereo effect in Lua using the `Volume` primitive, inserting it
on a track, and controlling two stages with a single macro. The bundled example lives at
`assets/scripts/components/audio/double_volume.lua`.
See [PR plan](PLAN_LUA_MULTITRACK_HILOS.md#pr-03--create-an-audible-component-from-lua).

## Boundaries

A Lua file returns a **description**. It is evaluated in the preparation sandbox,
outside the audio callback. The host validates and copies its data into a native plan;
once an instance is prepared, the callback processes `StereoFrame` values through the
existing primitives. No Lua VM is kept on the audio path, and Lua is never evaluated
per sample, per block, or on parameter changes.

The component is an **effect** in a track's FX chain. Its type identity is the package
`id`; each insertion gets its own `FxId`, processor, and values. `TrackId` identifies
the track. Node and control IDs in the descriptor are stable within that type and combine
with `FxId` to address an instance. The `[+]` catalog only indexes metadata. The editable
description and the processor's runtime memory are distinct objects. GPUI views and
commands invoke the same validated control operation.

The component package is a separate family from the v1 MIDI package in
[Lua tools](LUA_PACKAGES.md): it has no `run(context, params)` and no access to notes.
It uses the same read-only sandbox and the same ID and string rules, but follows the
schema on this page. Version 1 supports stereo audio and `elevate.amplitude.volume`.
Version 2 adds `elevate.filter.svf`, discrete controls, and logarithmic frequency scaling;
v1 descriptors remain supported. Ports remain stereo.

## Minimal descriptor

A UTF-8 `.lua` file returning a table with no metatables and no unknown fields:

```lua
return {
    api_version = 1,
    kind = "audio_component",
    id = "user.fx.double_volume",
    name = "Double Volume",
    description = "Two gain stages controlled together.",
    ports = {
        input = { kind = "audio", channels = 2 },
        output = { kind = "audio", channels = 2 },
    },
    graph = {
        nodes = {
            { id = "first", primitive = "elevate.amplitude.volume",
              parameters = { gain = 1.0 } },
            { id = "second", primitive = "elevate.amplitude.volume",
              parameters = { gain = 1.0 } },
        },
        edges = {
            { from = "input", to = "first" },
            { from = "first", to = "second" },
            { from = "second", to = "output" },
        },
    },
    controls = {
        { id = 0, key = "gain", label = "Gain", kind = "number",
          min = 0.0, max = 2.0, default = 1.0, step = 0.01, unit = "x",
          targets = {
              { node = "first", parameter = "gain" },
              { node = "second", parameter = "gain" },
          } },
    },
}
```

| Field | Initial rule |
|---|---|
| `api_version` | Integer `1`; component schema version, independent of the MIDI API |
| `kind` | Exact string `audio_component` |
| `id` | 3–64 ASCII bytes, dot-separated `[a-z][a-z0-9_]*` segments, at least two; `hay.*` reserved for bundled packages |
| `name`, `description` | UTF-8 text of 1–128 and 1–512 bytes respectively, no NUL or newline |
| `ports` | Exactly `input` and `output`, both `{ kind = "audio", channels = 2 }` |
| `graph.nodes` | Dense array of 1–32 nodes; unique `id` of 1–64 bytes matching `[a-z][a-z0-9_]*` |
| `graph.edges` | Dense array of 2–64 `{ from, to }` edges, no duplicates |
| `controls` | Dense array of 1–16 numeric controls; unique integer IDs `0..65535`, unique keys using node ID syntax |

The IDs `input` and `output` are reserved and cannot be used as node IDs.
Array order is stable for presentation and diagnostics; edges—not declaration order—determine
signal flow. The file path and indices of `nodes`, `edges`, or `controls` must appear in
validation errors.

## Graph, ports, and signal

`input` is the component's stereo source and `output` is its stereo sink. Each `Volume`
node implicitly has one stereo input and one stereo output. An edge connects the output
of `from` to the input of `to`. Only `input → node`, `node → node`, and `node → output`
are allowed; `input → output` allows a direct dry branch. One output may feed multiple
inputs: each branch receives a copy of the same signal. Signals arriving at an input are
summed per channel with no normalization or limiter; a parallel output may exceed 1.0.
The graph must be acyclic, have a path from `input` to `output`, and place every node on
at least one complete path. Orphan nodes, missing references, duplicate edges, incompatible
ports, and cycles are rejected before preparing audio.

The first allowed primitive is `elevate.amplitude.volume`. Its sole parameter is `gain`
(`ParameterId(0)`): a finite `f32` in `0..=2`, default `1`, with native 5 ms smoothing.
`nodes[].parameters` accepts exactly `gain` as its initial value; primitives cannot gain
invented parameters from Lua. A control points to one or more existing `{ node, parameter }`
pairs. Each target may belong to at most one control. A control's full range must fit
within the range of all its targets. Its `default` must match the initial value of each
target to avoid two sources of truth when instantiating.

Initial controls have `kind = "number"`, `id`, `key`, `label`, `min`, `max`, `default`,
`step`, `unit`, and 1–32 `targets`; all numbers must be finite, `min < max`, `step > 0`,
and `default` within range. `label` and `unit` follow Lua tool string rules, with maximums
of 128 and 32 bytes. `step` guides the widget and does not round typed values. Changing the
macro in the example sends the same validated value to `gain` on both `first` and `second`;
in steady state, amplitude is multiplied by `gain × gain`. The macro's base value is stored
per instance and is kept separate from future modulation.

## Instances, bypass, and reload

A control is addressed by `(TrackId, FxId, control_id)`. FX state stores the type ID and
control values by numeric ID. Two instances of the same package do not share processor,
values, bypass state, or ramp memory. Bypassing the component passes a single unprocessed
copy of the input; disabling bypass restores the base values. `reset` clears the processing
state of that instance. The initial processor declares zero latency.

Reading, validation, graph construction, `prepare`, allocations, and processor teardown all
happen outside the audio callback. The callback receives an already-prepared plan with
bounded work and memory, no I/O, no GPUI, no locks, and no expensive drops. Parameter
updates share a safe path to that instance; smoothing is performed by `Volume`, not by a UI
timer. An invalid edit does not overwrite the previous value. Computations may exceed 1.0
without automatic clipping.

Bundled components are discovered under `assets/scripts/components/audio/` and user
components under `dirs::config_dir()/hay-daw/components/audio/`. Reload is explicit and
builds a candidate registry off the audio thread. It reads only regular `.lua` files at the
top level without following symlinks: at most 1,024 entries per directory, 128 components,
256 KiB per file, and 8 MiB of source in total. Each evaluation uses an isolated 8 MiB VM
and the 250 ms budget from the [package sandbox](LUA_PACKAGES.md#limits-and-errors), with
no files, network, `require`, GPUI, or audio access. This is a preparation budget, not an
RT budget. Any invalid definition, duplicate ID, cycle, or failed preparation rejects the
entire publication; the previous valid registry and active instances remain intact. Each
instance captures a validated version of its descriptor until explicitly replaced and
prepared. Deleting or editing the file does not alter an active processor on its own. If a
restored FX's package is missing, its identity is preserved and an error is shown; it is
never silently replaced by another processor. An error identifies the phase (`load`,
`descriptor`, `graph`, `prepare`, or `reload`), path, known ID, and failing field or index.
Messages are presented outside the callback.

The current Loro document preserves `FxId`, type, and numeric parameters, but does not
store Lua source or connect the full project to the UI. PR-03 must preserve that identity
and validate projection when editing FX; sharing definitions across collaborators and
recovering a complete project remain pending.

## PR-03 acceptance criteria

Inserting the example from `[+]` must make the effect audible on a real audio path. Setting
the macro to `0.5` must drive both stages to `0.5` and produce a steady-state gain of
`0.25`, with `Volume`'s native transition. Bypass produces the dry input without doubling
it. Modifying one of two instances leaves the other untouched. A cyclic graph or
out-of-range value is rejected without replacing the currently playing version. Audio
comparison is performed against two equivalent native `Volume` nodes, not merely by
counting nodes or checking the UI.

## Usage and verified status

Restart Hay with `bash scripts/run.sh`. On a track with an audio clip, search for
**Hay Double Volume** in `[+]` and press Play. Select the new node in Track FX: the bottom
panel shows the **Gain** macro. Move it near `0.5x` or type `:fx.parameter 0 0.5` to set
that exact value; once smoothing finishes, the level settles at a quarter of the original.
Use tree bypass to compare against the dry signal. The command updates the same instance
control. Duplicate the node and change only one to verify their values are not shared.

To install another descriptor, copy a `.lua` file into
`~/.config/hay-daw/components/audio/` (or under `$XDG_CONFIG_HOME`).
Jap registers valid user effects before restoring a project at startup. Find them in
`:add` by name. At startup, Jap logs invalid files and skips them individually.
With Jap already open, run `:fx.components.reload` after adding or editing files.
A valid reload updates the finder and open instances keep their
previous definition. An error explains why and preserves the previous registry. Reload does
not scan during render and does not unilaterally swap a playing processor.

Headless tests cover descriptors, cycles, series, parallel, two instances, bypass, gain in
the rack, and valid/invalid reloads. The user confirmed it works in the app and approved
its style; no listening test steps or measurements were recorded. Since PR-04, the rack
prepares a processor variant for the actual output sample rate outside the callback,
including in Auto mode. Full project saving from the UI and sharing Lua sources between
collaborators are still pending. Exporting this chain with the current offline renderer
also remains pending.

## PR-03B increment: Hay Filter and v2 kit

`assets/scripts/components/audio/filter.lua` defines **Hay Filter**. `[+]` offers it on
startup; `fx.components.reload` reloads user-installed variants. The v2 descriptor keeps
the v1 graph, IDs, and reload rules. Existing instances retain their descriptor across reloads.

The `elevate.filter.svf` primitive uses SVF filters from FunDSP 0.23 (existing dependency,
MIT/Apache-2.0), with independent stereo states and 5 ms smoothing for frequency, Q, and
mode crossfades. All modes stay prepared; switching filter type never rebuilds the
processor. Parameters:

| Native ID | Key | Range | Default |
|---|---|---|---|
| 0 | `cutoff` | 20–20000 Hz | 1000 |
| 1 | `resonance` | 0.5–10 Q | 0.707 |
| 2 | `mode` | 0 LP, 1 HP, 2 BP; integers | 0 |

`parameters` must declare all three keys. The effective frequency ceiling is
0.45 × sample rate. LP/HP are second-order (12 dB/oct); BP is a bandpass with 6 dB/oct
roll-off per side. Drive, Mix, additional slopes, envelope, and synced LFO are left for
later increments.

In v2, `controls` may use `scale = "log"` for positive numeric ranges, or `kind = "choice"`
with `choices = { "LP", "HP", "BP" }`. Choice requires min=0, max=count−1, step=1, and
integer values; this is also validated from commands. Targets now identify node **and
parameter**; the same node can expose frequency, Q, and mode on separate controls. Control
ranges must fit inside each target, and defaults must match. Mode requires three options.
v1 sliders retain linear mapping.

The optional field `response_node = "filter"` selects an SVF node to display its
steady-state frequency response, computed off the audio thread using FunDSP. The curve
belongs to that node, not the full graph; it does not represent a measured spectrum. The
view uses the current colors, borders, and controls. This is a first declarative
presentation capability, not an arbitrary layout editor.

Manual test: restart with `bash scripts/run.sh`, pick an output in Audio, insert Hay Filter
on a track with audio, and press Play. Select the effect; adjust Frequency/Resonance and
switch between LP/HP/BP. For exact values use `:fx.parameter 0 300`, `:fx.parameter 1 1`,
and `:fx.parameter 2 1` (HP). Bypass lets you compare against the dry audio. Duplicating
and changing a single instance verifies independence. `:fx.parameter 2 0.5` must be rejected.

PR-04 prepares FX variants at the actual stream sample rate outside the callback. Control
values are shared within the same instance; DSP state stays separated per sample rate. A
cancelled preparation does not replace the currently playing processor. The response curve
uses the sample rate published by active processing. A plan reload preserves variants and
their state; inserting a new FX prepares it for all registered outputs before publishing.
Offline export of this chain, global project save, and full collaboration remain pending;
Loro stores type and numeric parameters, not DSP state or Lua source.

Automated tests: Lua/native audio equivalence, response against measured sine signals at
44.1/96 kHz, stereo and instance isolation, bypass, block partitioning, and rejection of
invalid parameters/descriptors. Interactive testing of this filter is still pending.
