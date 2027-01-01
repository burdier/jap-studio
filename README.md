<div align="center">

<img src="landing/logo.svg" width="76" alt="">

# Jap Studio

**An open-source DAW for composing, recording and mixing.**

Write a LilyPond score, play it with Choppin, record several takes and mix the best phrases in one session.

[**New in 0.16**](docs/FEATURES.md#whats-new-in-016) · [Taller en español](https://jap.sevenpitch.dev/es/docs/#studio-workshop)

[**Download**](https://jap.sevenpitch.dev/#descargar)　·　[Website](https://jap.sevenpitch.dev)　·　[Manual](https://jap.sevenpitch.dev/manual-jap-studio.pdf)　·　[Español](https://jap.sevenpitch.dev/es/)

[![LilyPond grand staff above the same piano phrase in the MIDI editor](landing/screenshots/score-editor.png)](docs/SCORE_EDITOR.md)

</div>

## From a score to a session

Drag [this trio](examples/trio.ly) into Arrangement. You'll get separate tracks for flute, violin and piano. Open **Both** in the Piano Roll to see the score and the performance together. Change a written duration or add a tie while keeping the original MIDI timing.

| [![Flujo 14 velocity curves in the Piano Roll](landing/screenshots/flujo-14.png)](docs/FLUJO14.md) | [![Input and output meters for individual effects in the FX Rack](landing/screenshots/fx-levels.png)](https://jap.sevenpitch.dev/docs/#fx-levels) |
| --- | --- |
| **[Shape the performance](docs/FLUJO14.md)** · Blend Flujo 14’s suggested velocities with your own playing. | **[Check the mix](https://jap.sevenpitch.dev/docs/#fx-levels)** · Compare levels before and after each effect to find where a signal clips. |

## Get Jap Studio

[Windows x64](https://dl.sevenpitch.dev/latest/JapStudio-Windows-x64.zip)　·　[macOS Apple Silicon](https://dl.sevenpitch.dev/latest/JapStudio-macOS-AppleSilicon.zip)　·　[Linux Flatpak](https://dl.sevenpitch.dev/latest/jap-studio-x86_64.flatpak)　·　[Linux portable](https://dl.sevenpitch.dev/latest/JapStudio-Linux-x86_64.tar.xz)

**Windows upgrade from 0.15 or earlier.** Download the ZIP once, extract the whole folder to a new writable location and launch the new `jap-studio.exe`. Update any pinned shortcut. Keep projects outside the application folder. Future portable updates are available in **Settings → Updates**.

Each link follows the newest stable package for that platform. [Release notes and checksums](https://github.com/burdier/jap-studio/releases)

Import works without LilyPond. To display and print scores, install [LilyPond 2.26](https://lilypond.org/download.html). On Linux, use the portable build if Flatpak can't reach your installation. [Setup guide](https://jap.sevenpitch.dev/docs/#getting-started) · [Supported notation](docs/SCORE_EDITOR.md)

<details>
<summary>Build and contribute</summary>

Jap Studio uses Rust and GPUI. You can build effects by connecting reusable audio processors in Lua. [Hay Double Volume](assets/scripts/components/audio/double_volume.lua) links two gain stages to one knob. [Architecture](docs/ARCHITECTURE.md) · [Contributing](CONTRIBUTING.md)

On Fedora, install `pipewire-devel`, `clang-devel` and `alsa-lib-devel` in your Rust development environment, then run `bash scripts/run.sh`.

</details>

[Feature guide](docs/FEATURES.md) · [Hay Choir](docs/HAY_CHOIR.md) · [Lua](docs/LUA.md) · [Collaboration](docs/LORO_SESSION.md) · [GPL-3.0](LICENSE) · [Credits](docs/FEATURES.md#bundled-soundfont-credits)
