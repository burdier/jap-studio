# Audio Export

## Match a processor before export

Play three seconds of a representative passage in **FX Rack → Levels**. LUFS-S compares short-term loudness in LU. Switch to RMS for a faster reading in dB. Green is within ±0.5, amber extends through ±1.5, red means a larger loss and purple a larger increase. Silence may leave the comparison blank.

Click the device’s **Δ** to apply a fixed output trim once. Shift-click to clear. Compare bypass, check the loudest section and watch the peak indicator. The trim follows the effect on the main stereo path and leaves auxiliary and sidechain outputs alone. Recent peaks constrain boosts, but a later passage can still clip. This adjustment is independent of export loudness targets.

For **Separate stems + MIDI** from a mixed recording, see [Hay Chop](SAMPLER.md#recover-a-drum-part). Export stems renders tracks already present in the project.

Exports the **Arrangement** in the background using libsndfile, LAME, and libsoxr.
The command and the "Export Audio" catalog action share the same controller.
Open **File → Export Audio…** and choose **Full Mix** or **Individual Tracks**.
You can select multiple formats, type the file name, and choose the output folder.
**More Options** groups track selection, range, and sampling settings.
When finished, **Show in Folder** opens the first generated file.
The action is also available from the **+** button in the toolbar.
**Hay → Settings → Export** lets you edit and save default settings.
The "Configure Export" action (`:export.settings`) opens that category directly.
Changes stay as a draft until you click **Save Defaults**; they are validated and
persisted in `EXPORT_DEFAULTS` in `~/.jaybu.profile`. **Ctrl+S** also saves.
Name and folder accept spaces; clicking selects the field, Ctrl+A selects its contents,
Ctrl+V pastes, Tab cycles through fields, and Enter finishes editing.
Subsequent changes to clips, levels, mute/solo, piano parameters, and Utility do not
alter a snapshot that is already exporting. Playback can continue.

On Linux, summing parallel branches uses the sample latency reported by each VST3
after restoring its preset. Automatic duration includes rack pass-through latency
and the tail declared by its effects. An explicit range ends at the requested
position plus `-tail` seconds.

```text
:export -n 93.[mp3,wave] -master
:export -n 93.[wav,flac] -individuals
:export -n "My Mix.[wav,mp3]" -sr 44100 -bits 24 -bitrate 192 -out "~/Music/Exports"
:export -n Piano.aiff -individuals -tracks 2 -sr 96000 -bits 32f
:export -n Loop.wav -start 8 -length 16 -tail 2 -mono -master-fx off
:export -n Preview.mp3 -vbr 2
:export.cancel
```

## Null Test on Linux

With the release build installed, run `python3 scripts/null-test.py --keep`.
The script generates a kick and a bass on two tracks, exports the master as 32-bit
float WAV, and captures Play on a private PipeWire monitor.
It aligns both signals by sample, subtracts both channels, and measures the peak
and RMS of the residual. The default peak threshold is −100 dBFS. A residual above
the threshold exits with code 1, and a test setup failure exits with code 2.
`--keep` preserves the capture, export, and `residuo.wav` in the reported folder.
`--bin` lets you choose a different executable. Requires Python 3, Xwayland, xdotool,
xmodmap, bubblewrap, PipeWire, WirePlumber, and FFmpeg. Run the script from a Linux
graphical session on Wayland.

## Options

| Option | Values / behavior |
|---|---|
| `-n` | Name and format (`93.wav`) or list (`93.[mp3,wave]`). `wave` is an alias for `wav`; `aif` for `aiff`. Not tempo. |
| `-master` | A single mix of the included tracks; default. |
| `-individuals` | One file per MIDI/audio track with clips and per programmed kit piece. Same start and duration for all. |
| `-tracks 1,3` | Restricts both modes to those tracks, 1-indexed. |
| `-out "path"` | Output folder. Defaults to `exports/` under the working directory; supports `~/` from the UI. |
| `-sr 48000` | Target sample rate in integer Hz; default 48000. PCM: 8000–384000, depending on codec/synth. MP3: 8000, 11025, 12000, 16000, 22050, 24000, 32000, 44100, or 48000. |
| `-bits 24` | Integer PCM `16`, `24`, `32`, or float `32f`; default 24. FLAC: 16/24. Does not affect MP3. |
| `-bitrate 320` | MP3 CBR, kbps; default 320. Available bitrates depend on the MPEG sample rate. |
| `-vbr 2` | MP3 VBR, quality 0 (best) to 9; alternative to `-bitrate`. |
| `-mono` / `-stereo` | Mono `(L+R)/2` or stereo; default stereo. |
| `-start 0` | Start in beats from zero, not bars. Default 0. |
| `-length 16` | Duration in beats. Defaults to the end of the last clip on included tracks. |
| `-tail 2` | Extra seconds for instrument tails. Default 0. When the range ends, notes/sustain are released and no new clips/notes trigger. |
| `-master-fx on` / `off` | Include/exclude Utility. Default: included for master, excluded for individuals. |

Without arguments, `:export` uses the defaults saved in Settings. Before customizing them,
it writes `exports/export.wav`: stereo master at 48 kHz / 24-bit. Explicit arguments
override only their own options; `-tracks all`, `-length all`, and `-master-fx auto`
restore all tracks, end of last clip, and mode-dependent Utility respectively.
`:export.help` prints a summary. Names preserve case and accept quotes.
In Command mode, `Ctrl+V` pastes text from the clipboard.
Unknown options, incompatible combinations, and existing files produce an error;
values are not silently substituted and existing targets are never overwritten.
To re-export, pick a different name or folder.

Individual files: `93-01-Name.wav`, `93-02-Name.wav`, etc. The index prevents collisions
between tracks with the same name. All formats for a given output receive the same render.
Float WAV/AIFF preserve values above ±1; integer PCM and MP3 clip on conversion.
The status bar reports how many samples exceeded 0 dBFS. There is no automatic
normalization or limiting, and no dithering yet.

## What Is Rendered

- All retained audio and MIDI clips in the Arrangement, including positions, silences,
  trims, overlaps, clip gain/mute, and track level/mute/solo/pan.
- Audio is resampled with **libsoxr VHQ**, compensating for delay via its offline API.
- Play and Export use the same per-track Hay Piano or Hay Sampler voice and the same block-based mixing.
- Drums Latex preserves layers, choke, and kit mixing. Piece stems are tapped post-fader and post-pan on the bus.
- MIDI clips in a **Thread** use the same per-branch routing as Play (Layers or Weave),
  with one offline Hay Piano or Hay Sampler instance per branch. Each branch sums into the
  Thread bus. Selecting a single branch exports only the notes assigned to it across the full sequence.
- The master runs through each group's FX and fader. Individual child stems are tapped
  pre-group. To also include a file with the processed group bus, select its track number
  with `-tracks` in an `-individuals` export.
- A range starting after zero is pre-rolled by rendering earlier audio without writing it,
  preserving sustained notes and effect state.
- Utility is built from its captured state and applied after the mix.

From Drums Latex, the active source is exported (Pattern, Song, or Arrangement). A repeating
pattern is printed across the requested range; with only the kit active, one cycle is rendered
and the final one-shot is allowed to decay. In Arrangement, the project's drum clips are included.
`-tracks` filters Arrangement clips by track; to include a standalone pattern or song,
use all tracks. For audio clips, internal looping and pitch transposition remain pending.
Returns, automation, loop rendering, normalization, LUFS, and dithering are planned for
future increments.
VST3 instruments and effects on audio and MIDI tracks use private copies of the open
instances, prepared at the export sample rate. When Export is triggered, each editor
captures the processor and controller state. Both master and stems traverse the chains
with Play's order, bypass state, and parallel branches. Any error while retrieving state
or during processing cancels the batch. Lua audio components remain pending.

MP3 writes the LAME delay/padding tag; exact alignment depends on the reader honoring it.
Use PCM/FLAC for sample-accurate stem exchange.

## Native Dependencies and Verification

Loaded dynamically, following the FluidSynth pattern. No external executable or new
Cargo dependencies are required. Linux runtime:

- `libsndfile.so.1`: libsndfile 1.2.2, LGPL-2.1-or-later, WAV/AIFF/FLAC.
- `libmp3lame.so.0`: LAME 3.100, LGPL, MP3 CBR/VBR.
- `libsoxr.so.0`: SoX Resampler 0.1.3, LGPL-2.1-or-later, VHQ resampling.

On Fedora (`gpui-dev`): `sudo dnf install libsndfile lame-libs soxr`.
Only the requested backend is loaded; a missing library returns a descriptive error.
Adapters check writes and close operations. Files are staged next to the destination
and published after the batch completes without overwriting; errors or cancellation
clean up temporary files. Non-overwriting publication uses hard links on the same filesystem.

```bash
distrobox enter gpui-dev -- cargo test --no-default-features --test export --locked
distrobox enter gpui-dev -- cargo test --bin daw-gpui audio::export --locked
```

The native tests require those three libraries and the bundled SoundFont, but no window
or audio device. They cover mixing, trims, range/tail, stems, MIDI, sample rate changes,
integer/float PCM, MP3 CBR/VBR, Symphonia decoding, and cleanup on errors/cancellation.

WAV files tuned from the sample editor use the same prepared stereo PCM for preview,
Arrangement, and export. Semitone and cent adjustments preserve the source frame count.
