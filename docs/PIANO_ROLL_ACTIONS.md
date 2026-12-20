# Piano Roll: Actions and Current State

Toolbar buttons, the `[+]` catalog, `:` command mode, and configurable icons share the
same controllers. `catalog.rs` registers the actions; `actions/piano_roll.rs` and
`scripting/actions.rs` describe their parameters. Without arguments, commands that need
input open the existing form; with arguments, they execute directly.
Visual preferences persist when switching clips during the session.

## Toolbar Controls

| Control | Action / behavior |
|---|---|
| ◀ / ▶ | `midi.clip.previous` / `midi.clip.next`; ordered by track, position, and ID |
| Clip selector | `midi.clip.select`; menu with clip names and tracks. `midi.clip.select <ID>` selects directly |
| Len | `midi.clip.length <bars>`; pattern length, accepts fractions. Rejects end points that would delete notes; preserves IDs and valid trim |
| Ch | `midi.clip.channel <1–16>`; clip MIDI output channel for playback and export. Saved in the Loro document; older documents default to channel 1 |
| Chord accent | `midi.clip.accent <0–100>` sets the active clip's playback blend. Click the name to bypass or restore it. |
| Grid / finer / coarser | `midi.grid <denominator>`, `midi.grid.finer`, `midi.grid.coarser`. Note values 1/1–1/128; Alt+1/2 |
| Swing | `midi.swing <0–100>`; form and Lua transformation |
| Q | `midi.quantize [denominator] [strength]`; form with grid and strength |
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

## Chord accent

Open a pitched MIDI clip. Drag **Chord accent** in the header while playing. At 0% you hear the source. At 100% the model redistributes each chord's original velocity sum according to the spacing and register of its notes. Intermediate values blend the two. Equal velocity sums can still sound different on a velocity-sensitive instrument.

- Click **Chord accent** to bypass the effect and click again to restore the previous amount. Clicking the name at zero starts at 100%. Hold Shift for finer adjustments or double-click the fader to reset it to zero.
- The Velocity lane keeps the original editable values. Short cyan marks show the adjusted attacks. A held note keeps sounding until its release.
- The model uses three or more distinct, unmuted pitches starting on the same tick in one clip. It skips attacks with duplicate pitches, pairs, single notes and linked drum clips. It never moves notes to make a chord.
- The project stores the blend and bypass state per clip. Playback, bounce, MIDI export and consolidation use the active setting. Bypass it first to render the original velocities. Written score markings and the source pattern stay unchanged when adjusting the fader.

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
