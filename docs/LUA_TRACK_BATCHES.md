# Track Batches from Lua · PR-02 Contract

Status: **implemented in PR-02**. `track.script` executes a Lua file;
`track.template.two` and `track.template.hilo` execute bundled templates. They commit the
batch through the same headless executor.
See [Plan](PLAN_LUA_MULTITRACK_HILOS.md#pr-02--automatizar-pistas-desde-lua).

## Usage

From `[+]`, select **Lua · two-track template** or run `:track.template.two`.
It creates `"Voz principal"` and `"Voz doble"` with level, pan, and a Hay Utility on each.
The editable source lives in
[`assets/scripts/tracks/two_tracks.lua`](../assets/scripts/tracks/two_tracks.lua).
To run your own copy, use `[+]` → **Run track script…** or
`:track.script '/path/to/script.lua'`.

The script receives `tracks` (an ordered array of tracks with `id`, `name`, `kind`,
`parent`, `instrument`, `muted`, `solo`, `level`, `pan`, and `fx` tree) and
`track_revision`. It returns a dense array of operations; mutating the `tracks` table
does not alter the session. Existing IDs are integers; newly created tracks are referenced
by their string handle:

```lua
return {
    { op = "insert_audio", handle = "vocal", name = "Vocal" },
    { op = "level", track = "vocal", value = 75 },
    { op = "pan", track = "vocal", value = 60 },
    { op = "fx.insert_utility", track = "vocal", gain = 0.9 },
}
```

Additional operations include `group` (`handle`, `name`, `members`), `hilo.mode` (`track`,
`mode` set to `layer`, `round_robin`, or `off`), `rename` (`track`, `name`),
`move` (`track`, `after`), `mute`, and `solo` (`track`, boolean `value`). Supported FX
operations are `fx.insert_utility`, `fx.insert_serial`, `fx.insert_parallel`, `fx.rename`,
`fx.toggle`, `fx.remove`, `fx.duplicate`, `fx.parameter`, and `fx.move`. An existing FX is
referenced by `fx` (integer ID); positioning uses **one** of `inside`, `before`, or `after`
(FX IDs), and omitting position appends to the end of the root. New containers are inserted
empty. Handles of created tracks are reported as `handle=TrackId` on commit; a failed
commit returns no IDs.

## Source and snapshot

On the session thread, the controller captures an immutable, consistent copy of:

- `TrackId`, order, name, `TrackKind`, parent, instrument, `hilo_mode`, mute, and solo for
  each track;
- fader level and pan for the same row (`track_levels` and `track_pans`, integers from 0 to
  100; 75 is unity fader and 50 is center pan);
- FX tree per track, with `FxId`, type, position, name, bypass, device identity, and
  parameters. Musical data is copied, never DSP instances;
- a session source revision covering tracks, mixer, and FX. It advances on wired keyboard,
  mouse, MIDI Learn, and Lua edits; a future Loro import connected to the UI must advance
  the same revision.

Public references use `TrackId`/`FxId`, not row indices. Indices are only used for display
order and reconciling the current mixer vectors. The snapshot excludes clips and UI state
as editable script fields. The UI captures the musical model and its mixer vectors. Before
committing, it builds and validates a candidate projection in `ProjectDoc` (Loro) with
tracks, FX, and MIDI clips. Schema 4 does not yet store levels, pan, audio, or colors; the
UI does not yet maintain a live-connected Loro document.

## Typed operations in the first version

An ordered batch may request:

| Operation | Constraint |
|---|---|
| Create Audio track | Required name and temporary handle; `after` and `parent` are optional. Omitting position appends to the end of the chosen level |
| Rename track | Non-empty, single-line name, up to 128 UTF-8 bytes |
| Move track | Existing target within the same group or level; respects contiguous child ordering |
| Set mute, solo, level, or pan | Absolute values; level and pan are integers from 0 to 100 |
| Edit a track's FX | Variants supported by `FxEdit` over Hay Utility chains and serial/parallel containers; parameter values validated by the descriptor |
| Configure Thread (Hilo) | `hilo.mode` only on a group; child tracks with instruments act as its branches. The batch does not instantiate new instruments |

`group` takes a handle and at least two existing root members or members created earlier in
the batch. It shares `TrackEdit::Group` and single-level group validation; it does not
expose arbitrary writes to `parent`.

For a group created within the same batch:

```lua
{ op = "group", handle = "thread", name = "Thread", members = { "a", "b" } },
{ op = "hilo.mode", track = "thread", mode = "round_robin" },
```

`:track.template.hilo` groups the first two root tracks with distinct instruments, sets
round-robin mode, and inserts Hay Utility on each branch. The instruments must already be
loaded before running the template.

Lua indices as IDs, names as references, free mutation of `Track`/`FxNode` tables, track
deletion or duplication, recording, buses, plugin state, audio, and new DSP functions are
not accepted. A chain containing VST3 or Spectrum cannot be batch-edited because it
requires preparing host instances or taps, though it is preserved intact when editing other
fields. The v1 MIDI package API remains separate: batches use `track.script`, not
`midi.tool`.

## Handles, revision, and commit

Each creation declares a unique local handle. Subsequent operations may reference it;
forward references, duplicates, and handles from another batch are rejected. The executor
reserves permanent IDs at commit time and returns a `handle → TrackId` map only if the
entire batch publishes. IDs are never reused; a rejection may consume internal numbers, but
it never creates visible tracks.

The executor applies operations **in order** onto a private candidate and validates each
step and the resulting full state: unique IDs, present targets, parent kind, single-level
groups, contiguous children, exclusive instrument assignment, acyclic FX without stale
targets, finite parameters, and `FxChain` limits (32 nesting levels and 256 nodes per
track). A batch allows at most 128 operations and 64 new tracks. Source size is capped at
256 KiB and runs in the 8 MiB / 250 ms Lua sandbox. Exceeding any limit rejects the entire
batch. UI and Lua actions must share structural validation rather than duplicating it.

Before publishing, the captured revision is compared against the current revision. If it
has changed, the entire batch is rejected as stale; no automatic rebase is attempted.
Publishing tracks, levels, pan, FX, and row maps happens as a single session transition
with a single revision increment. Clips and MIDI mappings preserve their targets via the
old-to-new index map keyed by `TrackId`. Selection, cursor, color, and presentation
reconcile using that same map. If preparation or validation fails, none of those structures
are replaced. Audio resources are prepared outside the callback; the callback only receives
already-prepared plans.

Errors distinguish `lote_obsoleto`, `limite`, `referencia_invalida`, `operacion_invalida`,
`estructura_invalida`, and `recurso_no_disponible`. They report the 1-based operation
index, its type, and the cause; an error prior to stepping (for example, a stale revision)
refers to the entire batch. Lua receives the error and never gets a partial handle map.
Atomicity covers **local batch application**, not global undo/redo.

## Loro and future collaboration

`ProjectDoc` already stores IDs, track fields, and FX in movable maps/lists, reconciles
without recreating order, and validates a `merge` on a copy before publishing. The batch
validates a candidate projection before replacing the session. Persistent `ProjectDoc`
wiring to the UI remains pending: once in place, it must reconcile tracks/FX by ID and
publish the document alongside the local edit. Full CRDT ordering will not be rebuilt for
a simple rename. While mixer, audio, and colors are not in the schema, they are kept
separately; a Loro snapshot alone does not restore the entire batch.

Future collaboration can transport the existing Loro updates. To support that, the snapshot
will also need to capture the document's causal frontier alongside the local revision; a
compatible remote import will advance the revision and require re-running the captured
batch. Before accepting remote changes, a candidate is materialized and validated, and the
session is reconciled by `TrackId`. CRDT merging is not a distributed transaction: this PR
adds no networking, automatic conflict resolution, mixer synchronization, or shared undo.
