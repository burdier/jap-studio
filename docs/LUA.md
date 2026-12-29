# Lua Tools

Lua lets you build MIDI transformations without touching the audio engine. From `[+]`, search for
**Run MIDI script…** and pick a `.lua` file, or run
`:midi.script '/path/to/tool.lua'`. To test the integration, use
**Lua · accent notes** or `:midi.script.accent`. The **Lua…** button opens the form for a custom file.

[v1 packages](LUA_PACKAGES.md) hook into the catalog, parameter form, and runner.
`Accent` and `Subdivide` are also shipped as reloadable packages
(PR-01, commit 4). Legacy file-based scripts remain available.

To create and configure multiple tracks from Lua, use `:track.template.two` or
`:track.script '/path/to/script.lua'`. Their [batch contract](LUA_TRACK_BATCHES.md)
is independent of registered MIDI tools.

To build an audio effect with Lua, search for **Hay Double Volume** in `[+]` on
a track. Its macro appears when selecting the node in Track FX; it also responds
to `:fx.parameter 0 0.5`. Install additional descriptors in
`~/.config/hay-daw/components/audio/` and run `:fx.components.reload`.
See [Format, testing, and limits](LUA_AUDIO_COMPONENTS.md).

## From the Browser

Open **+ MIDI FX** in the Piano Roll, or **Browser → Presets → MIDI actions**. Search by sound or task in English or Spanish. Select an entry to check its target. Choose **+ MIDI FX** to add an operator. Enter and double-click trigger the main button. For named harmonic journeys, that button is **Insert MIDI**. Tools with parameters open a dialog first.

Playback follows the chain from left to right. The Piano Roll keeps showing the original notes. The counts show the source and processed note totals. Click a tool name to bypass it, use the arrows to change the order, or use **Bypass** to hear the entire source. A chain holds up to 16 tools.

**Print → New copy** puts the processed result in the first available gap after the clip and preserves the original chain. **Print → Replace original** writes the notes back to that clip and removes its chain. Undo restores the previous state. Groove, arpeggiation and performance controls stay separate.

- Select a few melody notes in the Piano Roll and try **Note to chord · Seventh**. The harmony follows the active root and scale.
- Hold a note across a bar and try **Dembow hits** or **Son clave**. Each pattern fits inside the duration of its source note.
- Select chords and try **Climbing arp** or **Outside-in arp**. Click a tool name to audition the same notes with and without that operation.
- With no selected notes, actions that support it process the whole clip. Chord generation from roots and subdivision require an explicit selection. Some edits need a chord, a held note or a gap to produce an audible change.

### Harmonic journeys

In **Presets → MIDI actions → Harmony**, double-click **Trap · Neblina** or press **Insert MIDI**. In a new project, Jap creates a four-bar piano clip and opens the Piano Roll with the chords selected. You can move individual notes immediately. Undo removes the insertion in one step.

- In an empty clip, the progression fills the visible clip length. A loop uses one cycle.
- With existing notes and no selection, the chords accompany the existing notes.
- Select one held note to replace it with the progression. Select several notes to supply your own rhythm. Each new attack advances a chord and the sequence wraps. A stack of notes counts as one attack. Each instrument starts its own sequence.

The 108 presets cover rap, trap, R&B, drill, neo soul, reggaeton, bachata, jazz and gospel. Try **R&B · Seda** for ninths or **Bachata · Requinto** for a minor cadence. Each preset shows the degrees. The piano roll supplies the tonic, while the symbols determine the harmony, including borrowed chords. Degrees are relative to the parallel major scale. In D, `i bVI bIII bVII` spells D minor, B-flat major, F major and C major. Uppercase means major and lowercase means minor. A suffix such as `6` adds a sixth.

To write your own sequence, find **Harmonic journeys · custom degrees** under **Lua**. Enter up to 32 space-separated symbols. Jap stores those symbols with the operator. Bypass or remove a previous journey before trying another on the same source. For a named preset, **+ MIDI FX** still adds a virtual operator when the clip has notes. Use **Print → New copy** to inspect the processed chain alongside the original.

The **Lua** filter shows registered tools, including custom packages. Press the refresh arrow in this bank to reload the registry. Configurable tools open their parameter form. A custom tool receives selection flags. Jap rejects changes to unselected source notes or controllers in a virtual chain. Direct script commands outside the bank still edit the clip. To give it several named variations, add a [presets table](LUA_PACKAGES.md#format-and-example) and refresh the MIDI bank. Use the **Sound → Creative** bank for the 16 audio chains. Loading a chain on a track with effects asks before replacing the rack.

## Registered tools

Save a `.lua` file following the [package format](LUA_PACKAGES.md#format-and-example)
in the user tools directory. On Linux this is
`~/.config/hay-daw/tools/midi/`, or `$XDG_CONFIG_HOME/hay-daw/tools/midi/` if that
variable is set; create the folder if it does not exist yet. The file returns metadata and
`run(context, params)`, and its ID uses a custom prefix, for example `user.midi.accent`.
Bundled packages shipped with the app live in `assets/scripts/tools/midi/`.
The Hay Acent presets in the next section use a different API: copying them into
this folder is not enough.

1. Run `:midi.tools.reload` or **Lua · reload tools** from `[+]`.
2. Open a MIDI clip and select notes; with no selection, all notes are included.
3. Choose the tool in `[+]` or type `:midi.tool user.midi.accent` to open its
   parameters. Tools without parameters run immediately.
4. You can also pass all values in order, for example
   `:midi.tool user.midi.accent 12`. Strings with spaces use standard command
   quoting; booleans use `true`/`false`. No shell is invoked.

Reload reads both directories on a worker and publishes the full registry. Only one
reload can be active at a time. If it fails, the last valid registry is preserved; before
the first successful reload, the native aliases for Accent and Subdivide keep
working with the previous built-in implementation. When a reload succeeds,
any already-open forms must be reopened. In-flight jobs retain their source until
completion, even if the package is removed. Their result is only applied if the
clip is still the same, keeps its pattern, and is neither locked nor being dragged.
There is no automatic file watching on disk.
Messages distinguish load, descriptor, argument, execution, result, and stale-state
errors; a missing ID never falls back to another tool.

The app ships with `hay.midi.accent`, `hay.midi.subdivide`, and
`hay.midi.note_midi_to_chord`. Accent can also be run with `:midi.script.accent`,
which keeps the previous +12 velocity accent. Subdivide keeps `:midi.subdivide [denominator]`,
the piano roll button, and gestures; it captures the current grid, requires an explicit
selection, and generates slices with the same IDs, mutes, and selection as before.
Once reloaded, the aliases execute the package source under the same sandbox and limits
as any other tool. If reload fails, editing can keep using the previous valid registry;
a failed initial load leaves the built-in aliases available.
To harmonize, select the root notes and run
`:midi.tool hay.midi.note_midi_to_chord`. It adds the diatonic third and fifth
according to the active scale, with the same start and duration; generated notes inherit
the instrument and expression of each root note.

## Hay Acent

A collection of four scripts usable with the current runner. Open a MIDI clip,
select notes, and from **Lua…** or **Run MIDI script…** in `[+]`, enter the path
to the preset in `assets/scripts/midi/hay_acent/`. No recompilation is required:
the app reads the file on every run. If no notes are selected, it applies to all
notes in the pattern, like other file scripts.

| File | Result |
|---|---|
| `pulso.lua` | Velocity 112–72–72–72, repeated in chronological order |
| `alternado.lua` | Velocity 112–72, repeated in chronological order |
| `creciente.lua` | Progressive velocity from 48 to 112; a single attack receives 112 |
| `clic_4_4.lua` | Four short quarter-note clicks, with velocity 112–72–72–72 |

The first three only modify velocity. Notes sharing the same start time form a single
attack and receive the same accent; the pattern starts on the first selected attack.
They assign absolute values, so repeating a preset does not accumulate intensity.

To test the click, use a one-bar **4/4** clip with a loaded instrument, draw four
notes of the same pitch, select them, and run `clic_4_4.lua`.
Play the clip in a loop. The script preserves pitches and instruments: the sound is
produced by the track. It aligns the notes to the start of the 4/4 bar containing
the first selected note, with a duration of 1/8 of a quarter note and one beat between
starts. It requires exactly four notes and room for that full bar; if validation fails,
the pattern is left unchanged. This is a fixed 4/4 MIDI guide, not a global metronome
or an automatic adaptation to the project time signature.

From the project root you can run, for example:

```text
:midi.script 'assets/scripts/midi/hay_acent/clic_4_4.lua'
```

If the app was launched from another directory, use the absolute file path.
These presets keep the file-script API and are not registered as packages.
Headless verification: `cargo test --no-default-features --test hay_acent --locked`.

## Piano roll actions

Each tool has its own catalog action and a Lua implementation in
`assets/scripts/midi/`. Buttons, shortcuts, gestures, and icons all call the same controller.

| Action / command | Parameters |
|---|---|
| `:midi.quantize 16 100` | Grid denominator and strength 0–100% |
| `:midi.humanize 50` | Strength 0–100% |
| `:midi.subdivide 16` | Denominator; requires an explicit selection |
| `:midi.release_velocity 80` | Release velocity 0–127 |
| `:midi.probability 50` | Per-note probability 0–100% |
| `:midi.pan -32` | Pan offset −64–63 |

Invoking from the catalog or `:` without arguments opens the parameter form.
Q opens its form; H and Subdivide immediately apply the piano roll's current values.
Arguments to a transformation do not change the editor grid.

### Creating a roll

1. Select one or more notes.
2. Pick the grid: **Alt+1** makes it finer (1/8 → 1/16); **Alt+2** makes it coarser (1/16 → 1/8).
   Buttons and commands `:midi.grid 16`, `:midi.grid.finer`, and
   `:midi.grid.coarser` are also available. Values: 1/1 to 1/128, powers of two.
3. Over the canvas, use **Alt+wheel** or **Shift+pinch**, or click **Subdivide**.

Changing the grid only updates grid lines, snap, and cursor step; it does not edit notes.
Subdivide cuts at every interior grid boundary in the pattern, preserving start, end,
pitch, velocity, instrument, and mute state. On unaligned notes, the outer segments may
be shorter than the grid size. The resulting segments stay selected; the first keeps
the original ID and the rest receive new IDs. Notes with no interior boundaries remain untouched.
An explicit selection is required for this action, unlike Q/H/accent.

Both gesture directions trigger the same subdivision; they do not merge or undo cuts.
Repeating it with the same grid is idempotent. Pinch accumulates motion and fires once
per gesture; wheel accumulates small deltas. Ctrl+wheel or pinch without Shift keeps
horizontal zoom. Works in both docked and detached editors.

## Lua contract

The script receives `notes`, an array of tables with `id`, `instrument`, `start`, `duration`,
`pitch`, `velocity`, `release_velocity`, `probability`, `pan`, and `selected`. `start`,
`duration`, and `length` are in ticks; `ppq` gives ticks per quarter note. If there is
no selection, all notes have `selected = true`.
It also receives `grid_ticks` (grid captured at invocation) and `amount` (strength 0–100).

```lua
for _, note in ipairs(notes) do
    if note.selected then
        note.velocity = math.min(127, note.velocity + 12)
    end
end
```

The script may change position, duration, pitch, velocity, and expression of existing notes.
`release_velocity` accepts 0–127 (default 64), `probability` 0–100 (100), and
`pan` −64–63 (0). Cuts inherit these properties; Rust rejects invalid values.
The commands `:midi.release_velocity 80`, `:midi.probability 50`, and `:midi.pan -32`
run the corresponding built-in tools. The variables `value`, `amount`, and `pan` carry
their arguments. Release velocity is sent to sfizz; per-voice pan is applied in FluidSynth.
Other backends preserve the data without applying unsupported expressions
(see [inventory](PIANO_ROLL_ACTIONS.md)).
A script can request subdivisions with `note.cuts = {absolute_tick, ...}`: values must be
strictly increasing integers strictly inside the note. Rust creates the segments and their IDs;
file scripts cannot insert or delete rows in `notes` or change IDs. File scripts run on a
copy in a worker; Rust validates the entire pattern before replacing the clip. If the clip
changed, became locked, or has an active drag when execution finishes, the result is
discarded. Lua errors and invalid notes leave the clip untouched. Project-wide undo/redo
does not exist yet.

The VM runs Lua 5.4 via `mlua` with the math, string, and table libraries; it has no
access to GPUI, audio, files, or network. The host reads the requested file before
executing it. Per-script limits: 256 KiB source size, 8 MiB Lua memory, and 250 ms
execution budget enforced via an instruction hook. Lua never runs in the audio callback
or during GPUI paint.
Input and output are capped at 16,384 notes; validation of cuts and generated notes runs
before publishing the pattern. The hook deadline is not a strict wall-clock timer for C functions.
`mlua`, `mlua-sys`, and vendored Lua from `lua-src` are licensed under MIT.

Registered packages additionally receive `context.scale` and may request new notes
via `context.new_notes`; the host inherits instrument and expression from a selected root
note and assigns IDs. `MIDI roots to chords` (`hay.midi.note_midi_to_chord`) adds the
diatonic third and fifth above each selected root, with the source start, duration, and
velocity, according to the piano roll's active scale. It requires the root notes to belong
to that scale; generated notes are left unselected so repeating the operation on the roots
does not create extra voices.

## Built-in action latency

Built-in tools continue executing their Lua sources. `edit_builtin` trims the input down to
the affected notes and retains untouched notes and MIDI controls on the Rust side. It
preserves the next ID of the full pattern, properties, selection, and mute state of slices.
It does not marshal CCs or unrelated notes into Lua.
File scripts keep `edit_midi` and the full `notes`/`controls` API.

Subdivide uses an immediate path inside the UI event when there are at most 16 selected
notes, 4,096 notes in the clip, 8,192 controls, and at most 128 output segments.
Cost is checked before running the built-in script; it bypasses the worker queue and avoids
taking two clip snapshots. Larger operations and custom files continue on the background
path with identity/snapshot validation before applying. Both paths share the same commit;
Lua never runs on the audio thread or during rendering.

Reproducible diagnostic without opening audio or a window:
`distrobox enter gpui-dev -- cargo run --no-default-features --example midi_edit_latency --locked`.
On this machine (debug build), splitting one note in a 38-note clip dropped from
0.65–0.75 ms to roughly 0.18 ms; with 8,192 CCs it dropped from 76–82 ms to 0.19 ms;
in a 4,096-note clip it dropped from 53–56 ms to 5.7 ms. These are headless processing
times, not frame presentation times. The diagnostic also compares the resulting pattern
against the full path. The test suite was not run as part of that measurement.

## Push during drag

`assets/scripts/midi/push.lua` defines the contact policy between notes of the same pitch.
It is a geometric gesture contract, separate from `midi.script`: it receives rows
`{index, start, end, pitch}` for the selected notes and returns a reusable function
`(delta_ticks, delta_pitch, resize, neighbors) → allowed_delta, trims`.
The host only loads `neighbors` when entering a different pitch; during moves on the same
pitch it passes `nil` and Lua reuses previous contacts.
Each trim is `{index, start, end}`. Original tables are never mutated.

`scripting::push::NotePush` compiles the function once per gesture, maintains per-pitch
indices, and reuses results when geometry has not changed. It does not marshal CCs,
velocity, expression, or mute state into Lua. Neighbors compress from the point of contact,
retain at least one tick, and limit forward movement; pre-existing overlaps are respected.
Moving back restores length within the same gesture. The host validates ranges and IDs,
preserves all other properties, and commits a single pattern on release; Esc edits nothing.

Limits: 16,384 notes, 8 MiB of Lua memory, and a 12 ms per-evaluation budget enforced via
hook. Any error cancels the edit and is shown in the piano roll. The VM is prepared when
dragging begins, not on selection. Lua runs in the gesture controller, never in paint or on
the audio thread; the canvas interpolates the already-computed offsets.

## MIDI controls

`controls` is a dense array of `{id, start, lane, value}` independent of `notes`.
`start` is measured in ticks; `lane` accepts `cc0`–`cc127`, `pitch`, and `pressure`.
CC/pressure use 0–127 and pitch bend uses −8192–8191. Modifying a point preserves its `id`;
when adding a point, omit `id` so Rust assigns one. `table.remove` deletes a point.
Do not replace the global variable: mutate the provided array in place. A lane cannot
contain two points at the same tick. The full result is validated before applying,
up to a maximum of 65,536 controls; notes and controls are published together or rejected together.
Note tools preserve automation, and a concurrent edit to automation invalidates a pending
worker result.

```lua
-- Replace modulation with a ramp of four discrete points.
for i = #controls, 1, -1 do
    if controls[i].lane == "cc1" then table.remove(controls, i) end
end
for i = 0, 3 do
    table.insert(controls, {
        start = math.floor(i * length / 4), lane = "cc1", value = i * 40
    })
end
```

The editor and exporter emit these messages on the clip's channel. Audible response depends
on the instrument; RustySynth does not interpret channel pressure. These are discrete MIDI
messages by point, not interpolated curves or VST parameter automation.

## Displays

Displays can be composed with Lua, though the visual adapter is not yet built. The planned
boundary is: a typed data source (meter, spectrum, LFO curve, or FX parameters) feeds a
compact model; Lua transforms that model into a bounded declarative description (for
example, lines, bars, labels, and theme colors); a shared GPUI component renders it in the
piano view, track header, or mixer. Continuous signals and FFT stay in Rust; Lua only
updates presentation when new data arrives at a bounded rate.
Scripts will never create GPUI widgets or execute code per audio sample.
