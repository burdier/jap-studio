> [!IMPORTANT]
> **CORE PHILOSOPHY OF HAY / ELEVATE — always keep at the top of this README.**
> Hay is built as a **plugin-based** system, starting with Volume.
> **Components** compose **primitives**; **mappings are real connections** that affect
> processing; every executable operation is expressed as a REAPER-style **action**,
> and its results and changes are communicated via **events**.
> This philosophy guides both the pieces already integrated (shared actions, unified MIDI Learn/automation,
> DSP primitives, and Lua components) and the future evolution toward a general plugin registry,
> free LFO sources, and full observable events.

<div align="center">
  <img src="landing/logo.svg" alt="Jap Studio" width="140">

  # Jap Studio (Hay / Elevate)

  **A native, open-source DAW in Rust + GPUI.**
  Produce, sound-design, mix and collaborate — without jumping between screens.

  [🌐 **Website & interactive landing**](https://jap.sevenpitch.dev) · [Vision](SPEC.md) · [Full feature tour](docs/FEATURES.md) · [Contribute](CONTRIBUTING.md)

  [![Website](https://img.shields.io/badge/website-jap.sevenpitch.dev-7c3aed)](https://jap.sevenpitch.dev)
  [![License: GPL-3.0](https://img.shields.io/badge/license-GPL--3.0-blue)](LICENSE)
  ![Rust + GPUI](https://img.shields.io/badge/Rust-GPUI-orange?logo=rust)
  ![Platforms](https://img.shields.io/badge/platforms-Linux%20%7C%20Windows%20%7C%20macOS-success)

  <img src="landing/screenshots/overview-canvas.png" alt="Jap Studio — Arrangement" width="900">
</div>

---

## What is Jap Studio?

Jap Studio is a digital audio workstation built from scratch in **Rust** with Zed's **GPUI** toolkit.
The intent is simple: **one fast, native window where the whole musical workflow lives** — recording,
editing, synthesis, mixing, export and even live collaboration — instead of a patchwork of screens,
dialogs and external tools.

Under the hood it follows the **Hay / Elevate** philosophy (top of this page): everything is a plugin
composed from DSP primitives, every operation is a REAPER-style *action*, and mappings are real
connections that affect the sound — not UI decorations. The same actions answer to the keyboard,
the `:` command bar, Lua scripts and AI agents via MCP.

Jap Studio v0.11.0 is available on **Linux** (PipeWire/ALSA), **Windows** (WASAPI) and **macOS Apple Silicon** (CoreAudio).

## Highlights

- 🎹 **Native instruments + VST3 host** — Hay Synth (band-limited, imports `.vital`/`.fxp`), Hay Piano (SoundFont), Hay Sampler (sfizz + MPC Chop), Drums & 4×4 MPC pads; VST3 with PDC and Wine/yabridge on Linux.
- ✂️ **In-context editing** — Ableton-style per-clip Warp, polyphonic Audio→MIDI, Z rows, draggable crossfades, piano roll with MPE, and Hay Chord.
- 🎼 **Score editor and LilyPond import** — interactive notation, written-only durations and expressions, piano grand staff detection, multi-part .ly import, PDF and LilyPond source export. [Score editor guide](docs/SCORE_EDITOR.md).
- 🎚️ **Native FX suite** — Comp (true sidechain), Limiter, Echo, FDN Reverb, Filter, Spectrum, Weave EQ multiband; series/parallel racks, Send/Return buses, track freeze.
- 🤝 **Live P2P collaboration** — share a `hay-live:` token and jam in the same project: Loro CRDT + Iroh QUIC, no central server, audio assets transfer automatically.
- 🧠 **AI-ready (MCP)** — 22 JSON-RPC tools let agents (Gemini CLI, Claude, …) browse your library, analyze samples acoustically, build patterns and export audio.
- 📜 **Lua 5.4 scripting** — hot-reloadable MIDI tools, atomic track batches and off-RT DSP components.
- 📤 **Pro export** — EBU R128 loudness (LUFS-I / dBTP / LRA), aligned stems, 2-pass normalization, true-peak limiting.
- 🎨 **Adaptable workspace** — 4 themes, command palette (`:`), universal picker, optional Vim navigation.

## Install

**Linux — single-file Flatpak** (includes 23 SoundFont banks, P2P and MCP):

```bash
flatpak install --user jap-studio-x86_64.flatpak
flatpak run dev.sevenpitch.jap
```

**Windows x64 — portable:** extract `JapStudio-Windows-x64.zip` and run `jap-studio.exe`
(native WASAPI, WAV export, MCP bridge over local TCP).

**macOS Apple Silicon:** extract `JapStudio-macOS-AppleSilicon.zip` and move `JapStudio.app` to Applications. The bundle is ad-hoc signed. If Gatekeeper blocks the verified download, the [online installation guide](https://jap.sevenpitch.dev/docs/#getting-started) describes the launch procedure.

[Download v0.11.0](https://github.com/burdier/jap-studio/releases/tag/v0.11.0) · [User manual (PDF)](https://jap.sevenpitch.dev/manual-jap-studio.pdf) · [Score editor guide](docs/SCORE_EDITOR.md).

**From source** (Fedora / `gpui-dev` with `pipewire-devel`, `clang-devel`, `alsa-lib-devel`):

```bash
bash scripts/run.sh                                    # launch the DAW
distrobox enter gpui-dev -- bash scripts/check.sh      # full verification
```

Build the Flatpak bundle with `bash scripts/build-flatpak-bundle.sh` (after `cargo build --release --features ui,p2p`),
or cross-compile Windows with `bash scripts/build-windows.sh`
([CI workflow](.github/workflows/release.yml)).

## Go deeper

The README is the front door — everything else lives one click away:

| Want to… | Go to |
| --- | --- |
| **See the intent, screenshots and release video** | 🌐 [jap.sevenpitch.dev](https://jap.sevenpitch.dev) — interactive landing, also in [ES](https://jap.sevenpitch.dev/es/) · [PT](https://jap.sevenpitch.dev/pt/) · [FR](https://jap.sevenpitch.dev/fr/) · [JA](https://jap.sevenpitch.dev/ja/) |
| Read every feature in detail | [docs/FEATURES.md](docs/FEATURES.md) |
| Understand the original vision | [SPEC.md](SPEC.md) |
| Architecture, layers and boundaries | [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) · [AGENTS.md](AGENTS.md) |
| Arrangement & clip editing guide | [docs/EDITING_GUIDE.md](docs/EDITING_GUIDE.md) |
| Roadmap / next steps | [docs/PROTOTYPE.md](docs/PROTOTYPE.md) |
| Lua scripting (MIDI, batches, DSP) | [docs/LUA.md](docs/LUA.md) · [LUA_TRACK_BATCHES.md](docs/LUA_TRACK_BATCHES.md) · [LUA_AUDIO_COMPONENTS.md](docs/LUA_AUDIO_COMPONENTS.md) |
| P2P sessions & `.loro` projects | [docs/LORO_SESSION.md](docs/LORO_SESSION.md) |
| VST3 scope and limits | [docs/VST3.md](docs/VST3.md) |
| Weave / Threads contract | [docs/TEJER.md](docs/TEJER.md) |
| Export & loudness | [docs/EXPORT.md](docs/EXPORT.md) |
| **Contribute** (entry paths by level, code budgets, PR workflow) | [CONTRIBUTING.md](CONTRIBUTING.md) |

## Contributing

Lua scripts, themes, translations, UI improvements or DSP primitives are all welcome.
Start with [`CONTRIBUTING.md`](CONTRIBUTING.md) — it defines the fastest layers to jump into and
the code-size budget and rigor required per module. Before opening a PR:

```bash
# Instant check (< 1 s): architectural boundaries, per-layer budgets, locale parity
bash scripts/repo-health.sh --changed
```

## License

[GPL-3.0](LICENSE). Bundled SoundFont credits and third-party notices: see [docs/FEATURES.md](docs/FEATURES.md#bundled-soundfont-credits).
