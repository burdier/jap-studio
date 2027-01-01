# Jap Studio — Full Feature Tour

**Settings → Updates.** Jap checks for a stable release containing your platform's package. Choose **Later** for a reminder on next launch or disable startup checks. **Check now** works independently. On supported portable Windows x64 and Linux x86_64 installations, choose **Download update**, save your work, stop playback and recording and choose **Install and restart**. Other installations show **View downloads**. See the [portable installation and recovery notes](PROTOTYPE.md#prototype-status-and-next-increment).

Detailed catalog of everything Jap Studio includes today, plus the Elevate architecture reference.
For the project intent and quick start, see the [README](../README.md); for the visual experience,
visit [jap.sevenpitch.dev](https://jap.sevenpitch.dev).

## Landing page & release media

- **Interactive landing page:** [`landing/index.html`](../landing/index.html), deployed at
  [jap.sevenpitch.dev](https://jap.sevenpitch.dev).
- **Translated landing pages (SEO):** `landing/index.html` is the English source (`/`, x-default).
  `python3 scripts/i18n-landing.py build` generates static `/es/`, `/pt/`, `/fr/`, and `/ja/` pages
  with `hreflang`, self-referencing canonical URLs, and a `sitemap.xml` with alternates, from the
  reviewable cache `i18n/landing/<lang>.json`. With `--translate`, new strings are translated using
  Workers AI (run by CI on deploy). Visible JS strings live in `L("…")`. The Worker redirects `/`
  based on `Accept-Language` or the language picker's `jap_lang` cookie; bots always see `/`.
- **Release video:** [`landing/video.html`](../landing/video.html) (animated scenes using the landing artwork);
  `python3 scripts/render_video.py` exports it to `dist/video/jap-studio-release.mp4` (headless Chrome + `ffmpeg`).

## What's new in 0.16

- **Windows portable updates.** Upgrade from 0.15 or earlier by extracting the Windows x64 ZIP into a new folder. Launch that copy and repin the shortcut. From 0.16 onward, use **Settings → Updates → Check now**. Save your session before restarting. If the folder contains extra files or cannot be replaced safely, use the download link.
- **[Hay Choir](HAY_CHOIR.md).** Type `:choir` and hold a chord. Move between vowels, adjust vocal tract propagation and change the cast to hear individual singers.
- **Hay Guitar.** Type `:guitar` and choose steel or nylon. Drag across the strings to strum, move the capo or play a MIDI clip. The model includes pick contact and body resonance.
- **Lab 440.** Two-pole filters, revised factory sounds and velocity response, plus changes to oscillator aliasing, unison and effects sends.
- **[Audio settings](#audio-settings-under-load).** Check the actual output block size silently and open the hardware or system sound panel.
- **[Score](SCORE_EDITOR.md#read-a-live-take).** Detect a written pulse and group performed chords on one staff while keeping the original MIDI timing.

## What's new in 0.15

- **Choppin.** Start with **Piano air** in an empty arrangement. Wait for **Choppin · ready**, then play from your controller or a MIDI clip through Hay Filter and Hay Reverb. Grand has a new response across the keyboard. The Original preset remains available. Try sustain (CC64), sostenuto (CC66) and una corda (CC67).
- **[Hay Chop](SAMPLER.md#play-a-loop-with-hay-chop).** Use **1-Shot → Trigger** for a hit that rings after release. A new trigger cuts the previous hit. Choose Gate to end it when you lift your finger.
- **Harmony.** [108 progressions](LUA.md#harmonic-journeys) can write editable MIDI into the current clip or run as a virtual effect. Lab 440 adds a searchable bank with filters and favorites.
- **FX Rack.** Use the page numbers or arrows below a long chain to move between groups of devices. Folding or expanding an effect updates the page boundaries.
- **Mixing.** Try Lab Drive's Warm circuit, inspect Hay Comp's four-second gain history and match loudness with Auto LUFS. [Hay effect revisions](HAY_FX_V3.md) explain how older projects keep their sound.
- **Monitoring.** Jap can mute a faulty output and wait for manual rearming. Turn down your monitors and identify the fault before rearming. This safeguard cannot control the volume on an interface.
- **Language.** Choose Simplified Chinese (简体中文) in Settings → Appearance.

## Start a session

1. Drag a MIDI file into an empty Arrangement. **Choppin** opens on Grand. Try Felt, Vocal, Pop or Cinema and drag the microphone pair toward Close or Far. **Original** recalls the earlier piano. A saved project keeps its instrument. For a SoundFont, add **Hay Piano** instead.
2. Press **Insert** or run `:add`. Type a name and check the destination in the footer. Use ↑/↓ to pick, Tab or Shift+Tab for categories, Ctrl+D for favorites and Ctrl+I for details. Enter loads the result. Ctrl+U clears search. Esc dismisses an open drawer before closing the launcher.
3. Add **Lab 440** with `:lab440`. Play Medianoche, try a patch from the factory list and open Circuit to edit the components. In Cables compare filters in series and in parallel. Check the output level each time. **Bank** looks for locally installed patches. The [standalone plugins](https://github.com/burdier/sevenpitch-lab440) are optional.
4. Add a loop with [Hay Chop](SAMPLER.md#play-a-loop-with-hay-chop). To borrow only its feel, open [Groove Pool](PIANO_ROLL_ACTIONS.md#timing-and-accompaniment) on the target MIDI clip. For notation, open [Score](SCORE_EDITOR.md) and compare the performance with [Flujo 14](FLUJO14.md).
5. Select time in Arrangement and choose **Loop** to rehearse or **Repeat** to repeat the project region with a count and optional rate ramp. Use [Takes](LORO_SESSION.md#keep-a-take-and-change-one-phrase) to assemble the recording. One click selects an audio clip. Double-click opens its editor.
6. Add a processor in FX Rack. Compare the passage at [matched loudness](EXPORT.md#match-a-processor-before-export), save the project with its audio, then export.

### Audio settings under load

Open **Settings → Audio → Sample rate & latency**. Select **Buffer size** or **Auto**. Try 128 samples for playing or 512 for mixing. At 48 kHz those are 2.67 ms and 10.67 ms per output block. Input, converters, effects and Bluetooth can add delay. Use **Check buffer** while stopped to send silence and read the output block without saving. Choose **Apply & save** to keep the setting. During playback, the title bar on wide windows and the Audio panel show the latest block delivered to Jap. A shared driver can choose a different size.

**Hardware Setup** opens the system sound panel on Linux or Audio MIDI Setup on macOS. On Windows, Jap looks for known SSL, Focusrite and RME control panel shortcuts in the shared Start menu, then falls back to Windows Sound. Jap uses WASAPI on Windows. ASIO settings in a vendor panel may have no effect on WASAPI. Refresh devices and check the buffer again after changes.

In **Settings → Audio**, refresh devices and use **Switch available** to choose another output. Stop playback and recording before applying the change. On PipeWire, the Loopback input captures the system default output. Keep other applications quiet during capture.

On Linux, Jap asks RealtimeKit to prioritize the live audio thread and mix workers. A denial leaves ordinary scheduling in place. The mix can finish unclaimed work without waiting for a sleeping worker. Offline rendering keeps its normal priority.

Hover over **CPU**. **XR** counts callbacks whose own work exceeded one buffer period. **IO** counts xruns the audio backend reported to Jap. These counts may overlap or miss a late start. Click the meter to reset them, loop the same section and compare. Red peak indicators concern signal level. For interruptions under load, try a larger buffer and check the audio service as well.

## What Jap Studio Includes Today

### Native Instruments and VST3 Host

- **[Hay Choir](HAY_CHOIR.md)** (`:choir` or `:coro`) turns MIDI into singing vowels. Play chords in Poly or connect a melody in Solo. Drag between seven vowels and blend in mouth and nose propagation with **Vocal tract**.
- **Hay Synth (Voice Lab):** native Hi-Fi *band-limited* synthesizer with
  **Space, Body, and Intention** controls, a **12-slot Mod Matrix**, true legato, anti-click micro-fades,
  a live oscilloscope/transient/ADSR viewer, and a clear signal-flow bar.
  Imports **`.vital` / `.vitalbank`** and **`.fxp` (Serum)** presets and banks with their actual
  wavetables (compactly encoded and persisted in `.loro` and P2P), with a browser organized by source.
- **Hay Piano (SoundFont):** **FluidSynth** engine (with **RustySynth 1.3.8** fallback), multiple
  independent instances per track, stereo LP/HP/BP filter with RealFFT spectrum, and background lazy
  loading. Includes **Upright Piano KW** (CC0, FreePats) in the standard release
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
  [VST3 Scope and Limits](VST3.md).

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

### Score Editor and LilyPond (v0.11.0)

- **Score, Both and Print preview:** editable staff notation with automatic piano clef and meter interpretation, configurable system width and saved clip settings.
- **Written expression:** durations, ties, slurs, dynamics, ornaments and piano markings can be edited independently of the MIDI performance.
- **Import .ly:** self-contained UTF-8 LilyPond scores become editable, aligned clips on independent Hay Piano tracks, grouping piano hands. Import is one undoable operation.
- **PDF and .ly export:** LilyPond engraving uses an external executable. See the [score editor guide](SCORE_EDITOR.md) for setup, supported syntax and Flatpak considerations.
- **Live note movement:** snapped pitch and timing changes are heard during playback in Piano Roll and Stepper.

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
    with spectrum, waveform, log/linear spectrogram, and stereo level (`< >`) modes. [Details](VISUAL_MODULATION.md).
  - **Hay Utility** and **Weave EQ:** multiband track splitting into Z rows with independent FX per band.
- **Threads (Hilos) and Weave:** group 2–16 instruments into a Thread with **layered** or **round-robin**
  distribution (`Weave selected tracks`, editable sequence `1,3,2`, or optional Lua script), across live MIDI,
  clips, and export. [Weave Contract](TEJER.md).
- **Off-RT Lua 5.4:** hot-reloadable MIDI tools (`:midi.tools.reload`, `:midi.tool`, `:midi.script`),
  atomic track batches (`:track.script`, `:track.template.two`), Lua v2 audio components
  (`:fx.components.reload`), and pre-Play transforms (`HAY_LUA_PREPLAY_SCRIPT`).
  [Lua MIDI API](LUA.md) · [Track Batches](LUA_TRACK_BATCHES.md) · [Lua DSP Components](LUA_AUDIO_COMPONENTS.md).

### `.loro` Projects, P2P Collaboration, Acoustic Browser, and AI (MCP)

- **`.loro` projects (Loro CRDT):** `Ctrl+O` / `Ctrl+S` / `Ctrl+Shift+S` (`:project.open`, `:project.save`,
  `:project.save_as`, `:project.reveal`). Saves Arrangement, tracks/groups/Threads, audio/MIDI clips,
  Warp, crossfades, Weave EQ, Drums, native and VST3 FX, Hay Piano, Hay Synth (including wavetables),
  Return sends, automation, and MIDI Learn. `:audio.collect` gathers external sources into a self-contained folder.
- **Live P2P collaboration (enabled by default):** **File → Share session** generates a
  `hay-live:...` token to connect another window directly over **Loro CRDT + Iroh QUIC** with no central server.
  Automatically transfers content-addressed WAV/sample audio assets and wavetables, resolves SoundFonts
  portably, provides host *ForceSync*, and gracefully bypasses missing VST3 plugins. [P2P Details](LORO_SESSION.md).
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
  4× True Peak limiting (`-tp -1|off`). [Export Guide](EXPORT.md).

### Interface, Audio, Paths, and Keyboard

- **Cross-platform audio:** **PipeWire** (sharing the interface with Linux) and **ALSA** on Linux;
  **WASAPI** on Windows; **CoreAudio** on macOS. Configurable via **Settings → Audio** or with
  `:list device` and `:use device [input|output] <number|name|default>`.
- **Centralized paths:** **Settings → Paths** manages folders for **VST3**, **VST2**,
  **CLAP**, **SoundFonts**, **Synth Presets (`.vital`/`.fxp`)**, **Samples**, and **Drum Kits (`.haykit`)**
  in `<config>/hay-daw/paths.profile`.
- **Adaptable workspace:** 4 built-in themes (**Cyberpunk Studio**, **Daylight Studio**,
  **Notebook Light**, and **Notebook Dark**, inspired by [`landing/index.html`](../landing/index.html)),
  adjustable selection contrast, direct tab navigation (`F1` Arrangement, `F2` Drums,
  `F3` Mixer), panel maximize (`f` in Normal mode or `F11`), command palette (`:` / `Ctrl+P`),
  quick insert (`Insert` / `:add`), and **optional Vim navigation** (`:vim.toggle`).

### Bundled SoundFont Credits

*Upright Piano KW* is an upright Kawai recorded in January 2017
by Gonzalo and Roberto ([FreePats](http://freepats.zenvoid.org/Piano/acoustic-grand-piano.html#UprightKW)),
with the collaboration of Inma Martínez de Miguel, released under the **CC0** license.

## Elevate Principles and Architecture

### How a component works today

[Hay Double Volume](../assets/scripts/components/audio/double_volume.lua) has one Gain control and two gain stages. Set Gain to 0.5× and each stage halves the signal. Once the smoothing settles, a sample entering at 0.8 leaves at 0.2.

```text
                   Gain 0.5×
                   ↙       ↘
Input 0.8 → Volume 0.4 → Volume 0.2 → Output
```

Each stage is an instance of a **primitive**, a reusable processor that works on audio blocks. The **component** describes the connections. A **mapping** tells the control which parameters it changes. [Lua declares the graph](LUA.md) and [Rust runs it](../src/devices/audio_component.rs) in the [FX rack](../src/audio/effects/component.rs).

Hosted VST3 plug-ins and instruments have their own processing paths. The editor also shares actions between controls and shortcuts where they perform the same operation. A single registry for every kind of plug-in and an event stream for every edit are still design goals.

### Code Map and Status Against the Philosophy

| Piece | Primary Location | Current Status |
| --- | --- | --- |
| Headless musical core | [`src/musical/`](../src/musical/) | Time, tracks, groups, Threads, Weave, clips, MPE, automation, LFO, MIDI Learn, Drums, chords |
| Native DSP primitives | [`src/primitives/`](../src/primitives/) | 15 native primitives (`Volume`, `Filter`, `MultibandFilter`, `Compressor`, `Limiter`, `Echo`, `Reverb`, `Saturator`, `OTT`, `Transient`, `UtilityPro`, `Shaper`, `Disperser`, `Mod`, `Erosion`); `[f32; 2]` stereo blocks |
| Headless devices | [`src/devices/`](../src/devices/) | `Utility`, `Filter`, `Sampler`, `Spectrum`, `Synth` (Voice Lab + `.vital`/`.fxp`), `AudioComponent` |
| Audio and mixing engine | [`src/audio/`](../src/audio/) | Multitrack mixing, PDC, Sidechain, Send/Return, Warp, VST3, SoundFont, sfizz, PCM Drums, EBU R128 Export |
| Project and P2P | [`src/project/`](../src/project/), [`src/collaboration/`](../src/collaboration/) | Loro CRDT schema, global Undo/Redo with time-travel, `audio.collect`, live P2P collaboration via Iroh + asset transfer |
| Lua scripting and MCP | [`src/scripting/`](../src/scripting/), [`src/mcp.rs`](../src/mcp.rs) | MIDI tools, track batches, v2 DSP components, Weave, and 22-tool MCP server |
| GPUI interface | [`src/ui/`](../src/ui/) | Arrangement, Piano Roll, Hay Chord, Drums/MPC, Mixer, horizontal FX rack, Acoustic Browser, 4 Studio/Notebook themes |
| Next steps | [`docs/PROTOTYPE.md`](PROTOTYPE.md) | Unified general plugin registry (VST2/CLAP) and observable events/debugger |

## Quick Tour of the Headless Engine (`elevate`)

| File | What it explains |
| --- | --- |
| [`src/primitives.rs`](../src/primitives.rs) | `Primitive` contract and parameter metadata |
| [`src/primitives/amplitude.rs`](../src/primitives/amplitude.rs) | `Volume` implementation using FunDSP with click-free smoothing |
| [`src/component.rs`](../src/component.rs) | Composing instances with stable `NodeId` and `ControlEvent` |
| [`examples/volume.rs`](../examples/volume.rs) | Offline serial processing demo (`0.800 → 0.400 → 0.200`) |
| [`tests/elevate.rs`](../tests/elevate.rs) | Tests for the DSP contract, blocks, smoothing, bypass, and errors |
