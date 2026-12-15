# Hay / Elevate — Editing Instructions

## Read First

- `CONTRIBUTING.md`: per-layer code budgets (Lua, domain, RT engine, UI), PR workflow, and rules shared with human contributors.
- `docs/EDITING_GUIDE.md`: task → file map and verification commands.
- `docs/UI_KIT.md`: canonical UI Kit primitives, `DeviceWidth` tiers, and Ableton-compact device layout rules.
- `docs/ARCHITECTURE.md`: current boundaries and contracts.
- `docs/PROTOTYPE.md`: what works and the next increment.
- `README.md`: philosophy of components, primitives, actions, and events.

## Project Rules

1. Communicate clearly in English by default, or match the user's language. Progress in comprehensible increments.
2. Ask before adding dependencies; check API, license, and fit.
3. Keep `main.rs` as bootstrap only. `mod.rs` declares modules, facades, and shared state.
4. Keep operations with the same responsibility together. Split a file when the separation
   clarifies what each part does and how they communicate.
5. `src/musical/` does not import GPUI, CPAL, RustySynth, or types from `ui/` or `audio/`.
6. `src/audio/` does not import GPUI. Decode and prepare resources outside the callback.
7. `src/instruments/` does not import GPUI. It owns runtime execution state (notes, mouse,
   player); views must not import `audio::piano` or `rustysynth`.
8. `src/catalog.rs` is headless: it does not import GPUI or CPAL. It indexes metadata and commands;
   it does not instantiate plugins. Instrument → track assignment lives in `src/musical/track.rs`
   and is coordinated by `ui/palette.rs`.
9. Views call controllers; keyboard and mouse share the same operation.
10. Do not create empty modules, premature plugin systems, or a second transport.
11. Do not confuse the clickable piano with a piano roll, the mock mixer with real mixing,
    or synthesized audition percussion with an implemented sample-based sampler.
    The `[+]` picker is also not yet a plugin host.
12. Do not use GPUI timers to schedule notes. Audio advances by frames.
13. Do not perform I/O, costly allocations/deallocations, or unbounded work in the RT engine.
    `audio/drums/`, `audio/piano/`, `audio/recorder.rs`, and `audio/playback/pool.rs`
    reuse buffers and communicate lock-free via `rtrb` and `Publication`.
14. Compile and publish drum edits outside the callback. A new note plan preserves
    the clock and currently sounding voices.
15. Update the file map and status docs whenever a boundary or capability changes.

## Refactoring

Simplify code while preserving its behavior, performance, and musical determinism.
[PufferLib Refactoring Guide](https://github.com/PufferAI/PufferLib/blob/5.0/SKILL_ISSUES.md)

1. Start from the function's normal entry point and inspect its callers. Identify the
   contracts that must be preserved, such as event ordering, clip and note IDs,
   and opening projects saved with older versions.
2. Inline a single-use helper when the operation reads more clearly at the call site.
   Keep functions that delineate a musical operation or a boundary between the
   interface, the project, and the engine.
3. Reduce nesting with early returns and explicit states. If you change a shared
   function, inspect all of its callers in the same change.
4. Validate files, plugins, and devices at their boundaries. Return recoverable errors
   with `Result` so the UI can explain them. Reserve assertions for internal invariants
   outside the audio callback.
5. Reuse existing actions and components. Prepare resources and plans outside the
   callback, preserve block limits, and publish state when ready.
6. Leave naming and formatting for the final pass. Run `rustfmt` and pick a check
   that covers the specific risk of the change.

## Parallel Deliveries

For each delivery, record the goal, dependencies, intended commit, files owned by
the agent, and closing verification. Start from a common base and assign one person
to integrate shared files. Concentrate joint verification at integration time.

## Verification

Run lightweight checks such as `bash scripts/repo-health.sh --changed` locally.
Use GitHub Actions for compilation and the full test suite. Do not run Cargo builds,
Cargo tests, or `scripts/check.sh` on the user's PC unless explicitly requested.
For a Linux build, open the PR with the `preview-binary` label. Download
`linux-preview-binary` from **Check** for the exact PR commit and verify its digest.
When installing it, keep the previous build and update the shared `.local/bin/hay-daw`
target used by both existing desktop launchers. Keep the GPU wrapper and icons intact.
Do not copy a separate executable to the desktop or substitute an older build silently.
The temporary MVP test suite is enabled; do not add tests that merely repeat the implementation.

This directory is a Git repository. Make small commits and check `git status` before
broad changes. For large changes, work on a branch and open a PR following `CONTRIBUTING.md`.
