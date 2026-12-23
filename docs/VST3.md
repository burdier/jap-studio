# VST3 Host: Instruments and Effects

## Route a plugin

Press Insert or type `:add`, search by name and check the destination track. In FX Rack, open Cables and route the main left and right channels through the effect to Output. A disconnected output goes silent. Connect a key signal to the sidechain only if the plugin exposes a suitable input. The additional buses and channel names depend on the plugin. Check the device meters and compare [matched levels](EXPORT.md#match-a-processor-before-export).

## Open the editor

Launch Hay from the desktop shortcut or `bash scripts/run.sh`. On a MIDI track, open
`[+]` → Instruments, search for **Pianoteq**, and press Enter. Loading runs in the
background; the track is assigned only after the plugin is prepared and output opens
cleanly. Hay opens the **native plugin editor** in a separate window. The instrument row
in Track FX lets you reopen it. Closing the window preserves the instance and its audio.
On Wayland, Hay uses the native backend, while X11-based VST3 editors such as Vital run
via XWayland.
Enable the MIDI keyboard with **M** in Hay before playing. Musical keys continue to reach
Hay even while the VST3 editor has focus. With the MIDI keyboard off, you can type into
the plugin's text fields. Space controls the transport.

Actions: `instrument.vst3.load 'path/Plugin.vst3'` (path form from the catalog),
`instrument.vst3.remove`, `instrument.vst3.editor`, and `instrument.vst3.editor.close`.
Each MIDI track can hold a distinct VST3. Selecting a track switches the active editor and
MIDI destination; removing one track's instrument preserves all other instances. Play
processes loaded VST3s on the same transport and output as WAV clips and other MIDI
instruments, using each instrument's edited sound. Stop returns each VST3 to live
audition.

Lua can request plugin loads and configure host-supported options via `vst3.script` and
track/FX handles. [Contract and examples](VST3_LUA.md).

To verify instance isolation, load the same instrument on two MIDI tracks, select each
one, and tweak a different parameter in its editor. Play a note on the first track,
switch tracks before releasing it, and verify the note-off reaches the first track. Remove
the second instance and confirm the first still plays. This check requires real plugins
and an audio output device.

To verify shared Play, place MIDI clips on both VST3 tracks and a WAV on a third track.
Press Play, tweak a control in each editor, and test mute/solo, seek, and loop; all tracks
must follow the same playhead. The headless probe exercises the processor routing switch
with `cargo run --example vst3_probe -- "$HOME/.vst3/yabridge/VST3/Pianoteq 9.vst3" --shared`
inside `gpui-dev`. The optional test `two_real_vst_instruments_share_one_mix_with_wav`
requires `HAY_VST3_TEST_BUNDLE` and processes two real instances plus a WAV without
opening CPAL.

## VST3 Effects and Cathar Restore

`[+]` discovers instrument and effect classes through `IPluginFactory2`, with no
allowlist of plugin names. Effects appear under Components. Each bundle is queried in a
separate `--vst3-inspect` process with a 30-second timeout; failures are logged to the
console without loading the plugin factory into the UI process during scanning. The
catalog continues to enumerate metadata/files and never instantiates processors.

Select a track, open `[+]`, and pick **Cathar Restore**. It inserts at the current FX tree
context, opens its native UI, and processes that track's audio. Double-click/Enter reopens
the editor; B and the context menu toggle bypass; Delete removes it. Series and parallel
containers keep their order and topology. There are no Cathar-specific controls.

Actions: `fx.vst3.load 'path/Plugin.vst3'` and `fx.vst3.editor`. The former also has a
path form in the catalog. For bundles containing multiple effects, the path action picks
the first one; the catalog lets you choose each class by its ID. Windows plugins require
the Linux yabridge wrapper; passing a `.dll` directly displays that guidance.

The user's plugin file was copied into the VST3 directory of the already registered
`.wine-vst` prefix and synced with yabridge. Available bundle:
`~/.vst3/yabridge/Cathar Restore.vst3`. No crates were added and no external hosting
library was installed.

`audio/effects` prepares an immutable Utility/series/parallel/VST3 plan off the callback,
preserving instances by `FxId` across renames, moves, and bypass toggles. RCU publishes
the new plan and retires the old one on the writer; the reader takes no mutexes and
neither allocates nor drops plans. Each instance guards its processor with a wait-free CAS
against accidental concurrent use (silencing output and flagging a fault). The editor
keeps its owning thread and publishes parameter edits over the existing SPSC queue. Main
effect input and output are stereo `f32`; auxiliary buses are deactivated. File, piano,
sampler, and VST streams run through the chain before track volume/pan/master Utility.
During shared Play, VST3 effects receive absolute sample and quarter-note position, BPM,
time signature, and loop state via `ProcessContext`; seek and loop are reflected per
block. Only available flags are set. Live audition does not provide musical time yet.
Flag contract: [Steinberg ProcessContext](https://steinbergmedia.github.io/vst3_doc/vstinterfaces/structSteinberg_1_1Vst_1_1ProcessContext.html).

Limits of this increment: no group VST3 buses or FX on the provisional drum pattern
audition, no latency compensation, no sidechains, no Lua automation of internal
parameters, and no persistence of binary plugin state. Duplicating a VST3 node does not
clone the instance yet: validation rejects the operation; a second instance can be
inserted from the catalog. Duplicating or importing a track with IDs that lack instances
leaves its chain silent until the plugins are reloaded; processing is never faked.
Changing the sample rate requires reloading effects (an incompatible route outputs
silence). Export is explicitly rejected if the project contains VST3 effects so it never
produces a file missing them. Loaded native plugins are not crash-isolated yet; the
process isolation described above applies only to scanning.

Manual verification: Cathar declares class `436174686172526573746F7265303031`, type
effect. It processed an in-memory stereo sine wave: peak **0.105957**, all samples finite,
`failed=false`. `--editor` reported opening the native editor and exited with code 0.
The `fx.vst3.load` action also inserted Cathar into Track FX inside Hay and opened
`Cathar Restore — Hay`; a screenshot showed its native controls. This does not substitute
for listening on speakers or exercising every control.

## StandardCLIP Diagnostics

StandardCLIP at `~/.vst3/yabridge/SIR Audio Tools/StandardCLIP.vst3` loads as an effect
through Wine. With Wine Staging 11.20 and yabridge 5.1.1, the editor rendered its controls
but clicks landed offset after moving the window. With yabridge build
`5.1.1-72-g7529c2d6`, Gain and Ceiling responded accurately at two different positions
under XWayland. Logs confirmed parameter changes reaching the host with the same Jap
Studio binary.
[yabridge changelog](https://github.com/robbert-vdh/yabridge/blob/master/CHANGELOG.md#unreleased)

Jap Studio requests X11 focus after receiving `MapNotify`, once the window manager has
mapped the window.

## Implementation

- `vst3 =0.3.0` bindings (MIT/Apache-2.0); no yabridge code is bundled.
- `audio/vst3`: COM module/factory, component/controller, buses, and VST3 lifecycle.
  The module stays loaded until all interfaces are released. No loading in the callback.
- Bus, event, and parameter buffers are preallocated. `f32` rendering runs in slices up
  to 512 frames; the existing scheduler splits blocks at event boundaries.
- Note-on/off, release velocity, CC, sustain, pitch bend, and channel pressure via
  `IMidiMapping`. Per-note pan is not translated into channel pan. Panic releases known
  notes.
- Stereo main output; main input enabled for effects, auxiliary buses disabled, with valid
  silent buffers matching the declared topology. Process errors or non-finite samples mute
  output and notify the UI.
- `instruments/vst` owns runtime execution without GPUI. `ui/vst` coordinates loading,
  assignment, commands, and MIDI. The catalog continues indexing metadata without
  instantiating plugins.
- `audio/vst3/editor`: owns the component/controller and window on a dedicated thread;
  standard `IPlugView`, `IPlugFrame`, and `IRunLoop`, with no Pianoteq-specific controls.
  The editor sends edits through `IComponentHandler` and an SPSC queue to the processor.
  No GPUI access or UI locks in the callback. Lua actions for host loading and
  configuration use the shared controller; internal plugin parameters remain outside the
  Lua contract.

## Per-Note Pitch

In the piano roll, enable **Pitch MPE**, select a note, and drag its pitch curve.
Shift adjusts in cents, double-click removes a point, and Alt+click resets the curve.
Hay stores the curve alongside the note and assigns independent MPE channels to each
pitched note on VST3 instruments that map per-channel pitch bend. In Vital, enable
**Advanced → MPE Enabled** to use the ±48 semitone range. Each instance has up to 15
simultaneous expression channels. Channels used by standard MIDI clips on that instance
remain reserved for their messages.

## Wine for Windows Plugins

- Inside `gpui-dev` without Wine, `scripts/run.sh` sets `WINELOADER=scripts/wine-host.sh`.
  Binary startup also stages a cached launcher before spawning threads, so it works both
  under cargo and when launched directly. It recognizes the host's absolute Wine symlink
  even when its target does not exist inside the container. It delegates to the host's
  Wine via `distrobox-host-exec` and preserves the prefix chosen by yabridge. Because
  processes live in separate PID namespaces, it disables yabridge's watchdog in that case.
  Neither the installed Wine nor the bridge is modified.
- From the `[+]` browser or command bar (`:wine-install` / `:wine.install`), Linux users can
  pick an auto-detected Wine/Proton/yabridge prefix (or choose/create a custom folder), run a
  Windows `.exe`/`.msi` VST installer, auto-register newly populated VST folders via
  `yabridgectl add`/`sync`, probe prefix VST3 bundles live (**Test VST3**) to surface missing
  DLL / Wine stderr failures directly in the UI, and trigger a fresh VST3 scan.

## Current Scope

There is no saving/restoring of VST3 presets or state, parameter automation, latency
compensation, or auxiliary buses. The instrument sits before the track's effect chain.
Neither bundle path nor instrument state is saved in the project: instruments must be
reloaded each session. Exports including MIDI from a VST3 track are explicitly rejected to
avoid silently falling back to SoundFont. Switching audio interfaces reloads instances
serially at the new sample rate (unsaved plugin state is lost).
VST3 live audition uses one stream per instance; Play silences those streams and uses the
shared engine. Tail duration is clamped between 2 and 10 seconds; latency compensation and
auxiliary buses are not implemented yet.
Native plugins run in-process; this host does not isolate native crashes.
Pressing Space while the external editor window is focused toggles Play/Stop on Hay's
shared transport. All other keyboard handling depends on the editor; forwarding unconsumed
keys back to Hay is not implemented yet. Spacebar interaction with a real plugin still
needs manual verification.

## Verification Performed

Pianoteq 9 was copied from `~/Games/piano/drive_c/Pianoteq 9` to
`~/.local/share/Steam/steamapps/compatdata/standardclip_test/pfx/drive_c/Pianoteq 9`,
the same prefix used by StandardCLIP. The registered directory in `yabridgectl` was
updated and synced; the wrapper remains at `~/.vst3/yabridge/VST3/Pianoteq 9.vst3`.
The original copy is kept as backup. The probe confirmed the new prefix and audio output
with peak `0.341817` and no errors. The editor opens, though screenshots still show
black/gray regions and partially rendered controls; moving the prefix did not resolve
those graphical defects. The editor probe hit the 95 s timeout without exiting; clean
editor teardown remains pending, whereas the headless probe exited cleanly.

`cargo check --all-targets --locked` passed (test suite not run).
`vst3_probe` loaded the user's Pianoteq 9 via yabridge 5.1.1 and Wine Staging 11.20, both
on the host and inside `gpui-dev`. It rendered note-on/off in memory with no physical
output: peak **0.341817**, no processing errors. This verifies loading and synthesis.
Hay's window also showed Pianoteq 9 assigned to a track along with its Track FX row,
with a successful load in the log. Pianoteq's native editor also opened even with
`WINELOADER` initially unset. The UI rendered partially: text labels were missing and a
blank white dialog appeared. Initially, `fc-match "Bitstream Vera Sans"` resolved to Noto
Sans—the font family JUCE requests under Wine was missing. [Report of the same issue and
font fix](https://github.com/giang17/wine/issues/13). With the user's authorization, all
ten variants of Bitstream Vera 1.10 and its license were installed to
`~/.local/share/fonts/bitstream-vera`, verifying the GNOME-published SHA-256. After
refreshing fontconfig, the host resolves the family to `Vera.ttf`. Wine was not modified;
verifying rendering on plugin reload remains pending. Full control testing, clean
close/reopen, physical MIDI input, and speaker playback were not verified. The editor
diagnostic hit its 180-second timeout during shutdown; plugin teardown remains outside
GPUI.

```bash
distrobox enter gpui-dev -- cargo build --example vst3_probe --locked
target/debug/examples/vst3_probe "$HOME/.vst3/yabridge/VST3/Pianoteq 9.vst3" --editor
```
