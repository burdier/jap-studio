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

  **A native, open-source DAW with an interactive LilyPond score editor.**

  Compose in traditional notation or MIDI, orchestrate with virtual instruments, and produce, mix and collaborate in one workspace.

  [🌐 **Website & interactive landing**](https://jap.sevenpitch.dev) · [Vision](SPEC.md) · [LilyPond guide](docs/SCORE_EDITOR.md) · [Full feature tour](docs/FEATURES.md) · [Contribute](CONTRIBUTING.md)

  [![Website](https://img.shields.io/badge/website-jap.sevenpitch.dev-7c3aed)](https://jap.sevenpitch.dev)
  [![License: GPL-3.0](https://img.shields.io/badge/license-GPL--3.0-blue)](LICENSE)
  ![Rust + GPUI](https://img.shields.io/badge/Rust-GPUI-orange?logo=rust)
  [![LilyPond](https://img.shields.io/badge/notation-LilyPond-287d4d)](https://lilypond.org/)
  ![Platforms](https://img.shields.io/badge/platforms-Linux%20%7C%20Windows%20%7C%20macOS-success)

  <img src="landing/screenshots/score-editor.png" alt="Jap Studio Both view showing a LilyPond piano grand staff with linked bass notes above the editable MIDI piano roll" width="900">
  <br>
  <sub>Both view · LilyPond grand staff and the linked MIDI performance.</sub>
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

Jap Studio v0.13.0 is available on **Linux** (PipeWire/ALSA), **Windows** (WASAPI) and **macOS Apple Silicon** (CoreAudio).

## New in v0.13.0

- [Flujo 14](https://jap.sevenpitch.dev/docs/#flujo-14) proposes note velocities from pitch, timing and meter. Blend the result with your MIDI, try another take or recall the Classic controls. [How to read the shaded range](docs/FLUJO14.md).
- [FX Rack levels](https://jap.sevenpitch.dev/docs/#fx-levels) show where a signal crosses 0 dBFS. Compare input and output peaks, insert a −6 dB trim before the chain and check the master true peak.
- Windows and macOS use native window controls.

[Manual in English](https://jap.sevenpitch.dev/manual-jap-studio.pdf) · [Manual en español](https://jap.sevenpitch.dev/manual-jap-studio-es.pdf) · [Tutoriales y ejercicios](https://jap.sevenpitch.dev/es/docs/tutoriales/)

## LilyPond meets the DAW

**For composers, arrangers, engravers and the LilyPond community.** Jap Studio v0.13.0 brings
LilyPond engraving into an interactive music production workspace. Open a score, hear your
arrangement, change its instrumentation, refine the written notation, and export the music
from the same project.

### Musical notation inside the Piano Roll

- **LilyPond engraving in the editor** — switch between Score, Both and Print preview. Work with one, two or four bars per system and follow the score during playback.
- **Automatic piano notation** — detect the grand staff, key and written rhythm from MIDI. Refine the clefs, hand split, key signature, meter and Legato per clip.
- **Interactive score editing** — insert, move and delete notes directly on the staff. Edit written note values, ties, slurs, dynamics, articulations, ornaments, fingerings, arpeggios and pedal markings.
- **Preserve the MIDI performance** — adjust written durations and expression separately from sounding note timing and velocity. Store written interpretation and marks in the `.loro` project, with undo and redo.
- **Engraved PDF and editable source** — inspect the full clip in Print preview, export the PDF or `.ly` file, or copy the generated LilyPond source to continue engraving externally.

### Bring your existing LilyPond music into production

Use **File → Import LilyPond (.ly)** (or drag a self-contained score into the arrangement).
Jap Studio reads musical structure directly from the notation, including relative pitches,
chords, simultaneous voices, ties, slurs, tuplets, transposition, lyrics, pickups and grace notes.

Each staff becomes an editable clip on its own Hay Piano track. PianoStaff and GrandStaff
keep the two hands together. All parts align at the cursor. An empty project adopts the score's
tempo and time signature. The whole import is one undoable operation.

1. **Import a score** from your LilyPond collection or your own composition.
2. **Audition and orchestrate** the parts as editable MIDI, using native instruments or compatible VST3 instruments.
3. **Refine notation and performance** in the Score and Piano Roll views, keeping timing and written interpretation independently editable.
4. **Produce and share** the arrangement with audio effects, mixing, stem export, PDF and LilyPond source.

[Try the three-part LilyPond example](https://github.com/burdier/jap-studio/blob/v0.13.0/examples/trio.ly)
(flute, violin and piano) or use the command palette:

```text
lilypond.import "/path/to/score.ly"
```

Install [LilyPond 2.26](https://lilypond.org/download.html) for engraving, and set `JAP_LILYPOND`
to the external executable if needed. The importer supports self-contained UTF-8 notation.
External includes and executable Scheme are unsupported, and the regenerated page layout can
differ from the source. The Linux Flatpak does not bundle the engraving executable. If needed,
use the portable Linux tarball with a host installation of LilyPond.

[**Download Jap Studio v0.13.0 for Linux, Windows or macOS Apple Silicon**](https://github.com/burdier/jap-studio/releases/tag/v0.13.0)
· [Score editor guide](docs/SCORE_EDITOR.md)
· [User manual (PDF)](https://jap.sevenpitch.dev/manual-jap-studio.pdf)

## Highlights

- 🎹 **Native instruments + VST3 host** — Hay Synth (band-limited, imports `.vital`/`.fxp`), Hay Piano (SoundFont), Hay Sampler (sfizz + MPC Chop), Drums & 4×4 MPC pads; VST3 with PDC and Wine/yabridge on Linux.
- ✂️ **In-context editing** — Ableton-style per-clip Warp, polyphonic Audio→MIDI, Z rows, draggable crossfades, piano roll with MPE, and Hay Chord.
- 🎼 **LilyPond score editor and import** — interactive notation linked to the MIDI performance, multi-part scores, PDF and source export.
- 🎚️ **Native FX suite** — Comp (true sidechain), Limiter, Echo, FDN Reverb, Filter, Spectrum, Weave EQ multiband; series/parallel racks, Send/Return buses, track freeze.
- 🤝 **Live P2P collaboration** — share a `hay-live:` token and jam in the same project: Loro CRDT + Iroh QUIC, no central server, audio assets transfer automatically.
- 🧠 **AI-ready (MCP)** — 22 JSON-RPC tools let agents (Gemini CLI, Claude, …) browse your library, analyze samples acoustically, build patterns and export audio.
- 📜 **Lua 5.4 scripting** — hot-reloadable MIDI tools, atomic track batches and off-RT DSP components.
- 📤 **Pro export** — EBU R128 loudness (LUFS-I / dBTP / LRA), aligned stems, 2-pass normalization, true-peak limiting.
- 🎨 **Adaptable workspace** — 4 themes, command palette (`:`), universal picker, optional Vim navigation.

<div align="center">
  <img src="landing/screenshots/overview-canvas.png" alt="Jap Studio — Arrangement" width="900">
</div>

## Install

**Linux — single-file Flatpak** (includes 23 SoundFont banks, P2P and MCP):

```bash
flatpak install --user jap-studio-x86_64.flatpak
flatpak run dev.sevenpitch.jap
```

**Windows x64 — portable:** extract `JapStudio-Windows-x64.zip` and run `jap-studio.exe`
(native WASAPI, WAV export, MCP bridge over local TCP).

**macOS Apple Silicon:** extract `JapStudio-macOS-AppleSilicon.zip` and move `JapStudio.app` to Applications. The bundle is ad-hoc signed. If Gatekeeper blocks the verified download, the [online installation guide](https://jap.sevenpitch.dev/docs/#getting-started) describes the launch procedure.

[Download v0.13.0](https://github.com/burdier/jap-studio/releases/tag/v0.13.0) · [User manual (PDF)](https://jap.sevenpitch.dev/manual-jap-studio.pdf) · [Score editor guide](docs/SCORE_EDITOR.md).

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
