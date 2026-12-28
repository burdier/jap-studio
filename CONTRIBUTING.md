# Contributing Guide for Jap Studio (Hay / Elevate)

Thank you for your interest in contributing! Jap Studio is a native, open-source DAW written in **Rust + GPUI**, designed so producing, sound designing, mixing, and collaborating happen in one place without friction.

This guide explains **how the project is organized**, **where to start based on your background**, **how much code and complexity is allowed in each layer** (a Lua script is very different from the real-time audio engine), and **how to submit changes that are easy to review**.

---

## 1. Philosophy in 60 Seconds

Before writing code, keep the 5 pillars from [`README.md`](README.md) in mind:

1. **Plugins from the ground up:** even `Volume` is a primitive using the exact same contract as an extension.
2. **Compose, don't duplicate:** **components** assemble **primitives** with stable IDs and addressable parameters.
3. **Real mappings:** MIDI Learn, automation, and LFOs drive the actual DSP even when the UI is closed.
4. **Shared actions:** keyboard, mouse, the `:` command bar, Lua scripts, and the MCP server all call the **same controller**. Never bury business logic inside an `on_click`.
5. **Clean boundaries:** the musical domain is headless, the audio engine knows nothing about GPUI, and the RT callback never allocates memory or performs I/O.

---

## 2. Where to Start (Paths by Entry Level)

You don't need to master DSP or GPUI to make a valuable contribution:

| Level | What you can contribute | Where it lives | Compiles GPUI? |
| --- | --- | --- | --- |
| **1 · Quick entry** | Lua MIDI tools, `Hay Acent` presets, track templates, v2 FX component descriptors | [`assets/scripts/`](assets/scripts/) | No (live reload) |
| **1 · Visuals & locales** | New `.profile` themes, translation improvements (ES/EN/PT/FR/JA/ZH), docs, and manual | [`assets/themes/`](assets/themes/), [`assets/locales/`](assets/locales/), [`docs/`](docs/) | No (checked in < 1 s) |
| **2 · Domain & tools** | Headless musical logic, chords, scales, `.loro` persistence, Lua host, catalog, browser | [`src/musical/`](src/musical/), [`src/project/`](src/project/), [`src/scripting/`](src/scripting/), [`src/explorer/`](src/explorer/) | No (`--no-default-features`, compiles in seconds) |
| **3 · GPUI interface** | Reusable components (`knob`, `button`, `tree`, `curve_overlay`), views, shortcuts, UX | [`src/ui/components/`](src/ui/components/), [`src/ui/views/`](src/ui/views/), [`src/ui/`](src/ui/) | Yes (`daw-gpui`) |
| **4 · DSP & RT engine** | DSP primitives (`[f32; 2]`), instruments, multitrack mixing, PDC, VST3, offline export | [`src/primitives/`](src/primitives/), [`src/devices/`](src/devices/), [`src/audio/`](src/audio/), [`src/instruments/`](src/instruments/) | Headless only in `elevate`, or full with `daw-gpui` |

To quickly find which file owns an existing feature, see the **task → file** map in [`docs/EDITING_GUIDE.md`](docs/EDITING_GUIDE.md).

---

## 3. Code Budget per Layer (How Much Belongs in Each Module)

**Not every layer is measured by the same yardstick.** A declarative Lua script should be tiny and readable at a glance; a GPUI view can naturally be longer because of its layout tree; and the RT audio engine demands short, strictly bounded modules because every extra line increases the risk of clicks, glitches, or real-time stalls.

> **Important note on tests:** budgets are measured **on production lines only**. Everything under `#[cfg(test)]`, in `*tests.rs` files, or in [`tests/`](tests/) **does not count against the limit**. Writing thorough tests is never penalized.

| Layer & paths | Ideal (prod) | Split threshold | Why this budget | Key layer rules |
| --- | :---: | :---: | --- | --- |
| **Declarative Lua scripts** (`assets/scripts/{components,midi,tracks,hilos}/`) | `≤ 80` LOC | `150` LOC | One script = one musical intent or declarative graph. Real examples: [`filter.lua`](assets/scripts/components/audio/filter.lua) (27 LOC), [`accent.lua`](assets/scripts/tools/midi/accent.lua) (20 LOC). | No DSP in Lua, no external I/O, always sandboxed off-RT. |
| **Interactive Lua tools** (`assets/scripts/tools/`) | `≤ 200` LOC | `320` LOC | Accept form parameters and transform richer MIDI selections (e.g., `chord_utility.lua`). | If it exceeds ~300 LOC or needs heavy performance, extract the core to headless Rust. |
| **Themes and locales** (`assets/themes/`, `assets/locales/`) | `20–80` LOC (themes) | 100% parity (locales) | `.profile` themes define targeted tokens; locale JSON files must share identical structure. | Exact same keys across `es`, `en`, `pt`, `fr`, `ja`, and `zh`. |
| **Lua host, Browser, Catalog & Actions** (`src/scripting/`, `src/explorer/`, `src/catalog/`, `src/actions/`) | `≤ 250` LOC | `350` LOC | Validated glue between contracts: must stay brief, predictable, and easy to audit. | 100% headless (0 GPUI, 0 CPAL), bounded limits, errors via `Result`. |
| **Musical domain, `.loro` Project & P2P** (`src/musical/`, `src/project/`, `src/collaboration/`) | `≤ 350` LOC | `450` LOC | Hold the DAW's core invariants (stable IDs, tick/frame time, CRDT). | 0 GPUI, 0 CPAL, 0 `ui/` or `audio/`. Transactional edits and `.loro` backward compatibility. |
| **DSP Primitives & Devices** (`src/primitives/`, `src/devices/`) | `≤ 400` LOC | `550` LOC | Contain signal math, smoothing, and response curves. When growing (e.g., a synth), split into submodules (`osc`, `filter`, `mod`, `import`). | `[f32; 2]` blocks, **0 RT allocations**, anti-denormals, covered in [`tests/engine_qa.rs`](tests/engine_qa.rs). |
| **RT Audio Engine & Instruments** (`src/audio/`, `src/instruments/`) | `≤ 300` LOC | `450` LOC | **The strictest layer in the repo.** Each module must fit in one mental screen to verify RT safety. | **0 GPUI, 0 `malloc`, 0 locks, 0 I/O, and 0 `panic!` in the RT callback.** Resources prepared on worker threads and published via `rtrb` + `Publication`. |
| **UI Controllers & Components** (`src/ui/*.rs`, `src/ui/components/`) | `≤ 400` LOC | `550` LOC | Orchestrate actions between interface, project, and engine without mixing in massive layouts. | Same operation for keyboard, mouse, `:`, Lua, and MCP. Never use GPUI timers to sequence notes. |
| **Declarative GPUI Views** (`src/ui/views/`) | `≤ 500` LOC | `700` LOC | GPUI's declarative tree is naturally more verbose than DSP code. | If it exceeds ~700 LOC or mixes state + rendering, split into `<panel>/{header,body,controls}.rs`. |

### What About Large Legacy Files? ("Boy Scout Rule")

Several historical prototype files currently exceed these limits (for example `src/ui/views/synth.rs`, `src/audio/synth.rs`, `src/ui/views/lua_component.rs`, `src/ui/views/fx_rack.rs`, or `src/ui/history.rs`). **You don't have to refactor them all at once to contribute:**

- **New files:** must start within their layer's budget.
- **Legacy files:** if you need to edit one, **don't let it grow**. Extract the new subview, helper, or subcontroller into a clean sibling module and leave the original file the same size or smaller than you found it.

### Check the Budget in Under 1 Second

```bash
# 1) Full repo health (boundaries + per-layer table + i18n parity)
bash scripts/repo-health.sh

# 2) Only the files touched in your branch/PR
bash scripts/repo-health.sh --changed

# 3) Top legacy files prioritized for splitting per layer
bash scripts/repo-health.sh --top

# 4) Strict boundary and i18n verification (also runs inside scripts/check.sh)
bash scripts/repo-health.sh --boundaries
```

---

## 4. Non-Negotiable Architectural Boundaries

These boundaries are automatically enforced by [`scripts/repo-health.sh`](scripts/repo-health.sh) and [`scripts/check.sh`](scripts/check.sh):

- `src/musical/`, `src/primitives/`, `src/devices/` → **never** import `gpui`, `cpal`, `rustysynth`, `crate::ui`, or `crate::audio`.
- `src/audio/` and `src/instruments/` → **never** import `gpui` or `crate::ui`.
- `src/catalog/`, `src/explorer/`, and `src/scripting/` → **never** import `gpui`, `cpal`, or `crate::ui`.
- `src/main.rs` → bootstrap only; the application lives in `src/ui/`.
- **New dependencies (`Cargo.toml`):** open a discussion/issue before adding a crate; we review API fit, compatible license, compile weight, and RT safety.

---

## 5. Setting Up the Environment and Verifying Changes

### Quick Requirements

- **Linux (Fedora / `gpui-dev` distrobox recommended):** `pipewire-devel`, `clang-devel`, `alsa-lib-devel`, and Rust stable (`edition = "2024"`).
- **Ubuntu / Debian:** dependencies listed in [`.github/workflows/release.yml`](.github/workflows/release.yml) (`libpipewire-0.3-dev`, `libasound2-dev`, `libxkbcommon-dev`, `libxcb1-dev`, `libwayland-dev`, `libvulkan-dev`, `libfontconfig1-dev`, `clang`, `cmake`).
- **Windows:** Rust stable MSVC; or cross-compilation from Linux with `bash scripts/build-windows.sh`.

### Verification Commands (Fastest to Most Complete)

Pick your layer's command first to iterate in seconds, and run `scripts/check.sh` before opening your PR:

```bash
# 0) Instant (< 1 s): boundaries, budgets for your changes, and locale parity
bash scripts/repo-health.sh --changed

# 1) Fast (headless elevate library only: musical, primitives, devices, scripting, project)
#    Does not compile GPUI! Ideal when you aren't touching src/ui/
distrobox enter gpui-dev -- cargo test --no-default-features --lib --tests --examples --locked

# 2) DSP and RT QA suite (0-alloc, anti-denormals, 44.1–192 kHz, null tests)
distrobox enter gpui-dev -- cargo test --no-default-features --test engine_qa --locked

# 3) Lua scripting and packages only
distrobox enter gpui-dev -- cargo test --no-default-features --test lua_packages --test lua_tools --test scripting --test hay_acent --locked

# 4) Focused tests for a single UI module (e.g., history, i18n, toolbar, project)
distrobox enter gpui-dev -- cargo test --bin daw-gpui ui::history --locked

# 5) Mandatory full verification before opening a PR
distrobox enter gpui-dev -- bash -c 'cargo fmt --all && bash scripts/check.sh'
```

*(If you work directly on your Linux or Windows host without `gpui-dev`, omit the `distrobox enter gpui-dev --` prefix.)*

To run the app during development:

```bash
bash scripts/run.sh
```

---

## 6. How to Make a Great Pull Request

1. **One PR, one clear goal:** favor understandable, reviewable changes (ideally 50–400 logical lines per change; if a change is larger, split it into atomic commits, e.g., *1. headless contract*, *2. RT engine*, *3. UI view*).
2. **Preserve existing contracts:** stable track/clip/note/FX IDs, deterministic event ordering, and backward-compatible loading of `.loro` projects saved by older versions.
3. **Update docs when a boundary or capability changes:** add or update your row in [`docs/EDITING_GUIDE.md`](docs/EDITING_GUIDE.md) and, if applicable, [`docs/PROTOTYPE.md`](docs/PROTOTYPE.md).
4. **Meaningful tests:** test contracts, edge cases, and real regressions; avoid tests that simply mirror the implementation line by line.
5. **Language and tone:** documentation, comments, and visible code messages are in English (with UI translations in `assets/locales/`). Always critique the code, never the person; explain the *why* behind every suggestion.

### Suggested Commit Format

Short, imperative commits with an optional scope:

- `fx: toggle series/parallel mode directly on the container`
- `undo: unify global Ctrl+Z with settle timer and DSP sync`
- `lua: add chord inversion tool in tools/midi`
- `docs: add contributing guide and per-layer budgets`

---

## 7. Key Reading

- [`README.md`](README.md) — Core philosophy and current capabilities.
- [`docs/EDITING_GUIDE.md`](docs/EDITING_GUIDE.md) — Quick **task → file** map.
- [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) — System boundaries and contracts.
- [`docs/LUA.md`](docs/LUA.md) · [`docs/LUA_AUDIO_COMPONENTS.md`](docs/LUA_AUDIO_COMPONENTS.md) · [`docs/LUA_TRACK_BATCHES.md`](docs/LUA_TRACK_BATCHES.md) — Full Lua scripting contracts.
- [`AGENTS.md`](AGENTS.md) — Operational rules shared by humans and coding agents.
