# Lua Tool Packages · v1 Contract

Use a single Lua file to publish a MIDI tool and its musical presets in [the Browser](LUA.md#from-the-browser). Editing the Lua source, named variations or translations requires only a refresh. Each musical preset adds one undoable, bypassable MIDI FX step to its clip. Projects save tool IDs, parameter values, note selections, grid and scale. They do not embed Lua source. Install the same packages on other machines or print a copy first. If a tool is missing or fails, the clip plays its source and the rack shows the error. Audio processing and track creation use separate APIs.

## Format and example

A package is a UTF-8 `.lua` file that returns a table containing metadata and a
`run(context, params)` function. It is loaded via `mlua`, already present in the project;
v1 requires no TOML manifest, Serde, or Lua package manager.
The file is evaluated inside the sandbox even when only reading metadata.

Installable example for the user tools directory:

```lua
return {
    api_version = 1,
    id = "user.midi.accent",
    name = "Lua · accent notes",
    description = "Increases the velocity of selected notes.",
    parameters = {
        {
            key = "amount", label = "Accent", kind = "number",
            default = 12, min = 0, max = 126, step = 1,
            whole = true, unit = "velocity",
        },
    },
    presets = {
        {
            id = "lift", group = "expression", arguments = {"8"},
            name = "Lift the melody", description = "Add 8 velocity points.",
            translations = {es = {"Resaltar melodía", "Sube 8 puntos de velocity."}},
        },
        {
            id = "punch", group = "expression", arguments = {"18"},
            name = "Punchy attack", description = "Add 18 velocity points.",
        },
    },
    run = function(context, params)
        for _, note in ipairs(context.notes) do
            if note.selected then
                note.velocity = math.min(127, note.velocity + params.amount)
            end
        end
    end,
}
```

| Field | v1 rule |
|---|---|
| `api_version` | Required integer, exactly `1`; any other value is rejected |
| `id` | Required, 3–64 ASCII bytes; dot-separated segments matching `[a-z][a-z0-9_]*`; at least two segments |
| `name` | Required text, 1–128 UTF-8 bytes |
| `description` | Required text, 1–512 UTF-8 bytes |
| `parameters` | Required dense, ordered array of 0–32 descriptors |
| `presets` | Optional list of up to 128 musical variations |
| `run` | Required Lua function; not executed during registration |

In **Browser → Presets → MIDI actions**, click **↻** to reload the package. **Expression** shows the two named edits above. **Lua** opens the tool with an editable amount. If the new file is invalid, Jap keeps the last successful registry.

Give each preset its own stable lowercase identifier within the package. Keep it stable if you rename or reorder the entry. Use `harmony`, `rhythm` or `expression` for the group. Supply one string per parameter in declaration order, including numbers and booleans. Use an empty table for a tool without parameters. Optional translations map two-letter language codes to a pair of strings for the name and description. Other languages use the default text.

Unknown fields, wrong types, and metatables on the descriptor or its parameters are
rejected. Reading inspects raw fields without invoking `__index`.
Descriptive strings forbid NUL and newlines; whitespace-only strings are not valid names
or descriptions. Text length limits are measured in UTF-8 bytes.

The ID identifies the tool regardless of its display name or filename.
`hay.*` is reserved for packages bundled with the application; user packages use another
prefix, such as `user.midi.accent`. The API version describes the protocol; each valid
reload also gets an internal registry generation. That generation is not chosen by Lua and
does not replace the tool ID.

## Parameters and commands

Each parameter requires `key`, `label`, `kind`, and `default`. `key` matches
`[a-z][a-z0-9_]*`, is 1–64 bytes, and is unique within the package. `label` is 1–128 bytes;
`hint` is optional and up to 256 bytes. Both follow the descriptor string rules; omitting
`hint` is equivalent to an empty string.

| `kind` | Value and additional fields |
|---|---|
| `number` | Required finite numeric `default`, `min`, `max`, `step`; `min < max`, `step > 0`. Optional booleans `whole` and `min_exclusive`, defaulting to `false`. Optional `unit` string up to 32 bytes, defaulting to empty |
| `text` | `default` is a 1–1024 byte string with no NUL or newlines and not whitespace-only; user-supplied values share the same limits |
| `bool` | `default` is a Lua boolean, with no coercion from numbers or strings |

Numeric values must satisfy their bounds; when `whole` is true, `min`, `max`, `step`, and
`default` must also be integers. Exclusive minimum requires `value > min`; maximum is
inclusive. `step` guides the UI control and does not quantize typed values. An invalid
default invalidates the entire package.
Fields belonging to another parameter kind are rejected; v1 includes no lists or custom
widgets. Validation of numbers, text, and booleans reuses the action contract, with the
package's additional bounds enforced by the host.

The command is `midi.tool <id> [values...]`, with positional arguments in declared order.
With parameters and no values, it opens the form pre-filled with defaults. If values are
supplied, all of them must be provided; a wrong argument count produces an error. A tool
with no parameters executes directly. The catalog uses the same invocation as the command.
Existing tokenizer and quoting rules are preserved; commands are never passed to a shell.

The host passes `params` as a keyed table of typed, validated values. It never interpolates
values into Lua source. Packages cannot register arbitrary command names.
`midi.script.accent` keeps its alias and invokes `hay.midi.accent` with `amount = 12` when
registered; `midi.subdivide` keeps its alias and invokes `hay.midi.subdivide` with the
grid captured at invocation. The subdivide button and gestures share this path. Before a
valid reload, or if the package is missing from the registry, both aliases keep the
previous built-in implementation. A failed reload preserves the last valid registry. An
explicit `midi.tool` invocation with a missing ID always errors; it never uses that fallback.

## Location and explicit loading

Jap looks for `assets/scripts/tools/midi/` beside the running executable first, so each
installed version can keep its own factory bank. If that directory is absent, Jap uses
the normal bundled asset search, which includes the development checkout.
Keep custom packages in `dirs::config_dir()/hay-daw/tools/midi/`. On Linux this defaults
to `~/.config/hay-daw/tools/midi/` and respects `XDG_CONFIG_HOME`.
The headless core receives paths from the host and imports neither `dirs` nor GPUI.

The `midi.tools.reload` action reads and registers packages from both directories on a
worker. Add a `.lua` file and press **↻** under **Browser → Presets → MIDI actions**
to update the bank and the `[+]` list.
No scanning happens during rendering, form opening, or tool execution, and there is no
automatic file watching in v1.

Loading traverses only top-level regular `.lua` files, without following symlinks or
descending into subdirectories. A missing directory is treated as empty; other read errors
reject the reload. If no user configuration directory exists, it is reported and only the
bundled root is used. Paths are sorted for reproducible diagnostics.
At most 1,024 entries per directory are inspected, with limits of 128 total packages and
8 MiB of accumulated source; exceeding any limit rejects the load.

Reload builds a complete candidate registry. A duplicate ID across files, a reserved prefix
in the user directory, or an invalid package rejects the entire candidate: the previous
registry is preserved and the error is shown. On a failed first attempt, native actions
remain available. There is no silent precedence by read order and no shadowing of native
actions.

## Registry, reload, and lifetime

1. The worker reads sources within the limits above and evaluates each descriptor in an
   isolated VM with no MIDI context. `run` is only checked to be a function.
2. It copies validated metadata into owned Rust values and retains the associated source
   bytes. The catalog indexes that data; it retains neither a VM nor Lua functions. Disk
   changes take effect only after a successful reload.
3. It publishes the full candidate as a new generation. A removed file stops being offered
   after a successful reload. Only one reload may be active at a time; concurrent requests
   receive a "reload in progress" error without spawning overlapping jobs.
4. An open form captures the ID and generation. If the generation changes before submission,
   submission is rejected and the user is asked to reopen the form. Values are never
   reinterpreted against new parameter definitions.
5. An already-submitted edit keeps its original source and metadata until completion. It
   may complete with that version across a reload, including package removal; it must still
   pass the clip validation described below.

`ActionParameter<String>`, `OwnedActionSpec`, and `OwnedCatalogEntry` hold owned strings
and parameters. Generic types default to static references for native actions. `ActionForm`
uses the owned representation for both paths; it shares Kit controls and value validation
with no memory leaks or retained VMs. `PackageForm` captures package and generation;
`ToolInvocation` holds the source and pre-validated typed values. The catalog stores
metadata and commands, not VMs.

## Execution and edit preservation

Each invocation uses a fresh VM on a worker. The captured source is re-evaluated and its
metadata verified against the registered metadata before calling `run`. The descriptor must
be deterministic across evaluations of the same source; any mismatch is rejected. VM state
never persists between invocations.

`context` contains `notes`, `controls`, `new_notes`, `length`, `ppq`, `grid_ticks`, and
`scale`, following the units and rules of [the current MIDI API](LUA.md#lua-contract).
`notes` and `controls` are copies; without a selection, all notes have `selected = true`.
Each note row includes `instrument` as a read-only field. `scale.root` and `scale.intervals`
capture the piano roll's active scale. The host retains references to all three arrays;
replacing them is rejected. `length`, `ppq`, `grid_ticks`, and `scale` are input data.

Existing rows in `notes` keep their identity and order. To add notes, a package may append
rows to `new_notes` with `source_id`, `start`, `duration`, and `pitch`; `selected` is
optional and defaults to `false`. `source_id` must point to an existing note and, when a
selection exists, belong to it. Rust copies its instrument and expression, validates
position, duration, and pitch, assigns IDs, and inherits mute state. The 16,384-note limit
applies to the full output. This output cannot remove or reorder existing notes.
`run` returns `nil`; any other return value is rejected.

The identity contract is preserved: do not remove/reorder existing notes or alter their IDs;
use `note.cuts` to subdivide and `context.new_notes` to generate new voices. Controls
support the operations documented in [MIDI controls](LUA.md#midi-controls). The host
validates the complete notes and controls, assigns IDs, and produces the same `MidiEdit` as
the existing path. An error in either array rejects the entire edit.

The UI applies the result through the shared controller only if the captured `ClipId` and
pattern still match, the clip is not locked, and no drag is active. It preserves existing
rules for selection, mutes, and note descendants. Lua is never given the mutable model, a
commit handle, or audio resources. Reloading never alters clip contents on its own.

## Limits and errors

The existing sandbox is maintained: restricted base library, math, string, and table; no
access to files, network, GPUI, audio, `require`, `dofile`, `loadfile`, `load`, `pcall`, or
`xpcall`. Only text source is accepted, never precompiled bytecode. Each file is capped at
256 KiB and each VM at 8 MiB of Lua memory.

The per-package budget is 250 ms via a hook every 1,000 instructions: during registration
it covers evaluation; during invocation it covers evaluation and `run` combined, without
resetting the budget between them. It does not guarantee a hard cutoff inside C functions
and does not include host I/O or validation. It is not a real-time contract.
Input and output keep the limits of 16,384 notes and 65,536 controls.

Every error identifies the phase (`load`, `descriptor`, `arguments`, `execute`, `result`,
or `stale`), path, ID when known, field when applicable, and explanation.
Example: `descriptor · /path/accent.lua · user.midi.accent · parameters[1].default: out of
range 0–126`. The host reports the error outside audio. Internal error layout is up to the
implementation; these observable fields are mandatory.

## Delivery status and checks

| PR-01 commit | Capability and verification |
|---|---|
| 2 · registry · implemented | Headless loading, types/fields, limits, unknown API, duplicate IDs, atomic publication, removal, and snapshot preservation on failure |
| 3 · execution · implemented | Catalog/command/form, shared validation, fresh VM and stable metadata, untouched result on error, concurrent edit rejection, and in-flight job after package removal |
| 4 · Accent and Subdivide · implemented | Reloadable bundled packages, existing aliases and controls preserved; failed reload keeps previous registry |

The current API lives in `elevate::scripting::packages`: `PackageDirectories` receives
paths from the host and `PackageRegistry::reload` loads synchronously outside UI/audio.
`get` and `packages` expose immutable snapshots containing source and descriptor;
`generation` increments only when a valid reload is published. `PackageError` stores phase,
path, known ID, field, and explanation. When the ID has not been resolved, the path is
reported as `<registro>`, since no file is associated yet. Reading a snapshot never touches
disk. Symlink root directories are rejected.
`ui/lua_tools` resolves configuration paths, reports a missing user directory, and
coordinates a single reload worker. `PackageRegistry::request` resolves both commands; the
form and typed arguments build `ToolInvocation` with the same validator.
`ToolInvocation::edit_midi` re-evaluates source/metadata and calls `run` under a single VM
budget. `MidiScriptTarget` validates the target before the shared controller applies the
`MidiEdit`.

Tests in `tests/lua_packages.rs` and `tests/lua_tools.rs` exercise real temporary files,
commands and forms, captured sources, bounded evaluation, result errors, and an in-flight
job on another thread after removing the package. Library and palette tests cover unstable
metadata, search, selection, and suggestions.

```bash
distrobox enter gpui-dev -- cargo test --no-default-features --lib --test lua_packages --test lua_tools --test scripting --test hay_acent --test catalog --locked
distrobox enter gpui-dev -- cargo test --bin daw-gpui ui::palette --locked
```
