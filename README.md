> [!IMPORTANT]
> **CORE PHILOSOPHY OF HAY / ELEVATE — always keep at the top of this README.**
> Hay is built as a **plugin-based** system, starting with Volume.
> **Components** compose **primitives**; **mappings are real connections** that affect
> processing; every executable operation is expressed as a REAPER-style **action**,
> and its results and changes are communicated via **events**.
> This philosophy guides both the pieces already integrated (shared actions, unified MIDI Learn/automation,
> DSP primitives, and Lua components) and the future evolution toward a general plugin registry,
> free LFO sources, and full observable events.

# Jap Studio (Hay / Elevate)

Native, open-source DAW written in **Rust + GPUI**, designed for producing, sound designing,
mixing, and collaborating **without jumping between screens**. Available on **Linux** and **Windows**
(with a cross-platform foundation for **macOS**).

- **Interactive landing page:** [`landing/index.html`](landing/index.html)
- **Translated landing pages (SEO):** `landing/index.html` is the English source (`/`, x-default).
  `python3 scripts/i18n-landing.py build` generates static `/es/`, `/pt/`, `/fr/`, and `/ja/` pages
  with `hreflang`, self-referencing canonical URLs, and a `sitemap.xml` with alternates, from the
  reviewable cache `i18n/landing/<lang>.json`. With `--translate`, new strings are translated using
  Workers AI (run by CI on deploy). Visible JS strings live in `L("…")`. The Worker redirects `/`
  based on `Accept-Language` or the language picker's `jap_lang` cookie; bots always see `/`.
- **Release video:** [`landing/video.html`](landing/video.html) (animated scenes using the landing artwork);
  `python3 scripts/render_video.py` exports it to `dist/video/jap-studio-release.mp4` (headless Chrome + `ffmpeg`)
- **Original vision:** [`SPEC.md`](SPEC.md)
- **How to contribute:** [`CONTRIBUTING.md`](CONTRIBUTING.md) (entry paths by level, per-layer code budgets, and PR workflow)
- **Technical documentation:** [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) · [`docs/EDITING_GUIDE.md`](docs/EDITING_GUIDE.md) · [`docs/PROTOTYPE.md`](docs/PROTOTYPE.md) · [`AGENTS.md`](AGENTS.md)

---

## Installation and Quick Start

### Linux (Single-File Flatpak)

Packaged as a single `.flatpak` file with the release binary, `libsfizz`, **23 SoundFont banks**
included, **P2P** collaboration enabled by default, and the **MCP** server:

```bash
flatpak install --user dist/jap-studio-0.8.0-x86_64.flatpak
flatpak run io.github.burdier.JapStudio
```

To build the Flatpak bundle locally after compiling in release mode:

```bash
cargo build --release --features ui,p2p
bash scripts/build-flatpak-bundle.sh
```

### Windows x64 (Portable Package)

1. Download or build `dist/JapStudio-Windows-x64.zip`.
2. Extract the `JapStudio-Windows-x64` folder and run `jap-studio.exe`.
   Uses native **WASAPI**, built-in **WAV** export, and an **MCP** bridge over local TCP (`127.0.0.1`).

To cross-compile the Windows package from Linux (using `cargo-xwin`):

```bash
bash scripts/build-windows.sh
```

An automated workflow is also available at [`.github/workflows/build-windows.yml`](.github/workflows/build-windows.yml).

### From Source (Development)

On Fedora / `gpui-dev` (with `pipewire-devel`, `clang-devel`, and `alsa-lib-devel` installed):

```bash
# Launch the DAW
bash scripts/run.sh

# Full verification (formatting, headless tests, UI tests, and check)
distrobox enter gpui-dev -- bash scripts/check.sh

# Headless DSP library only (elevate)
distrobox enter gpui-dev -- cargo test --no-default-features --lib --tests --examples
distrobox enter gpui-dev -- cargo run --no-default-features --example volume
```

---

## What Jap Studio Includes Today

### Native Instruments and VST3 Host

- **Hay Synth (Voice Lab):** native Hi-Fi *band-limited* synthesizer (0 aliasing in RT) with
  **Space, Body, and Intention** controls, a **12-slot Mod Matrix**, true legato, anti-click micro-fades,
  a live oscilloscope/transient/ADSR viewer, and a clear signal-flow bar.
  Imports **`.vital` / `.vitalbank`** and **`.fxp` (Serum)** presets and banks with their actual
  wavetables (compactly encoded and persisted in `.loro` and P2P), with a browser organized by source.
- **Hay Piano (SoundFont):** **FluidSynth** engine (with **RustySynth 1.3.8** fallback), multiple
  independent instances per track, stereo LP/HP/BP filter with RealFFT spectrum, and background lazy
  loading. Includes **Upright Piano KW** (CC0, FreePats) and a FreePats bank pack in the Flatpak
  bundle (`HAY_SOUNDFONT` or **Settings → Paths** to add your own `.sf2` files).
- **Hay Sampler (`:sa` / `:sampler`):** powered by **sfizz**, multiple instances per track,
  **Classic / Loop / 1-Shot** modes, LP/HP/BP filter with interactive curve, ADSR, automatic root-note
  detection, and an **MPC Chop** tab (transient or 4/8/16 grid slicing straight to pads with Choke).
- **Drums and 4×4 MPC Pads (`F2`):** native sequencer with a **click-free bit-exact PCM engine**
  (anti-click choke fade and TPT SVF filter), **Steps** view with shading proportional to micro-timing
  offset, per-pattern **Swing** (`0–75%`), quick per-step probability and pitch, Hydrogen-style **Song**
  matrix, `.haykit` kits, and Hydrogen project import (`.h2song` / `drumkit.xml`).
  Its sister view **4×4 MPC Pads** offers banks A–D, 4×4 QWERTY mapping (`ZXCV/ASDF/QWER/1234`),
  MIDI 36–51, **Full Level**, **16 Levels** (velocity/pitch), per-frame **RT Note Repeat**, and **Overdub**.
- **VST3 Host:** loads native VST3 instruments and effects (as well as Windows plugins on Linux via
  **Wine/yabridge**, with Pianoteq and Cathar Restore validated), opens their native editor on X11/XWayland
  or Windows while keeping the DAW's musical keyboard active, compensates latency (**PDC**) across
  parallel branches and tracks, exposes `last_touched` for MIDI Learn/automation, and persists state in `.loro`.
  [VST3 Scope and Limits](docs/VST3.md).

### Arrangement, Audio, MIDI, and Hay Chord

- **True multitrack mixing:** dynamic tracks, collapsible groups with their own FX rack, **Send / Return
  aux buses** (with *Solo Safe*), track **Freeze / Unfreeze** to 32-bit float WAV, and **Mixer** view
  (`F3`) with post-fader meters.
- **In-context audio editing:** drag-and-drop or browser import (WAV/PCM, FLAC, MP3, OGG/Vorbis,
  AAC/M4A via **Symphonia 0.6.1**), **Ableton-style per-clip Warp** (`Off | Re-Pitch | Beats | Complex`
  with automatic BPM estimation and live tempo following), **polyphonic Audio → MIDI**
  (Basic Pitch in the background), **Z rows** for overlapping clips, draggable **crossfades**,
  direct clip-gain dragging on the waveform (`Ctrl+Shift+drag`), fundamental pitch estimation in
  Hz/note/cents under the pointer, and a contextual WAV editor with bell EQ and range processes.
- **Live transport and recording:** **real-time BPM changes without pausing**, **Tap Tempo** (`:tap`),
  **live input monitoring (`MON: Off | IN | AUTO`)** routed through the entire track FX chain
  without RT blocking (`:mon`, `:mon.auto`, `:mon.off`), audio recording, and real-time LUFS metering.
- **Piano Roll and Hay Chord:** mouse/keyboard MIDI editing, per-note **MPE Pitch**, true lanes for
  velocity, CC, pitch bend, pressure, release velocity, probability, and per-note pan, Lua note nudging,
  and docked or detached window modes. Includes **Hay Chord** with per-pad configuration
  (color, voicing, bass, inversion), live audition, and direct capture of played MIDI into a clip.
- **MIDI Hardware and Unified Mapping:** automatic **hot-plug detection** for USB controllers with a live
  note/octave (`C1..C9`) and pitch bend monitor, plus **MIDI Learn** and **Automation** using stable IDs
  for volume, pan, Return sends, native/Lua FX, and VST3 parameters (`:midi.map`, `:learn.vst`, `:auto.vst`).

### Native Effects, Sidechain, Weave, and Lua Scripting

- **Native FX suite (series/parallel tree Track FX):**
  - **Hay Comp:** `Peak`/`RMS` modes, soft knee, interactive curve, GR meter, and **true Sidechain**
    (`Audio From: Off | Drums | Track …`, also routable to the auxiliary bus of VST3 plugins).
  - **Hay Limiter:** ceiling, release, lookahead (`1.5 / 3.0 / 6.0 ms`), and GR meter.
  - **Hay Echo:** `Stereo` / `Ping Pong` / `Mid/Side`, **`Time | Sync`** to BPM, HP/LP filters,
    tape saturation (`Drive`), and modulation (`Wobble`).
  - **Hay Reverb:** 8-channel stereo Hadamard FDN, **`Time | Sync`** mode, damping, and infinite **`Freeze`**.
  - **Hay Filter:** FunDSP SVF filter (LP/HP/BP) with interactive frequency response.
  - **Hay Spectrum:** RealFFT analyzer insertable at any point in the chain (`Spectrum → VST3 → Spectrum`)
    with spectrum, waveform, log/linear spectrogram, and stereo level (`< >`) modes. [Details](docs/VISUAL_MODULATION.md).
  - **Hay Utility** and **Weave EQ:** multiband track splitting into Z rows with independent FX per band.
- **Threads (Hilos) and Weave:** group 2–16 instruments into a Thread with **layered** or **round-robin**
  distribution (`Weave selected tracks`, editable sequence `1,3,2`, or optional Lua script), across live MIDI,
  clips, and export. [Weave Contract](docs/TEJER.md).
- **Off-RT Lua 5.4:** hot-reloadable MIDI tools (`:midi.tools.reload`, `:midi.tool`, `:midi.script`),
  atomic track batches (`:track.script`, `:track.template.two`), Lua v2 audio components
  (`:fx.components.reload`), and pre-Play transforms (`HAY_LUA_PREPLAY_SCRIPT`).
  [Lua MIDI API](docs/LUA.md) · [Track Batches](docs/LUA_TRACK_BATCHES.md) · [Lua DSP Components](docs/LUA_AUDIO_COMPONENTS.md).

### `.loro` Projects, P2P Collaboration, Acoustic Browser, and AI (MCP)

- **`.loro` projects (Loro CRDT):** `Ctrl+O` / `Ctrl+S` / `Ctrl+Shift+S` (`:project.open`, `:project.save`,
  `:project.save_as`, `:project.reveal`). Saves Arrangement, tracks/groups/Threads, audio/MIDI clips,
  Warp, crossfades, Weave EQ, Drums, native and VST3 FX, Hay Piano, Hay Synth (including wavetables),
  Return sends, automation, and MIDI Learn. `:audio.collect` gathers external sources into a self-contained folder.
- **Live P2P collaboration (enabled by default):** **File → Share session** generates a
  `hay-live:...` token to connect another window directly over **Loro CRDT + Iroh QUIC** with no central server.
  Automatically transfers content-addressed WAV/sample audio assets and wavetables, resolves SoundFonts
  portably, provides host *ForceSync*, and gracefully bypasses missing VST3 plugins. [P2P Details](docs/LORO_SESSION.md).
- **Library Browser with acoustic analyzer (`e`):** virtualized tree with search (`Ctrl+F`),
  instant preview (`Auto` / `→`), and an **offline DSP acoustic analyzer** (0% RT impact) measuring
  transient punch, attack, decay, spectral brightness, 4-band energy (**Sub / Low / Mid / High**),
  and fundamental pitch.
- **Native MCP server (`--mcp`):** exposes **22 JSON-RPC tools** over stdio (connected to the running DAW
  via Unix socket on Linux or local TCP on Windows) so AI agents (Gemini CLI, Claude, etc.) can browse
  your libraries, analyze samples acoustically, build kits/patterns/MIDI, tweak FX parameters, and
  export audio live:
  ```bash
  # Linux (Flatpak)
  flatpak run io.github.burdier.JapStudio --mcp
  # Windows
  jap-studio.exe --mcp
  ```
- **Pro Export (EBU R128):** background offline rendering to WAV/MP3 and aligned stems (`:export`),
  with `LUFS-I`, `dBTP`, and `LRA` metering, 2-pass loudness normalization (`-lufs -14|off`), and
  4× True Peak limiting (`-tp -1|off`). [Export Guide](docs/EXPORT.md).

### Interface, Audio, Paths, and Keyboard

- **Cross-platform audio:** **PipeWire** (sharing the interface with Linux) and **ALSA** on Linux;
  **WASAPI** on Windows; **CoreAudio** on macOS. Configurable via **Settings → Audio** or with
  `:list device` and `:use device [input|output] <number|name|default>`.
- **Centralized paths:** **Settings → Paths** manages folders for **VST3**, **VST2**,
  **CLAP**, **SoundFonts**, **Synth Presets (`.vital`/`.fxp`)**, **Samples**, and **Drum Kits (`.haykit`)**
  in `<config>/hay-daw/paths.profile`.
- **Adaptable workspace:** 4 built-in themes (**Cyberpunk Studio**, **Daylight Studio**,
  **Notebook Light**, and **Notebook Dark**, inspired by [`landing/index.html`](landing/index.html)),
  adjustable selection contrast, direct tab navigation (`F1` Arrangement, `F2` Drums,
  `F3` Mixer), panel maximize (`f` in Normal mode or `F11`), command palette (`:` / `Ctrl+P`),
  universal picker (`[+]` / `A` / `:add`), and **optional Vim navigation** (`:vim.toggle`).
- **Bundled SoundFont credits:** *Upright Piano KW* is an upright Kawai recorded in January 2017
  by Gonzalo and Roberto ([FreePats](http://freepats.zenvoid.org/Piano/acoustic-grand-piano.html#UprightKW)),
  with the collaboration of Inma Martínez de Miguel, released under the **CC0** license.

---

## Elevate Principles and Architecture

1. **Plugins from the ground up.** A plugin contributes capabilities to the DAW: primitives, components,
   parameters, and actions. Built-in plugins must use the same contract as extensions.
2. **Compose instead of duplicating.** Components connect primitive instances with stable identities
   and addressable parameters.
3. **Primitives and parameters are distinct.** A primitive processes signal or control; parameters
   govern that operation, and knobs/faders are merely their visual representation.
4. **Real mapping.** A mapping connects source and target with range, depth, and effective value in DSP,
   regardless of whether the UI is open.
5. **Actions as the operational language.** Keyboard, mouse, the `:` bar, Lua scripts, and the MCP server
   all route through the same controllers and actions.
6. **Events as the observational language.** Operations emit observable changes and errors;
   continuous DSP/control signals run in audio blocks without turning into per-sample UI events.
7. **Clean boundaries.** `src/musical/` does not import GPUI or CPAL; `src/audio/` does not import GPUI;
   `src/instruments/` owns runtime execution state without importing GPUI; `src/catalog.rs` and `src/paths.rs`
   are headless; the RT callback never performs I/O or costly allocations (`rtrb` + `Publication`).

### Conceptual Diagram — Target Architecture

```text
Keyboard / mouse / : commands / Lua scripts / MCP (AI)
                         │ invoke
                         ▼
                   ACTION SYSTEM
      Play · Move clip · Change parameter · Map
                         │ executes
                         ▼
                      HAY HOST
             Plugin registry & instances
               │                       │
               ▼                       ▼
         Volume Plugin         Component (e.g. jeyeq / FX)
         └─ Volume Primitive   ├─ Filter Primitive
            └─ gain            │  ├─ frequency
                               │  └─ res ◄──────────────┐
                               └─ Volume Primitive      │
                                  └─ gain               │
                                                        │
         LFO Plugin → LFO Primitive → REAL MAPPING ─────┘
                                     range / depth

    Audio: input → [filter → Volume] → output
    Control: LFO output → mapping → filter res parameter

    Executed actions / changes / errors
                         │ emit events
                         ▼
                UI / observers / debugger
```

### Code Map and Status Against the Philosophy

| Piece | Primary Location | Current Status |
| --- | --- | --- |
| Headless musical core | [`src/musical/`](src/musical/) | Time, tracks, groups, Threads, Weave, clips, MPE, automation, LFO, MIDI Learn, Drums, chords |
| DSP primitives (FunDSP) | [`src/primitives/`](src/primitives/) | 15 native primitives (`Volume`, `Filter`, `MultibandFilter`, `Compressor`, `Limiter`, `Echo`, `Reverb`, `Saturator`, `OTT`, `Transient`, `UtilityPro`, `Shaper`, `Disperser`, `Mod`, `Erosion`); `[f32; 2]` blocks with zero RT allocations |
| Headless devices | [`src/devices/`](src/devices/) | `Utility`, `Filter`, `Sampler`, `Spectrum`, `Synth` (Voice Lab + `.vital`/`.fxp`), `AudioComponent` |
| Audio and mixing engine | [`src/audio/`](src/audio/) | Multitrack mixing, PDC, Sidechain, Send/Return, Warp, VST3, SoundFont, sfizz, PCM Drums, EBU R128 Export |
| Project and P2P | [`src/project/`](src/project/), [`src/collaboration/`](src/collaboration/) | Loro CRDT schema, global Undo/Redo with time-travel, `audio.collect`, live P2P collaboration via Iroh + asset transfer |
| Lua scripting and MCP | [`src/scripting/`](src/scripting/), [`src/mcp.rs`](src/mcp.rs) | MIDI tools, track batches, v2 DSP components, Weave, and 22-tool MCP server |
| GPUI interface | [`src/ui/`](src/ui/) | Arrangement, Piano Roll, Hay Chord, Drums/MPC, Mixer, horizontal FX rack, Acoustic Browser, 4 Studio/Notebook themes |
| Next steps | [`docs/PROTOTYPE.md`](docs/PROTOTYPE.md) | Unified general plugin registry (VST2/CLAP) and observable events/debugger |

---

## Contributing

Want to contribute a Lua script, theme, translation, UI improvement, or DSP primitive? Start with [`CONTRIBUTING.md`](CONTRIBUTING.md): it covers the fastest layers to jump into and **the code size budget and rigor required for each module** (from declarative Lua scripts ≤ 80 lines to strict RT engine modules).

```bash
# Instant check (< 1 s): architectural boundaries, per-layer budgets, and locale parity
bash scripts/repo-health.sh --changed
```

### Quick Tour of the Headless Engine (`elevate`)

| File | What it explains |
| --- | --- |
| [`src/primitives.rs`](src/primitives.rs) | `Primitive` contract and parameter metadata |
| [`src/primitives/amplitude.rs`](src/primitives/amplitude.rs) | `Volume` implementation using FunDSP with click-free smoothing |
| [`src/component.rs`](src/component.rs) | Composing instances with stable `NodeId` and `ControlEvent` |
| [`examples/volume.rs`](examples/volume.rs) | Offline serial processing demo (`0.800 → 0.400 → 0.200`) |
| [`tests/elevate.rs`](tests/elevate.rs) | Tests for the DSP contract, blocks, smoothing, bypass, and errors |
