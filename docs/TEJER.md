# Weave (Tejer): Distributing Notes Across Tracks

## Normal Usage

1. Select an instrument track and open **FX → + Thread**. The current instrument stays checked.
2. Check the other instruments to link. A track already on another bus stays with that bus.
3. Choose **Alternate notes** for round robin or **Play together** for layers. Click **Apply** to arm the shared MIDI input. **Cancel** discards the draft.

**Thread · Alternate** or **Thread · Together** reopens the container on any linked instrument. **Bus FX** selects the shared group for mix controls. Open **Thread** on the bus to edit all members, change the note order, or use **To folder** to bring its members together as an ordinary group. Move bus clips and clear explicit MIDI routes before converting it.

To play a clip from any lane, right-click it, open
**MIDI Output**, and choose the Thread by name. If there are multiple Threads,
the menu lists them. The clip keeps its lane and position; its title displays
**→ Thread name**. **Lane output** restores automatic routing: on a Thread's
lane it distributes across its branches, and on a child track only that track
plays. Both Play and export use the same selected output. Neither an environment
variable nor a Lua file is required for this workflow.

An existing group can become a Thread from its FX rack. In **Alternate notes** mode, the default order is A-B-C-A-B-C for three instruments. On the bus, **Order…** accepts
`1,3,2` to repeat A-C-B. The project stores the sequence per Thread. If you
delete a branch, its steps are removed and the remaining steps continue pointing
to the same instruments. `auto` clears the group's sequence and returns to
automatic order, unless a global Lua rule was loaded at startup.
`:hilo.rule '1,3,2'` also works.

## Optional Lua Rule

To customize branch order, the Lua file returns a table with `steps`: a list of
positions of child tracks that have an instrument, 1-indexed in their visible
order. The list repeats for each accepted NoteOn.

```lua
return { steps = { 1, 3, 2, 1, 3, 2 } }
```

This example distributes six notes as A-C-B-A-C-B. An A-B-C example is provided
in `assets/scripts/hilos/tejer.lua`. To use it from the project root:

```bash
HAY_WEAVE_RULE_SCRIPT=assets/scripts/hilos/tejer.lua bash scripts/run.sh
```

This command is for script authors. The UI does not ask for this variable. The
example file requires three instrument branches.

The Lua VM runs once when the application opens. The result is validated and
converted into a sequence of 1–64 steps targeting 2–16 branches. Per-note branch
selection looks up that sequence; it runs no Lua, allocates no memory, and does
not depend on the audio block size. Clips are prepared outside the callback;
live MIDI uses the UI MIDI server. Both use the same step order and preserve the
NoteOff destination. The clip plan breaks ties by frame, event type, clip, and
note ID. Stop, focus or mode change, and seek reset the turn counter and release
active notes. The live registry holds up to 4096 pending keypresses. If
exceeded, it releases voices and suspends new notes until Stop or AllNotesOff;
the status bar indicates this. Sustain is released before removing a branch and
restored on a new branch if the pedal is still held.

If the rule is invalid or references a branch that does not exist, Play is
rejected and live MIDI routing has no destinations, with the error shown in the
status bar. The file has a 16 KiB limit and uses the existing Lua sandbox. The
application must be restarted to load changes to the file.

**Current scope:** each Thread's rule takes priority over the optional global
Lua rule. The project stores the prepared sequence, not the Lua script; no Lua
runs in the callback. ID-less physical MIDI matches notes by channel and pitch
in both layer and round-robin modes. Repeated notes with the same pair are
released in reverse order. NoteOff preserves the chosen branch even if the turn
changes or another branch is removed. Clips preserve note identity and
expression in their prepared route.

You can delete a child track during Play as long as the Thread retains at least
two instruments. On the next audio block, that track stops reading clips,
releases notes and the sustain pedal, and keeps its instrument and effects alive
to process the tail. The tail has a ten-second limit with a fade-out at the end.
Stop ends playback and frees resources; all other structural edits require
stopping the transport.

Live MIDI immediately routes to the remaining branches. Clips already playing
keep their prepared distribution: turns belonging to a deleted branch play
silent. Press Stop and Play to apply the new distribution to clips.

**Export:** "Export audio" renders the Thread's MIDI clips using Hay Piano and
Hay Sampler on its branches. Master sums the branches, and "files per track"
produces one stem per branch. VST3 instruments and effects do not yet have
offline rendering.
