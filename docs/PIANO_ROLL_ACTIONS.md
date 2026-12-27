# Piano Roll: Actions and Current State

## Timing and accompaniment

- **Quantize (Q)** moves note starts. Check the selection or whole-clip count, choose straight or triplet grid and audition 50% strength before snapping fully. Durations and velocities stay intact. Undo reverses the edit.
- **Groove Pool** (`:groove`) transfers timing and relative velocity without adding notes. Extract one, two or four bars of MIDI, or select Hi-hats, Kick or Snare before dropping a loop on Audio. Select the destination clip, click the saved rhythm and dial up Intensity. Original bypasses the groove. Remove detaches it. Overlapping hits can fool the detector.
- **Hey Toy** sits beside Hay Chord and Hay Arp. Start with a short melody. Gravity encourages a return, Movement increases the attacks and the variation control changes the pattern. Pin the first two bars and generate another ending. **+ Track** keeps the accompaniment as separate MIDI. Check the harmony by ear.
- **[MIDI FX](LUA.md#from-the-browser)** runs compatible tools in order. Bypass each step or the whole chain. **Print → New copy** preserves the original and its chain. **Replace original** changes the source and clears the chain. Groove and Flujo remain separate.

## Command access

Toolbar buttons, the `[+]` catalog, `:` command mode, and configurable icons share the
same controllers. `catalog.rs` registers the actions; `actions/piano_roll.rs` and
`scripting/actions.rs` describe their parameters. Without arguments, commands that need
input open the existing form; with arguments, they execute directly.
Visual preferences persist when switching clips during the session.

## Musical actions

In **Browser → Presets → MIDI actions**, select a harmonic journey and choose **Insert MIDI** for editable notes. Choose **+ MIDI FX** to keep an action virtual. See [harmony, rhythm and expression examples](LUA.md#from-the-browser).

## Toolbar Controls

| Control | Action / behavior |
|---|---|
| ◀ / ▶ | `midi.clip.previous` / `midi.clip.next`; ordered by track, position, and ID |
| Clip selector | `midi.clip.select`; menu with clip names and tracks. `midi.clip.select <ID>` selects directly |
| Len | `midi.clip.length <bars>`; pattern length, accepts fractions. Rejects end points that would delete notes; preserves IDs and valid trim |
| Ch | `midi.clip.channel <1–16>`; clip MIDI output channel for playback and export. Saved in the Loro document; older documents default to channel 1 |
| Flujo 14 | Opens the performance module for pitched clips. Choose the engine in the inspector. |
| Phrasing (G) | `midi.clip.global <0–100>` sets the slow phrase movement. |
| Voices (B) | `midi.clip.balance <0–100>` adjusts the gap between simultaneous voices. |
| Accents (L) | `midi.clip.local <0–100>` sets the faster changes between attacks. |
| Chords (C) | `midi.clip.accent <0–100>` redistributes velocity within a chord. |
| Original | Compare the source velocities with the four current settings. |
| Grid / finer / coarser | `midi.grid <denominator>`, `midi.grid.finer`, `midi.grid.coarser`. Note values 1/1–1/128; Alt+1/2 |
| Swing | `midi.swing <0–100>`; form and Lua transformation |
| Quantize · Q | Pick Selection or Whole clip, choose a straight division or a triplet (T) and set strength from 0 to 100%. Right-click a MIDI clip in Arrangement or select it and press Q with the computer piano keyboard off to start with the entire clip. Apply moves note starts and keeps duration and velocity. Undo with Ctrl+Z. |
| Quantize command | `midi.quantize [denominator] [strength]` uses divisions of a whole note. For example, `midi.quantize 16 50` moves notes halfway to straight sixteenths. `midi.quantize 12 100` aligns them to eighth-note triplets (1/8T). |
| H | `midi.humanize [amount]`; timing and velocity jitter. Uses the current amount if omitted |
| Subdivide | `midi.subdivide [denominator]`; uses the reloadable `hay.midi.subdivide` package if registered; requires an explicit selection; creates segments with inherited IDs and mute state |
| Lua… | `midi.script <path>`; form for a custom script. `midi.script.accent` keeps the Accent alias, migrated to `hay.midi.accent` |
| V: note value | `midi.draw.length <denominator>`; insert duration menu, independent of snap |
| Ghost | `midi.ghost`; displays other clips on the same track at their timeline position |
| Follow | `midi.follow`; follows the engine playhead when it leaves the visible area; suspends scrolling while dragging |
| Loop | `midi.clip.loop`; repeats the clip's audible window from the frame-based callback. MIDI export keeps a finite single pass |
| Edited • | Indicator computed by comparing against the clip when the editor opened; does NOT mean project save state |
| Pointer (V), Draw, Erase, Paint, Mute | `midi.tool.pointer` (alias `.select`), `.draw`, `.erase`, `.paint`, `.mute`; Paint acts while dragging, once per cell. Pointer: click selects/moves, double-click creates or deletes a note |
| Region / Delete Region | `midi.select.region` (alias `midi.tool.box`) / `midi.delete.region`; dragging a rectangle selects intersecting notes. Delete Region confirms on release; Esc cancels without deleting |
| Delete · Del | `midi.delete.selection` (alias `midi.delete`); Delete/Backspace removes only the selection. Empty selection deletes nothing. Respects lock, preserves CC, and cleans up mute state of deleted notes |
| Select All / Clear | `midi.select.all` / `midi.select.clear`; Ctrl+A / Ctrl+Shift+A, even with Vim mode off |
| Box / Pencil / Length | `midi.tool.box`, `.draw`, `.length` |
| Copy / Cut / Paste | `midi.copy`, `midi.cut`, `midi.paste`; Ctrl+C/X/V, full selection with offsets and mute state. Paste rejects a selection that does not fit without applying partial changes |
| Additive selection | Ctrl+click toggles a note and Ctrl+drag on empty space adds a region |
| Duplicate and undo | Ctrl+D repeats the selection after its last note. Ctrl+Z and Ctrl+Shift+Z / Ctrl+Y use the global Loro history (`src/ui/history.rs`) shared across the entire DAW (including detached windows) |
| Scale / Key | `midi.scale.mode major\|minor`, `midi.scale.root C\|C#\|Db…`; scale and 12-root menus |
| Velocity… | `midi.velocity <1–127>`; transforms the selection, or all notes if nothing is selected |
| Gate… | `midi.gate <0–100>`; duration percentage, minimum one tick |
| Humanize − / + / wheel | `midi.humanize.amount <0–100>`; adjusts the amount consumed by H |
| Ghost / Erase / Scale assigned to icons | Same actions as their toolbar buttons. `[+]` lets you bind MIDI actions or commands with arguments |
| ⚙ | `midi.settings`; opens the existing settings dialog |

Menus reuse `components/context_menu`; Color reuses `color_picker`.
Configurable buttons respect the chosen toolbar and execute their real command.
The detached window also hosts forms, the icon picker, and settings.

Pointer inserts notes with the current **Grid** duration, snapping the start to that grid
and trimming only if it hits the end of the clip. Draw/Paint preserve their **V: note value**
duration. Clicking without dragging does not quantize existing notes. Visual smoothing when
moving/resizing and settling onto the grid affects only the view; data commits immediately
on release. These Rust actions are available in `[+]`, toolbar icons, and `:` commands.

When moving notes into a same-pitch neighbor, or extending the right edge into one, the Lua
push trims the neighbor from the contact side. This works in both directions with a
one-tick minimum and never deletes notes: once that space runs out, further movement stops.
Selected groups keep their relative spacing and pre-existing overlaps remain intact. While
dragging, pulling back restores the original length; Esc cancels and release commits with
snap. The note and its neighbors share visual smoothing. The thin border and shadow do not
alter picking geometry.

## Piano Roll dynamics

Open **Flujo 14** in the Piano Roll header or inspector. **Playing style** sets four controls together. Open **Advanced** for individual adjustments. Choose **Use Flujo 14** to preview a new interpretation. Adjust Mix, Direction and Freedom while watching the second velocity curve and its shaded range. See the [module guide](FLUJO14.md) for take selection and limits.

In **Classic**, the four controls start at 0% on new clips. Raise **G** to hear the phrase, then try **L** for the shorter accents. Add **B** where melody and accompaniment strike together. Set **C** to bring out individual chord tones. Short cyan marks in the Velocity lane show the sounding levels alongside the original editable values.

- Click **Original** to hear the source velocities. Click again to restore the mix. Moving a fader also leaves Original mode.
- Click a field name to bypass just that field or restore its last amount. Clicking a name at zero starts it at 100%. Hold Shift for fine adjustments. Double-click a fader to restore its default for that mode.
- Each drag is one undo step. The project remembers each clip's amounts and bypass states. Held notes keep sounding while you adjust the next attacks.
- Playback, note audition, bounce, MIDI export and consolidation use the active settings. Choose **Original** before exporting to omit these adjustments. Adjusting the faders leaves the source pattern, note timing and written dynamics intact.

### How Classic interprets notes

**G** and **L** share a prediction based on earlier and later notes in the clip. G follows the slow part of the change. L adds the remaining short changes. Both use the clip's original average attack level as an anchor. Velocity limits and the instrument's response can still affect perceived loudness.

**B** changes the relative level of two voices starting on the same tick in the same clip. A solo line has no B adjustment. The importer recognizes named melody and accompaniment parts, such as MELODY and PIANO, and leaves other tracks in that file alone. It also reads hand assignments when present. For unmarked passages it estimates the melody from the highest note and follows the register between chords. Crossed hands and staggered entries can give different results from a written voice assignment.

**C** uses the spacing and register of three or more distinct pitches struck together. It preserves the sum of their velocities before the other fields are mixed in. It skips muted notes and groups with duplicate pitches. Named melody and accompaniment parts are processed separately. The faders leave linked drum clips alone.

## Inspector and View

- In **Chords**, choose degree, color, and voicing; click an empty slot to add it.
  Hold an occupied slot to audition it. ▲/▼ adjust its inversion, ↺ replaces it with
  the currently selected chord, and × turns it into a rest. Four slots are shown initially;
  **+ Slot** expands up to 16. **Bar/Beat** sets duration and spacing according to the
  current time signature. **Insert Sequence** aligns the first slot to the cursor's bar
  or beat and commits all chords together; if they do not fit in the clip, no notes are modified.
- `midi.clip.rename <name>`, `midi.clip.color auto|0–6`, `midi.clip.mute`:
  active clip properties, respecting clip lock. Color without arguments opens the picker.
- Length, Channel, scale, root, Q, and Swing invoke the same toolbar actions.
  Start/End display the real position in the Arrangement. Solo operates on the clip's
  **track** (`midi.track.solo`) and does not introduce a separate per-clip solo state.
- `midi.inspector.clip`, `.notes`, `.scale`, `.view`: inspector tabs.
- `midi.scale.highlight`, `midi.scale.keyboard`, `midi.note.names`, `midi.velocities`:
  independent visibility and highlight toggles. Lua Clamp uses the active scale and root.
- `midi.view.reset`, `.zoom.in`, `.zoom.out`, `.taller`, `.shorter`: zoom and framing.
- `midi.window`, `midi.close`: detach/dock and close. `midi.lane` opens the lane selector.
- Scroll/pinch gestures, continuous scrolling, and snap-on-release share the time axis
  with Arrangement (`ui/time_grid.rs`). Out-of-scale red highlight appears only during drag.

## Lua and Processing

Q, H, Gate, Swing, Velocity, Release Velocity, Probability, Pan, Random, and Clamp live in
`assets/scripts/midi/`; Accent, Subdivide, and Root-to-Chords live in
`assets/scripts/tools/midi/` as reloadable packages. The latter generates thirds and fifths
according to the active scale using the package's validated output. Lua receives a copy of
the notes on a worker thread; Rust validates IDs, positions, durations, and bounds before
applying changes by `ClipId`. There is no GPUI or Lua work in the audio callback.
`midi.random` remains available in Notes and the catalog.

Changing musical data stops the immutable playback plan: press Play to hear the updated
plan. Loop reuses that same player and does not create a second transport.
SoundFont receives the chosen channel; sfizz accepts all channels in a single instance
without multitimbral separation. The SMF importer still consolidates notes into one clip
and does not preserve per-note original channels.

## Expression and Control Lanes

CC, pitch bend, and channel pressure lanes support independent timed points:
click/drag creates or updates; Erase removes. `midi.cc <CC> <value> <beat>`,
`midi.pitch <value> <beat>`, `midi.pressure <value> <beat>`, and `midi.control.remove`
share operations with the canvas. Position is measured in quarter notes from the start of
the pattern (0-based). Without arguments, the form opens.
Events are preserved when editing notes, trimming, materializing, and persisting in Loro.
The SMF importer preserves CC, pitch bend, and channel pressure even without notes, while
still consolidating their channels to the clip's output channel. Lua can edit `controls`.

Automation uses stepped MIDI events; drawing does not imply interpolation between points.
The scheduler orders control events before NoteOn on the same frame. Starting playback
mid-clip recalls the latest preceding values. Sustain is released when the clip ends or
stops. During a loop, control values persist until the next point: place an initial value
at tick 0 to reset it on every pass.

FluidSynth and sfizz receive channel pressure via their native APIs, verified against
[FluidSynth](https://www.fluidsynth.org/api/group__midi__messages.html) and
[sfizz 1.2.3](https://github.com/sfztools/sfizz/blob/1.2.3/src/sfizz.h). RustySynth 1.3.8
does not process aftertouch or all CCs: actual response depends on the backend and
soundbank/instrument.
Per-note lanes edit velocity, release velocity (0–127), probability (0–100%), and pan
(−64 left / 0 center / +63 right) via click/drag and the Lua actions
`midi.release_velocity <value>`, `midi.probability <percentage>`, and `midi.pan <value>`.
Actions transform the selection, or all notes if nothing is selected.
`midi.lane.select <name>` lets you bind a lane to an icon: `velocity`, `release_velocity`,
`pan`, `probability`, `pitch`, `pressure`, or any CC offered by the selector (e.g. `cc74`).
`midi.lane` retains the existing menu.

`NoteExpression` preserves these properties across copy, trim, subdivide, materialize, and
Loro persistence. Older documents default to release 64, probability 100, and pan 0.
Probability decisions are deterministic per note ID and loop iteration, shared across
NoteOn/NoteOff; they vary across loop passes and reset when pressing Play. Export uses
the first pass. NoteOff events at the exact end of a clip also retain release velocity.

Release velocity reaches sfizz, where the response depends on the instrument; FluidSynth
and RustySynth do not pass release velocity in NoteOff. Note Pan offsets the pan of newly
allocated FluidSynth voices while preserving preset layers and leaving other notes
untouched. It uses FluidSynth's [voice API](https://www.fluidsynth.org/api/group__voices.html)
with buffers bounded to maximum polyphony (256), with no per-note allocations.
sfizz and RustySynth store Note Pan in the model but do not apply it to audio yet;
the lane description and form note this. CC10 remains channel pan.

There is still no project-level undo/redo or system MIDI clipboard. The Loro document can
persist MIDI including channel, though full session saving still needs audio and mix
controls. Piano roll preferences are not persisted across restarts yet.

Validation for this increment: `cargo check --all-targets --locked` inside `gpui-dev`.
Tests were not run and visual/auditory interaction was not verified.

## Score editing and LilyPond

The v0.11.0 score controls, written note overrides, multi-part import and export are covered by the [Score editor guide](SCORE_EDITOR.md). Piano Roll and Stepper note drags update playback at each snapped position, with release to commit or Escape to cancel.
