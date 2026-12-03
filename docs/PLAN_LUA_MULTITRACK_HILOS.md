# PR Plan: Lua Kit, Multitrack, and Threads (Hilos)

Date: 2026-11-11. Status: PR-01 and PR-02 implemented; PR-03 has all five
increments implemented, headless tests passing, and behavior confirmed by the
user in the application. Listening steps and measurements were not recorded.
Accent and Subdivide use reloadable packages.
The numbers identify deliverables in this plan, not open PRs on GitHub. The
repository does not yet have a configured remote.

Complementary deliverable: **Hay Acent**, four MIDI script presets in `1fc521f`
([usage](LUA.md#hay-acent)). It uses the file script runner; its format is
independent of the package registry. Time from first recorded read to commit:
3 min 42 s (2026-11-11, 06:40:06–06:43:48 UTC), including checks and waiting
for permissions, excluding the subsequent documentation/tracking commit. All 4
Hay Acent tests and all 7 existing runner tests passed; `scripts/check.sh`
stopped on pre-existing formatting differences in unrelated files. No manual
listening check was performed.

## Goal

Enable creating tools, components, track setups, and musical behaviors
primarily in Lua, on top of an engine that plays multiple tracks and hosts
independent plugin instances. "Threads" (Hilos) will be the container for
chains and branches; "Weave" (Tejer) will distribute notes across their
instruments via round robin.

Every PR must deliver a capability that can be used or heard. New abstractions
are introduced alongside their first real consumer. A collection of interfaces,
empty modules, or buttons without behavior is not considered a finished
deliverable.

## Verified Starting Point

| Exists today | Relevant limit for this plan |
|---|---|
| Lua 5.4 via `mlua`, note/CC editing, and push logic | Built-in tools are registered in Rust; there is no general component kit |
| Tracks, clips, and IDs; recursive series/parallel FX chains | Parallel audio executes branches sequentially on CPU |
| VST3 host for instruments and effects, editors, and separate scanning | One VST3 instrument per session; persisted state, PDC, and auxiliary buses are missing |
| CPAL, `rtrb`, prepared FX plans, and publication with off-callback retirement | Audition players remain separate; live multitrack mixing is missing |
| Offline export with mixing of compatible sources | Uses a different render path and rejects VST3 |
| Loro document for tracks, FX, and MIDI | Does not represent a full session with audio and mix; do not enable global Open/Save from this subset |

References: [editing guide](EDITING_GUIDE.md), [architecture](ARCHITECTURE.md),
[status](PROTOTYPE.md), [component philosophy](../README.md), [Lua](LUA.md),
[VST3](VST3.md), and [planned ports/modulation](VISUAL_MODULATION.md).
Those documents contain historical sections: verify their claims against the
code when starting each PR and update any affected by the change.

## Decisions Guiding the Tasks

- **Lua as the primary extension tool.** Metadata, actions, composition,
  presets, musical rules, and declarative presentation belong in the kit. Rust
  provides reusable operations, validation, adapters, and engine execution.
- **Measured performance.** Do not move a musical rule to Rust merely by
  assuming Lua will be slow. PR-08 introduces a usable test and measurements of
  the real path. General Lua does not gain real-time guarantees simply by having
  a timeout.
- **Two explicit execution contracts.** Editing/preparation allows general Lua
  within the existing sandbox. Live processing requires a bounded, prepared, and
  verified profile. Do not send a note to a worker and wait for its response
  from the callback.
- **One engine and one clock.** GPUI represents state. The transport advances by
  frames; audition adapters are gradually integrated without maintaining two
  active transports.
- **Independent identity.** Separate plugin type, instance, track, port,
  parameter, and note. Two instances of the same plugin have distinct state. A
  musical "Thread" (Hilo) does not require creating an operating system thread.
- **Format-independent contract (VST3/CLAP).** Typed ports, frame-offset events,
  timing context, parameters, latency, sound tails, and serializable state.
  Format-specific types remain inside their adapter. Model base value and
  modulation as distinct concepts without promising capabilities a plugin does
  not expose.
- **Prepared resources.** Loading, graph compilation, I/O, and expensive
  destruction happen outside audio; buffers and queues have bounded capacity.
  Overflows must have an explicit response that preserves note releases.
- **Dependencies.** Reuse CPAL, `rtrb`, FunDSP, `mlua`, Loro, and `vst3`. CLAP
  is addressed in PR-15; any new dependency requires the review and approval
  described in `AGENTS.md`. This plan does not authorize installing it ahead of
  time.

A graph description produced by Lua can be compiled into a native plan. This
does not mean compiling arbitrary Lua programs to native code. The live
contract of PR-08 is evaluated separately.

## PR Sequence and Value

The table order is the recommended path. The dependencies column expresses
technical prerequisites; it does not authorize starting multiple changes at
once.

| PR | Visible deliverable | Depends on |
|---|---|---|
| PR-01 | Add a Lua tool to the catalog without recompiling | — |
| PR-02 | Create and configure multiple tracks with a script | PR-01 |
| PR-03 | Insert a Lua-defined audio component and move its controls | PR-01 |
| PR-04 | Hear clips from multiple tracks together | PR-03 |
| PR-05 | Hear independent built-in instruments on multiple tracks | PR-04 |
| PR-06 | Use multiple VST3 instances on the same transport | PR-05 |
| PR-07 | Combine instruments and effects inside Threads | PR-02, PR-03, PR-06 |
| PR-08 | Apply a Lua musical processor and measure its real cost | PR-01, PR-05 |
| PR-09 | Weave notes across instruments using Lua rules | PR-07, PR-08 |
| PR-10 | Save, restore, and duplicate a Thread with its plugins | PR-09 |
| PR-11 | Keep tracks and branches aligned with latency-inducing plugins | PR-07 |
| PR-12 | Mix through buses and connect sends and sidechains | PR-11 |
| PR-13 | Export the exact same processing that is heard live | PR-10, PR-12 |
| PR-14 | Utilize multiple cores in projects with independent branches | PR-08, PR-12, PR-13 |
| PR-15 | Insert CLAP plugins into the same tracks and Threads | PR-06, PR-10, PR-12, PR-13, PR-14 |

## Initial Estimate

Effort ranges for one person experienced in Rust and audio, working full time.
They include implementation, targeted checks, integration, and PR-specific
documentation. They exclude review wait time, external dependencies, test
plugin availability, and environment blockers. These are initial estimates and
should be recalibrated against actual work per deliverable; they are not
committed dates.

| PR | Person-days |
|---|---:|
| PR-01 | 2–4 |
| PR-02 | 3–5 |
| PR-03 | 4–7 |
| PR-04 | 6–10 |
| PR-05 | 5–8 |
| PR-06 | 5–9 |
| PR-07 | 4–8 |
| PR-08 | 5–10 |
| PR-09 | 4–8 |
| PR-10 | 5–9 |
| PR-11 | 4–8 |
| PR-12 | 4–7 |
| PR-13 | 5–9 |
| PR-14 | 5–10 |
| PR-15 | 7–14 |
| **Sequential total** | **68–127 (approx. 14–26 weeks)** |

The sequential calculation assumes a single person and five workdays per week.
Concurrency can reduce calendar time only when dependencies are satisfied;
integration and conflict resolution add work, and total effort does not
disappear.

First milestone: PR-01 through PR-03 make the Lua kit useful. PR-04 through
PR-07 deliver multitrack playback and instrument composition. PR-09 delivers
Weave. The final PRs expand fidelity, interoperability, and processing
capacity.

## Common Instructions for the AI Implementing Each PR

1. Read `AGENTS.md` and the applicable rows of `docs/EDITING_GUIDE.md`. Check
   `git status` and prerequisite status: there are currently many prior local
   changes. Do not include them in a PR commit or overwrite them.
2. Implement only the single selected PR. If it is already partially solved,
   reuse what exists. The paths listed below are entry points, not a mandate to
   create every cited file or a closed design.
3. Keep `musical` and `catalog` headless; `audio` and `instruments` must not
   import GPUI. The UI and Lua call the same model/controller operations.
4. Add only tests that protect a contract or a real failure mode. A graph test
   must verify sound, events, or timing; counting nodes does not prove
   processing.
5. Demonstrate the stated behavior. Record what was verified in memory, what
   was actually heard, and what remains pending; never conflate those claims.
6. Run targeted checks first, then the project's required verification.
   Distinguish pre-existing failures from introduced regressions; do not fix
   the whole tree as part of a small PR.
7. Update the file map, contracts, and status when they change. Make small
   commits covering only the chosen scope.
8. Each item in the commit list on the `index.html` board represents a planned
   commit. After integrating that commit, the coordinator marks the
   corresponding item with `data-status="done"` and updates the board in a
   separate `docs(progress)` commit. This keeps the functional commit focused
   on a single intent and prevents multiple agents from editing the board
   concurrently across branches. If the commit sequence changes, also update
   the count and description on the board. Do not mark a commit done merely
   because it was created on a branch: it must be integrated into the agreed
   branch.
9. Do not mark a PR complete if only infrastructure exists or if an alternative
   alters its stated value. If it needs to be split, keep a useful
   demonstration in each deliverable and update its dependencies here.

## PR-01 — Register Lua Tools Without Recompiling

**Suggested title:** `feat(lua): load tools from declarative packages`

**Progress:** 4 of 4 commits: contract `5bec9fe`, registry `7ce9d63`, execution
`0fd3849`, and tool migration `8d6b0aa`. [Contract v1](LUA_PACKAGES.md).
Elapsed time to the first documentation commit: **12 min 50 s**
(2026-11-11, 05:45:16–05:58:06 UTC), including waiting for permissions. Prior
exploration and the subsequent board-tracking commit are excluded. This
measures the documentation step; do not extrapolate it to implementation
commits.

**Value:** add a new MIDI tool by copying a Lua package, with an entry in
`[+]`, a command, and a form generated from its parameters.

Commit 3 (`0fd3849`) wires `midi.tools.reload` and `midi.tool <id>` to the
catalog, form, and MIDI controller. Reload preserves the registry on errors;
stale forms are rejected and submitted jobs retain their source.
[Usage and status](LUA.md#herramientas-registradas).

Commit 3 checks: 91 headless tests passed, clean build, and 62/63 binary tests
passed. The pre-existing profile failure persists (width 180 vs. 237);
`scripts/check.sh` stops on pre-existing formatting. 16 tests were added. No
interactive check was performed. Time from recorded start mark to commit:
48 min 14 s (22:53:14–23:41:28 UTC), including checks and waiting for
permissions; excluding initial exploration and subsequent documentation
tracking.

Commit 4 (`8d6b0aa`) ships `hay.midi.accent` and `hay.midi.subdivide` as
packages; keeps `midi.script.accent`, `midi.subdivide`, the button, and piano
roll gestures. Aliases use the published registry and fall back to the built-in
implementation until the first valid reload. No tests or compilation were run
in this increment, nor was an interactive check performed.

**Entry points:** `src/scripting/packages/`, `src/scripting/{notes,controls,output,target}.rs`,
`src/catalog/{entry,tools}.rs`, `src/actions{,/owned}.rs`,
`src/ui/{lua_tools,scripting,action_form,palette}.rs`, `assets/scripts/tools/midi/`,
`assets/scripts/midi/`.

**Tasks**

- [x] Define package v1: stable ID, API version, name, parameters, and editing
  function. Document its location and explicit loading; avoid scanning disk
  during rendering.
- [x] Create a dynamic metadata registry that coexists with native actions. The
  catalog does not instantiate plugins or hold a VM as a descriptor.
- [x] Adapt the existing form and dispatch to use the same validated contract.
- [x] Migrate Accent and Subdivide as packages while preserving existing
  aliases. Reload publishes both tools; an error preserves the last valid
  registry.
- [x] Preserve limits, ID-based validation, and stale-result discarding from
  MIDI editing. A duplicate package or incompatible API produces a clear error.

**Acceptance:** a second tool appears and transforms a selection without
touching Rust or recompiling. An invalid script leaves the clip untouched.
Existing actions continue resolving their parameters through the same path.
Implementation is ready; in-app verification remains.

## PR-02 — Automate Tracks from Lua

**Suggested title:** `feat(lua): edit tracks via validated batches`

**Contract and implementation:** [snapshot, operations, revision, handles,
errors, Loro, and limits](LUA_TRACK_BATCHES.md). `track.script` and
`track.template.two` are available; Loro still has no persistent UI connection.

**Value:** run a Lua template that creates two tracks, names them, and
configures their levels or chains without repeating operations by hand.

**Entry points:** `src/musical/track{,/management}.rs`, `src/musical/fx/`,
`src/ui/{track_actions,audio_actions}.rs`, `src/scripting/`, `src/project/`.

**Tasks**

- [x] Expose a snapshot with IDs and typed operations for tracks, mixing, and
  already supported FX. Share validation with keyboard and mouse operations.
- [x] Have Lua produce a batch of changes. Validate the entire result against
  the source revision before publishing; never leave half a batch applied.
- [x] Resolve references between new tracks in the same batch using temporary
  handles and return their final IDs on commit.
- [x] Add a built-in template and errors tied to the failing operation.
  Preserve clips, selection, and mappings when editing structure.

**Acceptance:** the template produces both configured tracks. A nonexistent
target, a cycle, or an incompatible concurrent edit rejects the entire batch.
This atomicity is not advertised as global undo/redo, which does not exist yet.

## PR-03 — Create an Audible Component from Lua

**Suggested title:** `feat(lua): compose audio devices from existing primitives`

**Initial contract:** [descriptor, ports, graph, macro, limits, and
reload](LUA_AUDIO_COMPONENTS.md). Headless and Track FX implementation
available. The rack audio and reload tests pass; the user confirmed it works in
the application and approved the style. Listening steps and measurements were
not recorded.

**Value:** insert from `[+]` a Lua component with two Volume stages and a gain
macro that genuinely modifies the audio.

**Entry points:** `src/devices/{mod,utility}.rs`, `src/component.rs`,
`src/primitives.rs`, `src/musical/fx/`, `src/audio/effects/`, `src/ui/fx/`.

**Tasks**

- [x] Extend the package with ports, stable-ID parameters, initial values,
  graph, and declarative controls; compose existing primitives in
  series/parallel.
- [x] Validate types, cycles, size limits, and references before preparing
  instances. Keep editable description separate from processing memory.
- [x] Introduce the common processor contract with the minimum needed for this
  component: preparation, blocks, parameters, reset, and declared zero
  latency. Extend it with real consumers in subsequent PRs.
- [x] Generate controls using existing GPUI components and share parameter
  addressing with commands. Apply smoothing where appropriate.
- [x] Load two independent instances. Prepare reload outside the callback and
  keep the previous component on failure.

**Acceptance:** the component produces audio, its macro alters both stages, and
bypass works. Changing one instance does not affect the other. Audio matches
the equivalent native composition after smoothing; Lua is not executed per
sample to construct that chain.

## PR-03B — Reusable Native Filter and Lua Kit v2

Increment approved prior to PR-04: SVF from existing FunDSP, v2 Lua descriptor
compatible with v1, per-node/parameter targets, choice/log controls, and visual
response. Hay Filter package in Track FX; no new dependencies.

Implemented: `dcdfc0e` (core/contract/tests) and `04080be` (UI/usage
integration). Full `scripts/check.sh` passed: formatting, headless tests, 66
binary tests, and compilation. The four dedicated tests verify sound, curve,
isolation, and validation. Interactive listening remains pending.
[Usage and limits](LUA_AUDIO_COMPONENTS.md#incremento-pr-03b-hay-filter-y-kit-v2).

Follow-up fix `d3941aa`: the shared piano applies the MIDI clip track's rack
during load/playback and returns to its assigned track's rack for live notes.
Regression verified with audio through Routing and cutoff changes. Full
`scripts/check.sh` passed, including 67 binary tests.

In PR-04, verify two tracks with the filter on only one, respecting
mute/solo/bypass, and prepare FX at the device's **actual** sample rate. With
the shared transport, a synced LFO can be added; this increment does not
implement it.

## PR-04 — Mix Audio Clips Under a Single Transport

**Progress:** 4 of 4 commits (`3592aa4`, `549688e`, `cfba72d`, `824c6b1`).
Sources prepared outside the callback, mixing on a single stream, controls by
TrackId, and frame-based transport with seek and loop. Lua components are
prepared at the actual output sample rate; republishing controls preserves DSP
state.

Full `scripts/check.sh` passed (79 binary tests, plus headless suites). Tests
cover summing, offsets, overlaps, silence, block partitioning,
mute/solo/level/pan, FX isolation, seek, loops, and preparation at different
sample rates. The user confirmed two simultaneous WAVs. Manual listening of the
new seek/loop remains pending; MIDI + WAV and shared Session were integrated in
PR-05.

**Suggested title:** `feat(audio): play multiple audio tracks on a shared engine`

**Value:** press Play and hear two clips on different tracks, with independent
mute, solo, volume, and pan.

**Entry points:** `src/audio/{playback,output,assets}.rs`, `src/audio/effects/`,
`src/ui/{file_playback,audio_actions,transport}.rs`, `src/musical/{time,scheduler}.rs`.

**Tasks**

- [x] Extract a clip source that processes blocks without owning its own CPAL
  stream. Reuse existing decoding, resampling, and preparation cancellation.
- [x] Create the engine with one stream, frame-based position, and
  floating-point summing with internal headroom; apply output protection once
  on the master.
- [x] Prepare sources, buffers, routes, and execution plan outside the
  callback. Reuse existing publication where it fits and retire resources
  outside audio.
- [x] Process all clips in the range, including overlaps, offsets, trims, and
  silences. Insert existing FX on their correct track.
- [x] Connect Play, Stop, seek, and loop to the same transport. During the
  transition, legacy auditions stop before starting this engine and vice versa.

**Acceptance:** two simultaneous clips mix with the expected sum; mute/solo
does not silence unrelated tracks. Changing block size does not shift starts or
loops. The UI reflects engine frames, and the callback does not decode or
prepare resources.

## PR-05 — Built-in Instances and Per-Track MIDI

**Progress:** voice decoupled from CPAL, voice pool by `InstrumentId`, absolute
MIDI plan by TrackId, and per-target live note releases are implemented. The
fifth increment connects MIDI and WAV on each track's bus, creates independent
samplers with `:sa`, and sums Session percussion on the same clock and stream.
Live audition of piano and sampler retains its individual adapter; piano still
uses a single instance.

**Suggested title:** `feat(audio): play independent instruments per track`

**Value:** two tracks with the same instrument type play different clips
simultaneously, alongside audio tracks.

**Entry points:** `src/instruments/{piano,sampler}.rs`,
`src/audio/piano/{backend,prepare,render}.rs`, `src/audio/sampler/`,
`src/musical/{track,scheduler,midi}.rs`, `src/ui/{audio_actions,sampler,palette}.rs`.

**Tasks**

- [x] Create sampler instances with their own ID and execution state per track.
  Extract synthesis from the player that currently owns the stream.
- [x] Integrate Arrangement piano and sampler into the block-based engine;
  share immutable resources where safe while keeping voices and controls
  independent.
- [x] Add frame-offset events and transport context. Schedule all active MIDI
  clips, preserving the existing musical scheduler.
- [x] Route keyboard and physical MIDI by instance ID. Resolve note releases on
  focus change, stop, seek, or instance removal.
- [x] Integrate the provisional percussion audition into the same output/clock,
  preserving its audition-synthesis status and immutable plan until an explicit
  change.

**Acceptance:** two samplers with different samples and an audio clip sound
together; changing preset, sustain, or notes on one does not affect the other.
Stop leaves no hanging notes, and focus changes preserve the right target for
each release.

## PR-06 — VST3 as a Processor in the Common Engine

**Progress:** Arrangement FX receive `ProcessContext` from the shared
transport, with valid fields and per-subblock offsets. The second increment
assigns VST3 IDs per track and preserves instances, editors, FX, and MIDI
targets across focus changes. The third connects those same processors to the
shared bus during Play, with transport context and live MIDI queue. The VST3
Lua action uses stable IDs and existing load/FX controllers. PDC, export,
auxiliary buses, and parameter automation remain pending.

**Suggested title:** `feat(vst3): integrate independent instances into the multitrack engine`

**Value:** insert two VST3 instruments of the same type and per-track effects,
with synchronized audio and transport.

**Entry points:** `src/audio/vst3/{mod,lifecycle,buffers,events,parameters,process}.rs`,
`src/audio/effects/`, `src/instruments/vst.rs`, `src/ui/vst/`, `src/catalog/plugins.rs`.

**Tasks**

- [x] Adapt the existing host to the common contract and instance IDs. Keep its
  scanning and editor lifecycle; do not write a second host.
- [x] Pass absolute position, tempo, time signature, playback state, and loop
  from the engine, marking only valid VST3 context fields.
- [x] Translate notes and parameter changes at the start of each musical
  segment; the scheduler splits on the event's frame. Represent buses and sound
  tails in the adapter; latency/PDC remains pending.
- [x] Prepare and destroy outside the callback. Each instance processes once
  per block and is never shared concurrently across execution paths.
- [x] Expose supported creation/connection/configuration operations to Lua via
  the load controller and handles, without exposing COM interfaces. See
  [VST3 Lua actions](VST3_LUA.md); internal parameters remain pending.

**Acceptance:** two instances have independent audio and parameters; a
tempo-synced plugin follows Play/Stop/seek. A failed load does not replace
another instance. Separate deterministic tests using a test processor from
manual compatibility checks with real plugins; keep pending export and state
limits visible.

## PR-07 — Threads (Hilos) with Instrument and Effect Layers

**Suggested title:** `feat(hilos): compose instrument and effect branches`

**Value:** a track can trigger two layered instruments, with per-branch effects
and level, using a Thread defined from Lua or from the existing tree.

**Status: closed for the fixed route.** A track group acts as a Thread
container: its children are branches with their own level/FX, and a clip on the
group can use layering or round robin. Each NoteOff returns to the branch
selected by its NoteOn. A Lua batch can switch the mode with `hilo.mode`. The
fixed plan uses typed event and audio ports; Track FX displays its branches
with level/mute. Closure rests on the
[fixed-route criteria](HILOS.md#pr-07-closing-criteria) and the headless suite.
Free connection editing and creating instances from Lua are pending extensions,
not capabilities of this closure.

**Entry points:** `src/musical/fx/`, `src/musical/track.rs`,
`src/audio/effects/`, `src/ui/fx/`, `src/scripting/`, and engine from PR-04 to PR-06.

**Tasks**

- [x] Represent the fixed route's Events and Audio ports, preserving IDs and
  existing FX chains.
- [x] Compile and validate the fixed Events → Instrument → Audio route for
  child tracks.
- [x] Implement the first event-branching path over child tracks.
- [x] Implement event branching, per-branch processing, and output summing.
  Distinguish an audio branch from a branch containing an instrument.
- [x] Expose the group and its branches in Lua and Track FX, with level/mute
  and per-branch Utility in the built-in template.
- [x] Expose mode in Lua batches and branches in Track FX with track
  level/mute.
- [x] Compile dependencies and buffers outside the callback. Execute the plan
  sequentially and reject incompatible connections or cycles.
- [x] Define structural editing policy: stop Play and release notes before
  removing a branch. One branch does not release another branch's notes.

**Pending extensions outside the fixed route:** PR-09 defines preserving tails
when removing branches; PR-10 must create independent instances from Lua when
loading or duplicating a Thread; PR-12 addresses editable Events/Audio
connections alongside its routing. They require their own state and transition
contracts; the closed PR does not advertise them as implemented.

**Acceptance:** a two-instrument Thread produces an audible layer; editing one
branch's level preserves the other. An invalid route keeps the last valid plan.
Do not advertise multicore execution in this PR.

## PR-08 — Lua Musical Processor and Execution Measurement

**Status (revised scope):** the Lua processor and transposer are prepared and
tested; the worker transforms MIDI snapshots prior to Play. The
[measurement and audit](LUA_LIVE_REPORT.md) do not justify calling `mlua` from
the callback due to its reentrant mutex and potential allocation/GC. Closure of
this PR is limited to that pre-Play path. Live Lua remains pending, and PR-09
must use bounded operations or wait for a proven RT solution.

**Suggested title:** `feat(lua): add musical processing with verifiable budget`

**Intended value:** insert a Lua transposer that processes live notes and
allows measuring Lua's cost inside a real musical path.

**Entry points:** `src/scripting.rs`, `src/scripting/`, common engine,
`src/musical/{scheduler,midi}.rs`, `examples/midi_edit_latency.rs` as a
diagnostic reference.

**Tasks**

- [ ] Define a live profile separate from the editing sandbox: prepared VM per
  instance, fixed-capacity state, and access only to bounded-cost operations.
- [ ] Audit the effective path of `mlua` and Lua: calls, allocations, GC,
  locks, errors, and destruction. Reuse buffers/events; avoid new tables per
  note, I/O, module loading, and unbounded C calls during processing.
- [ ] Provide a generic note processor with no transposer-specific Rust logic.
  The host maintains identities and mapping between original and transformed
  notes; Lua expresses the transformation.
- [ ] Ensure an error or budget overrun leaves no hanging notes: preserve
  releases, deactivate the affected instance, and notify outside the callback.
- [ ] Measure in release mode with 1, 8, and 32 instances, MIDI bursts, and
  64/128/256/512 buffers. Record machine, sample rate, load, p50/p99/p99.9,
  observed max, and missed deadlines, comparing against the same path without
  script. Collect metrics without audio-thread I/O.

**Acceptance:** the transposer receives live notes, returns events with the
same offset, and cleanly releases overlapping notes. The report includes
bounded work/memory and load results; a low average alone does not prove RT
suitability.

**If the profile does not qualify:** deliver as revised scope a Lua processor
applied to clips before playback, with explicit measurements and limitations.
Do not mark live processing as solved. Revise PR-09 to run rules expressible
via bounded kit operations; do not attribute live Lua execution to that
alternative or add another runtime without authorization. Measurements justify
that decision.

## PR-09 — Weave (Tejer) via Round Robin

**Suggested title:** `feat(hilos): distribute notes with Weave mode`

**Progress:** three increments implemented. An optional Lua table defines 1–64
steps for 2–16 branches and is prepared at application startup. Live MIDI and
clips prepared for Play share branch selection without running Lua in the
callback. The **Weave selected tracks** action groups instruments and enables
distribution from the menu or `[+]`, with no external setup. Physical MIDI
input preserves channel and pitch all the way to the server so NoteOff returns
to that keypress's original branch; repeated keypresses of the same pair use
reverse order. [Contract, usage, and limits](TEJER.md). Full
identity/expression contracts, bounded registry, sustain and tails, per-Thread
rules, and complete acceptance remain pending.

**Value:** play a sequence and hear notes alternate across instruments, with
distribution patterns configurable in Lua.

**Entry points:** Threads from PR-07, musical processors from PR-08,
`src/musical/{midi,note_expression}.rs`, `src/ui/fx/`, and Lua packages.

**Tasks**

- [ ] Implement Weave as a kit package, reusing the event processor. By
  default, advance one position per accepted NoteOn; break ties on simultaneous
  events deterministically. Changing rules/sequences requires no Rust changes.
- [ ] Maintain a bounded registry of active notes: identity, channel, pitch,
  and chosen branch. A NoteOff and its expression follow their original target
  even if the turn advances.
- [ ] Define matching for repeated notes without IDs in MIDI 1.0 and remapping
  to the IDs each plugin supports. Do not rely on pitch alone as voice
  identity.
- [ ] Define sustain, CC, and pitch bend: channel controls reach the branches
  that need them; a newly chosen branch receives current state. Stop/panic
  releases all.
- [ ] Preserve tails on branches that stop receiving NoteOn. Define counter
  reset on Play/seek and behavior when removing a branch during a note.

**Acceptance:** with three instruments, six notes traverse A-B-C-A-B-C. Chords,
repeated same-pitch notes, sustain, and out-of-order releases leave no hanging
voices and do not cut off tails. Results do not change when partitioning the
same stream into different block sizes. If PR-08 revised its scope, explain the
contract used here first.

## PR-10 — Presets and Duplication with Independent State

**Suggested title:** `feat(presets): save and restore components and Threads`

**Value:** save a Thread with its instruments, Lua rules, and parameters, load
it back, and duplicate it while preserving its sound without sharing mutable
state.

**Entry points:** `src/project/`, `src/audio/vst3/`, `src/ui/fx/`,
`src/scripting/`, and device-loading controllers.

**Tasks**

- [ ] Define a versioned component/Thread preset: topology, type IDs, Lua
  package versions, parameters, referenced resources, and allowed serializable
  state.
- [ ] Implement VST3 state capture/restoration respecting its lifecycle and
  allowed threads. Never query mutable processor state concurrently.
- [ ] Prepare instances and resources outside audio; assign fresh IDs when
  duplicating and remap internal connections. Do not save voices, streams,
  pointers, or a full VM.
- [ ] Publish only a valid restoration. Preserve recoverable info for missing
  plugins/packages and explain the failure without substituting another sound.
- [ ] Expose save/load/duplicate via operations shared between Lua and UI. Save
  files atomically and load without running scripts outside their contract.

**Acceptance:** saving, removing, and restoring recovers plugin configuration
and state; a copy can be edited without modifying the original. An invalid
preset does not harm the active session. A preset is not presented as full
project save: audio, mixing, and global open require their own later increment.

## PR-11 — Latency Compensation

**Suggested title:** `feat(audio): align tracks and branches via latency compensation`

**Value:** mix a direct path with another containing a latency-inducing plugin
without misaligning them due to that processing delay.

**Entry points:** graph compiler/executor, common processor contract,
`src/audio/vst3/`, `src/audio/effects/`.

**Tasks**

- [ ] Collect declared latencies and compute accumulated delay per path. Insert
  preallocated delay compensators before each summing point.
- [ ] Separate processing latency from tail duration; transport events and
  context coherently along the graph timeline.
- [ ] Prepare latency changes outside audio, including plugin configuration
  changes, bypass, and sample rate changes. Document which changes require
  stopping/re-preparing.
- [ ] Display resulting latency and define the policy for monitored MIDI input;
  do not promise compensating a live event before it arrives.

**Acceptance:** impulses on two tracks and two branches align when compensating
a processor of known delay. Changing its latency updates the plan without
allocating buffers in audio. Include partial blocks, bypass, and sample rate
changes in checks.

## PR-12 — Buses, Sends, and Sidechain

**Suggested title:** `feat(routing): process buses and auxiliary inputs`

**Value:** send two tracks to a bus with shared FX and use a third as sidechain
for a compatible effect.

**Entry points:** `src/musical/track.rs`, routing model, graph compiler,
`src/audio/vst3/{buffers,lifecycle}.rs`, `src/ui/fx/`, Lua track kit.

**Tasks**

- [ ] Turn mixing-enabled groups into real buses, with summing and effects
  executed once per block. Keep visual presentation separate from that DSP
  role.
- [ ] Add pre/post-fader sends with level and destinations by ID/port, exposed
  to the kit.
- [ ] Negotiate and connect plugin auxiliary inputs; validate channel counts
  and capabilities. Keep inactive buses in the format's proper state.
- [ ] Extend execution ordering and PDC to these dependencies. Reject feedback
  in this increment and explain which connection forms the cycle.

**Acceptance:** both tracks pass through the bus FX once. A test processor
responds to its auxiliary input and a compatible real plugin confirms
sidechain; the auxiliary signal is not accidentally summed into the master. A
cyclic route is not published.

## PR-13 — Export the Same Graph

**Suggested title:** `feat(export): render Threads and plugins with the shared engine`

**Value:** export a mix with Weave, instruments, and VST3 effects, including
their tails and latency compensation.

**Prior progress:** offline export of Threads with Hay Piano and Hay Sampler
reuses the musical Play plan and produces master or per-branch stems. This PR
completes graph equivalence and adds VST3 plugins, tails, and PDC.

**Entry points:** `src/audio/export/{mod,sources,render,job}.rs`,
`src/ui/export.rs`, common engine, and state mechanisms from PR-10.

**Tasks**

- [ ] Replace live/offline processing differences with the same graph contract,
  using separate instances and a consistent snapshot. Export does not share
  voices, VMs, or mutable processors with playback.
- [ ] Configure plugin offline mode where applicable; preserve timing, events,
  supported automation, routes, and mix parameters.
- [ ] Define pre-roll, range trims, tails, PDC, and Lua rule reset/seeding. Do
  not skip unsupported devices to produce an apparently valid file.
- [ ] Reuse existing codecs, cancellation, and atomic publication; keep export
  working without opening a physical device.

**Acceptance:** a deterministic session with Threads produces equivalent audio
between captured live render and offline render within a defined tolerance,
independent of block size. Verify state/timing on non-deterministic plugins
without demanding bit-exact equality. Cancellation does not affect playback or
leave an incomplete final export.

## PR-14 — Dependency-Driven Multicore Processing

**Suggested title:** `perf(audio): distribute independent branches across audio workers`

**Value:** a project with several heavy tracks or branches reduces per-block
processing time by using more than one core.

**Entry points:** engine compiler/executor and measurements from PR-08/PR-13.

**Tasks**

- [ ] Generate tasks from real graph dependencies. Run sources before their
  consumers, including buses and sidechains; process each instance once.
- [ ] Prepare a bounded pool of workers, buffers, and coordination outside the
  callback. Respect thread constraints and lifecycle rules of each
  format/plugin.
- [ ] Give exclusive ownership of processors and VMs during each task. Maintain
  a deterministic mix and event order; do not share a global VM across workers.
- [ ] Keep sequential execution for small graphs and as a reference. Measure
  coordination overhead and define overload handling without reusing buffers a
  worker is still writing to.
- [ ] Compare representative and worst-case loads with 1/2/4 workers, recording
  high-percentile times and missed deadlines. Do not assume more workers always
  improves speed.

**Acceptance:** the demo project shows a measured speedup on a multicore
machine while maintaining equivalent audio/events. A purely serial chain gets
no promise of speedup. The callback neither spawns threads nor uses a general
task pool with unknown blocking/allocation behavior.

## PR-15 — CLAP via the Same Contract

**Suggested title:** `feat(clap): host instruments and effects on tracks and Threads`

**Value:** insert a CLAP plugin, use it in Weave, and export it without
creating another track type or another routing system.

**Entry points:** `src/catalog/plugins.rs`, plugin adapters, Lua kit,
state/presets, and common graph. Create the CLAP module alongside its
functional integration.

**Tasks**

- [ ] Review API, maintenance, and license of `clack-host` and required
  extensions; request approval before adding dependencies.
- [ ] Implement discovery, lifecycle, buses, notes, parameters, and host
  context. Keep plugin IDs inside the adapter and instance IDs in Hay.
- [ ] Integrate state, latency, and export with existing operations. Negotiate
  extensions: do not advertise per-note modulation or thread pool without
  implementing them.
- [ ] Connect the editor via the platform-appropriate mechanism and expose
  standard parameters when a plugin has no editor.
- [ ] Use the same Lua package to build a Thread with both VST3 and CLAP;
  document capability differences without leaking SDK types into the musical
  model.

**Acceptance:** a compatible CLAP instrument and effect work in the same
session alongside VST3, restore their state, and export. A missing optional
extension does not prevent using basic capabilities. Multicore processing
respects the CLAP contract.

## Verification and Delivery

Existing commands, from the repository root. Pick targeted ones according to
the change:

```bash
distrobox enter gpui-dev -- cargo test --no-default-features --test scripting --locked
distrobox enter gpui-dev -- cargo test --no-default-features --test musical --locked
distrobox enter gpui-dev -- cargo test --no-default-features --test utility --locked
distrobox enter gpui-dev -- cargo test --no-default-features --test catalog --locked
distrobox enter gpui-dev -- cargo check --all-targets --locked
distrobox enter gpui-dev -- bash scripts/check.sh
```

Tests for code living in `src/audio` may require the binary target; check the
guide and affected modules before choosing filters. Commercial user plugins
must not be required for reproducible automated tests.

Each deliverable must include:

- The concrete problem solved and a reproducible demonstration.
- Which tasks/criteria were completed, commands executed, and actual results.
- Limits affecting usage; measurements whenever the PR claims a performance
  improvement.
- Updated files/contracts and dependencies for the next PR.

This document only plans work. It does not claim that the suite has been run or
that any of the proposed capabilities are implemented.

## Prompt for Assigning a PR to an AI

```text
Work in /var/home/burdier/Projects/daw-gpui.
Read AGENTS.md, docs/EDITING_GUIDE.md, and docs/PLAN_LUA_MULTITRACK_HILOS.md.
Implement only PR-XX from that plan, reusing the current state of the repository.
Check its prerequisites and respect unrelated local changes.
Deliver the usable behavior and acceptance criteria of the PR, not just interfaces.
Lua should express extensible logic; any move to Rust for performance needs a
concrete reason and measurement where applicable.
Do not add dependencies without authorization. Run applicable checks and update
documents describing modified capabilities or boundaries.
Make small commits scoped to your work. When finished, summarize the
demonstration, verification, and limitations. Do not automatically advance to
the next PR or push to a remote.
```

## Library References

- [mlua](https://github.com/mlua-rs/mlua): Rust/Lua integration already in use.
- [Lua 5.4 Reference Manual](https://www.lua.org/manual/5.4/manual.html):
  memory, GC, and Lua API.
- [Ardour Lua Scripting](https://manual.ardour.org/lua-scripting/): reference
  for integrating Lua actions, session, and processors; does not imply our
  current runtime has the same guarantees or capabilities.
- [vst3-rs](https://github.com/coupler-rs/vst3-rs): bindings for the existing
  VST3 host.
- [Clack](https://github.com/prokopyl/clack): candidate for the CLAP adapter.
