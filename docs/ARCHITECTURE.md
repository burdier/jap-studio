# Prototype Architecture

## Hay Guitar

Native engine ID 10 reserves six physical strings per instrument. The patch stores capo, material and audition style in Shape, Body and Motion. The capo transposes incoming MIDI pitches by one semitone per fret. Input beyond the available frets moves by whole octaves into the playable range, preserving the incoming note identity for release. The editor reads the six MIDI fret positions in one atomic word. Live and scheduled notes share an allocator and releases follow event identity.

A picked stroke loads the string for up to 4.5 ms before slip. Friction uses a separate random stream per string, with a direct microphone path and a bridge contribution. A note released during loading cancels the pending excitation.

Each instance prepares steel and nylon body responses and both audition schedules before rendering. The callback splits buffers at pattern and strum events. The editor sends transient play, pluck, strum and mute messages through the existing native control queue. These messages are excluded from project state. A background export renders a second pass through the same synth to include ringing strings at the loop boundary.

## Hay Choir

Native engine ID 9 uses the same scheduling, voice allocation, envelopes, MIDI, room and project storage as the other native synths. The normalized engine selector keeps its original eight choices. The catalog selects Choir directly. The dedicated control map reuses normalized patch lanes, with front and opening in Shape and Tone. Keep those IDs stable for automation and project recall.

Each of twelve note slots supports up to fourteen singers. Each singer has an independent glottal phase, vibrato, drift, breath, five vowel resonances and a nasal pole/zero approximation. The wavetable bank prepares band-limited glottal pulses at eight effort levels before rendering. The vocal tract model approximates vowel sounds without voice recordings.

First voice (Osc B Position) selects a starting index in the ordered cast. Character (Osc A Warp) blends the original seeded variation with a stable profile for each seat. At the gesture tick the profile sets tract length, jaw and tongue offsets, glottal effort, air, upper resonance spacing and vibrato speed and depth. The resonators and optional waveguide share the length and articulation adjustments. The original patch default of zero for Osc A Warp preserves the previous sound. New factory patches set Character to 80%.

The optional Vocal tract lane reuses Sub Level in Choir. Zero keeps the original resonators alone. Each singer feeds the same glottal excitation into eight oral tube segments and a side branch of five nasal segments. Mouth profiles approximate the first four target resonances. A three-way junction couples the nose to the mouth. Fractional delays represent round trips with the common flight time removed. The mix changes smoothly and activation waits for a scheduled gesture update to preserve the dry performance. Native engines reserve delay buffers during preparation, outside the callback. The Lab plugin skips them.

The shared pulse bank stores cubic interpolation coefficients for adjacent effort and frequency levels together. The resonators process independent bands in parallel and sum in the original order. The waveguide calculates forward pressure first, then groups independent reflections. See the [listening guide and timing results](HAY_CHOIR.md#what-we-measured).

Each singer tracks the performed vowel at a different rate. At roughly 250 Hz a seeded gesture model varies jaw and tongue position, breath support, vocal effort and vibrato onset. The same clock combines drift, flutter and vibrato into a pitch target and couples vibrato to effort and level. The renderer smooths the targets at audio rate and advances glottal phase every sample. Velocity sensitivity scales how quickly a new vowel forms. Each section uses a separate seeded clock to stagger breaths after 3.2 to 5.3 seconds of sustained singing. Only one singer per section withdraws at a time. The clock starts no new breaths during slides or releases, and a one-singer section skips the gesture. Timing spread scales the individual pitch offsets during a slide. Each offset decays to zero at the destination. Legato keeps the current breath, vibrato phase and glottal phase.

Link gaps (Glide) can continue a released phrase on the same channel and clip across intervals of up to seven semitones. Poly protects held keys. Solo (Filter Drive) also connects overlapping notes. Pedal-held notes remain separate. Nasal uses the Osc B Level lane.

## Shared output recovery

The playback renderer owns the frame clock, mixer, voices, effects and MIDI consumers. A one-slot queue returns this renderer when CPAL destroys its callback. Only one stream can own it at a time. A worker locates the same device ID and opens a paused stream with the original configuration. Only the current player may start it. Stop cancels the handoff. The first 3 ms of the restored hardware output fade in after the meter tap.

Transient driver notifications leave the stream running. A disconnected output or a stalled callback triggers up to seven retries within a 12-second window. The watchdog allows at least three seconds and eight requested fixed buffers. One second of successful rendering resets the retry budget. Recording and stopped effect tails never auto-resume. The WAV writer replaces known ring-buffer losses with silence at their original positions. Driver xruns have unknown length and are reported separately.

## Hay FX sound revisions

Factory audio descriptors declare the highest supported revision with `sound_version` between 2 and 6. The component applies the V2 through V6 switches in order, including on rollback. Hay Comp V3 allocates its RMS history during preparation. V4 adds per-channel and linked detector state for Opto, Punch and Glue. Automatic gain compares the time-aligned program with the processed return before manual trim. It shares a fixed-size K-weighted stereo window with the rack meters. Hay Comp V5 reuses the window’s per-frame powers in a bounded onset estimator while the long window continues to run. Only internally keyed automatic gain uses the estimator. V6 compares the first stereo frame and up to 200 pairs of slice energies in place. A repeat uses the previous event’s gain and a bounded trend based on the shift in its energy centroid. The repeat history expires for sustained input and clears on reset, bypass of automatic gain or external key changes. The UI collects four seconds of meter readings outside the audio callback. Hay Reverb V4 keeps its diffuser and frequency-dependent loss state in the primitive. V5 blends a second stereo pickup into the wet output. Only two filter states are added. The new projection stays outside the feedback loop, so switching between V4 and V5 retains the room history. Control 63 stores the zero-based revision per instance. Missing values recall V1. The descriptor parser reserves the control only on opt-in components. Sound revision and latency controls are discrete and excluded from modulation. Prepare component latency and bounded V3 time-effect tails outside the audio callback. See [Hay FX V3](HAY_FX_V3.md) and [the earlier V2 checks](HAY_FX_V2.md).

## Live collaboration and monitoring

Each room owns an Iroh endpoint and two independent sequence counters. Protocol 6 authenticates the invitation and pins the guest identity. A full snapshot is only needed for the initial join. The writer retains unacknowledged changes and audio across connections. The reader advances its counter after queue admission and acknowledges replays without applying them twice. Presence is transient. Retries back off to five seconds. Session state is in memory and assumes both apps stay open.

The UI publishes local edits before materializing incoming revisions, rechecks the base after background preparation and merges via Loro. Editor ID lanes separate simultaneous allocations. A detected conflict saves the local branch under the user cache in jap-studio/collab-work/conflicts before merge. Track tuning consumes the existing bounded post-FX analyzer tap off the audio thread.

## Optional release discovery

The main window queries stable releases from the fixed GitHub repository over HTTPS using system curl. No project data is sent. The profile key `CHECK_UPDATES=0` disables startup requests. Linux and Windows x64 portable installations pin the asset name, version, size and SHA-256 from that same release. This trusts GitHub and the release publisher. The digest provides integrity without an independent signing key. A worker verifies the download in a sibling directory before extraction. On explicit restart the UI checks session safety. The audio engine and scanner never install updates. Flatpak, macOS, custom layouts and releases without a valid digest retain browser downloads.

Linux keeps the old folder via atomic `RENAME_EXCHANGE`. Windows uses the system Windows PowerShell executable with a fixed embedded script and data passed separately. The helper validates ZIP paths, expansion limits and Authenticode status. A signed installation requires the same valid signing certificate. Unsigned builds still rely on GitHub. The helper holds the install lock and the original process handle, then waits for explicit consent through a pipe. Closing the pipe cancels. After exit, it rechecks the extracted contents and moves the existing folder to a backup before switching. Windows uses two directory moves. See [recovery notes](PROTOTYPE.md#prototype-status-and-next-increment) for interruption and rollback limits.

## Live audio and diagnostics

On Linux, `audio/priority/linux.rs` creates a bounded helper queue outside rendering. A callback publishes its thread ID once. A separate thread requests a per-thread nice level through RealtimeKit. Missing services and denied requests leave audio usable. No system setting changes. Offline exports do not request the boost.

In `audio/playback/pool.rs`, a worker must claim an offer before reading the borrowed job. The publisher revokes outstanding offers after it drains the task index and waits for claimed workers before releasing buffers. The final mix order is unchanged. `get_project_state.audio_timing` reports sample rate, DSP load, late callback blocks and backend xruns separately. See [CPU diagnostics](FEATURES.md#audio-settings-under-load).

VST3 project history uses the same cached plugin snapshots as project saving. The plugin owner captures edits and the history worker prepares changed instances before publishing a revision. Save and autosave require successful live capture requests and replies. The offline meter flags outputs with no samples above 1e-7 after channel conversion and mastering, before encoding.

## Lab 440 and the native synth workspace

Lab Drive is a native rack insert with its own identifier `hay.fx.lab_drive`. Its Lua descriptor binds 31 controls to one stereo primitive. The first 24 control IDs remain stable. ID 24 selects processing quality, IDs 25–27 bypass the three circuits and ID 28 sets Punch. ID 29 selects Classic or Warm and ID 30 controls Body. The existing `hay.fx.lab440_drive` and synth patches keep their original contracts. The three cells share the Lab 440 soft pair and differential pair laws and add reduced triode and opposing diode curves. These approximate the transfer characteristics of the circuits. They have no component-level calibration to a specific piece of hardware.

The audio thread keeps both channels and a short crossfade bank in fixed storage. Complementary first-order splits reconstruct the clean input by subtraction. The six patch permutations assign lanes to circuit IDs so moving plugs preserves automation. Each cell uses a bounded one-sample return before output gain, a DC blocker and independent supply state. A mono CV input adds a signed offset to each drive. Changes to routing, solo or model crossfade over 5 ms. Continuous coefficients use 4 ms smoothing. Punch compares the linked stereo peak with a slower envelope and reduces drive on transients. It leaves the level controls and routing intact.

The Classic transfer is selected when ID 29 is missing. Warm sends the low-frequency and midrange components through independent nonlinear paths. Each circuit subtracts its operating point and compensates its local slope. The bass contribution is an even-order residual. The midrange uses a driven transfer with envelope-dependent gain and local feedback. Only the residual goes through DC rejection and the output pole. Body changes the bass contribution and spectral balance. A rounded rail above nominal level precedes user trim. The processor can still exceed full scale. A voicing change crossfades complete banks. The curves in serial and parallel show the static midrange response, excluding dynamic and frequency-dependent terms.

New Lab Drive inserts run at 4×. They reuse the Lab 440 interpolators and downsample the processed difference through an inner half-band stage and a symmetric 97-tap output filter. A matched dry path restores unity with a delay of 47 host frames. Only the high band receives the dry top octave correction during solo. Live runs at native rate with first-order antiderivative antialiasing and zero reported latency. Old projects missing the quality parameter select Live. The quality switch requires stopped playback and stays fixed on preset recall. The rack reports the delay for cross-track alignment. Offline renders discard compensated startup frames and drain the same number of frames at the end, including master and stem alignment.

The default Cargo package is Jap. The library `lab440-engine` contains the native voice pool, shared synthesis model, patch bank, oscillator and filter kernels, SIMD grouping and bounded chord workers. Jap imports those modules directly and keeps its existing session format, scheduled playback, read-ahead, rack components, GUI and device management. Plugin builds require only the engine and their ABI bindings. The instrument runs without opening an audio device.

The CLAP and VST3 adapters dispatch events at host sample offsets. Both use the engine's normalized parameter IDs and fixed-size little-endian state. ID 0 selects a program. Saved state also stores the full graph, so an edit survives recall. Append factory programs without reordering existing ones. A change to the serialized layout requires migration and a new version. Create and destroy external engines outside audio processing to prepare workers and join them before the host unloads the library.

## Per-track Hay Piano instances

`Piano` retains its `InstrumentId`, parameters, SoundFont, notes, and player.
The UI keeps one active piano for the editor and the remaining ones by ID; selecting
a track activates its instance. The MIDI server routes each event to its branch's
ID, and Play prepares a separate snapshot per track. Musical assignment still
requires a unique ID per track: inserting the same type creates a new ID. Output
changes, Stop, and track deletion iterate over all instances.

## Thread routing in the FX rack

The Thread container edits MIDI routing at the track level. Both FX views share a draft keyed by track ID and revision. Apply validates instrument membership, preserves existing bus IDs and per-track processing, then arms the bus. The project still stores group and child relationships. A Thread precedes the audio effects and cannot be nested in a serial or parallel audio chain.

## PR-09: Weave routing and activation from selection

`scripting/weave` evaluates a Lua table in the sandbox at application startup.
Each `MidiClip` can store a `hilo_target: TrackId` independent of its lane
index. Without an explicit target, it preserves normal lane behavior; with an
explicit target, it feeds only that Thread (`Hilo`) during Play and export.
The menu lists active Threads, the clip title displays the chosen name, and a
structural edit that removes the target returns the clip to its lane.
`musical/weave` holds only a validated, bounded list of branch indices; it
contains no VM and no audio or UI types. `MidiServer` queries one step per
live NoteOn and records the target for its NoteOff. `audio/midi_in` preserves
the MIDI 1.0 channel, and the server matches releases by channel and pitch in
both layer and round-robin modes; within that pair, ID-less repeats are
released in reverse order. Thread clip compilation applies the same sequence
before audio, with stable ordering by frame, type, clip, and NoteId. The live
registry caps pending presses at 4096; exceeding it releases active voices and
suspends new NoteOn events until Stop or AllNotesOff. CC64 preserves state per
input channel and releases sustain before removing a branch. `audio/playback/mix`
receives the pre-built plan and the callback does not call Lua. Transport and
buses remain those from PR-07.

The `tejer.selection` action composes structural track editing and `HiloPlan`
validation before publishing the new group. It arms the group as the sole MIDI
destination so the live path uses its round robin. Automatic round robin works
without a script. The sequence edited with `hilo.rule` belongs to each group,
and Loro stores its visible steps in `weave_steps`. Play, export, and live MIDI
all query the same group rule. The optional global Lua rule is configured via
`HAY_WEAVE_RULE_SCRIPT` and is used when a group has no rule of its own;
changing the file requires a restart. [Usage and limits](TEJER.md).

## PR-08: Prepared Lua musical transformation

`scripting/live` prepares one VM per instance outside the audio thread and
transforms typed MIDI events with a limit of 256 events per block. The host
keeps `NoteId` outside Lua. `scripting/live_notes` records the pitch/channel
produced by each NoteOn; NoteOff uses that target and its original offset. For
physical MIDI without IDs, it matches repeated presses of the same channel and
pitch in reverse order. An invalid result discards the entire block without
mutating the registry. The transposer interval lives in the Lua script. On
failure, the instance emits NoteOff for its previous targets and disables
itself. The Play path can apply the script to copies of MIDI clips on its
worker before preparing the engine. It is not connected to the callback: `mlua`
uses a reentrant mutex and may allocate or run GC. The
[profile](LUA_LIVE_PROFILE.md) and [report](LUA_LIVE_REPORT.md) document the
revised scope decision.

## PR-07: First Thread (Hilo) path over groups

A group can choose `Layer` or `RoundRobin` from its context menu. `musical/hilo`
compiles the fixed `Events → Instrument → Audio` path using stable track IDs;
it validates two distinct instruments before publishing a change. Its child
tracks with instruments are the branches: each retains its own level, pan, and
FX. A MIDI clip on the group lane triggers all branches in layer mode or
alternates each NoteOn in temporal order; the prepared plan retains the branch
for that note's NoteOff. `track.script` accepts `hilo.mode` in a validated
batch for existing groups or groups created within that batch.
`ui/file_playback` prepares one voice per child and `audio/playback/mix` sums
their buses into the existing output and transport. `MidiServer` applies the
same distribution when playing with the group selected or its MIDI button
armed. Switching modes releases notes before changing targets. Loro stores the
Thread mode alongside the track.

Track FX displays the group's branches and allows selecting each child,
adjusting its level, and muting it through existing track controllers. When
deleting branches without disabling their Thread, `track_commit` publishes
their TrackIds to the player, which applies removal at the start of the next
block. It keeps the voice and rack prepared, releases notes and sustain, and
stops reading events and samples. The tail counts up to ten seconds in output
frames—including across a loop—and fades out at the end. Resources are freed
when the stream closes. The rest continues with the prepared clip plan, and the
next playback prepares the new distribution. Muting a track keeps its voice and
tail processing at zero gain. The single-level group topology forbids cycles
and incompatible connection types.

This path reuses groups and their children's FX chains. Arbitrary topologies
and creating instruments from Lua are still missing. A group armed alongside
other armed tracks uses normal broadcast routing to all targets; round robin
applies when selecting or arming only that Thread. Editing a clip during Play
requires stopping and restarting playback to recompile the plan.

## PR-06: Timing context and VST3 instrument ownership

`audio/vst3/context.rs` converts the Play transport frame position into a
`ProcessContext`. `audio/playback/mix.rs` delivers it to each track's VST3
effects through the existing FX plan; serial, parallel, and sub-blocks preserve
the absolute offset. BPM, time signature, musical position, bar start, and
cycle (when looping) are marked valid. System clock, recording, and continuous
samples are not advertised without a real source. Live audition keeps its local
context without those flags. `ui/vst` assigns an `InstrumentId` to each VST3
instance loaded on a track. Focus switches the active instance while keeping
others by ID; NoteOff returns to its original owner. Each instance maintains
its own editor, mix state, and FX chain. After an output change, the UI reloads
them serially at the new sample rate. During Play, `audio/playback/mix` takes
those same processors, routes absolute MIDI events by ID, and sums them with
WAV before FX, level, and pan. Audition streams fall silent and resume on Stop;
a bounded queue delivers live MIDI to the processor during Play. A non-blocking
CAS prevents running a VST3 from two callbacks simultaneously. Stop/seek/loop
release notes; the transport context also reaches the instrument. The output
tail is bounded between 2 and 10 seconds after the last MIDI event; latency
compensation and VST3 export are not yet implemented.

## PR-05: Built-in instruments and per-track mixing

`audio/piano/voice.rs` separates synthesis from the CPAL stream.
`PreparedVoices` identifies engines by `InstrumentId`; `musical/arrangement_midi`
compiles clips into absolute events with TrackId, channel, and frame offset.
`audio/playback/mix.rs` prepares one voice per track with MIDI and sums its
output with that track's WAV clips before FX, level, and pan. SoundFont, sfizz,
resource, and plan preparation happen on the worker thread, outside the
callback. Session adds `audio/drums/mix.rs` to the same clock and output.
During Play, the control thread publishes note edits for the next available
block. Play also prepares built-in voices assigned to tracks without MIDI
clips. A bounded queue carries their live notes into the same `Mix`; playing
piano or sampler alongside a WAV does not stop the transport. Outside Play,
audition uses its CPAL adapter.

`:sa` creates a new `InstrumentId` and `Sampler` per track. The editor keeps
one active instance and stores the others by ID; changing focus does not share
parameters or samples. Deleting a track removes its instance after releasing
notes. `MidiServer` remembers each NoteOn's destination so NoteOff goes to the
same voice even if focus changed. A late release after Stop is discarded. The
piano keeps one instance and live audition still uses its individual adapter.

Seek/loop release notes on discontinuities; they do not reconstruct sustained
notes. The plan takes one visible cycle per MIDI clip; individual clip looping
and offline rendering of multiple sampler instances are not part of this
integration.

## Visual focus and optional navigation

`ui/workspace_focus` stores only the active panel and maximized panel; the view
renders the same entities and components across the full workspace area. It
does not modify split ratios, dock widths, or musical content. Closing or
hiding the editor invalidates maximization. Detached GPUI windows use
`Window::zoom_window`; input focus determines the target of `view.maximize`.
Overlays and form fields preserve text keys. `f` is reserved for maximizing in
Normal mode before interpreting computer-keyboard notes; F11 remains available
without Vim. Space and audio share the existing controllers.

`ui/keyboard_preferences` loads and saves `VIM_ENABLED` via the profile's
atomic writer. It does not belong to the theme or the MIDI controller.
Disabling cancels modal states and pending operators, preserves conventional
input, and keeps the `vim.toggle` action accessible from the catalog and
Settings → Shortcuts. Vim remains enabled by default to preserve the behavior
of existing profiles.

## Spectrum inside the FX plan

The Jap Studio UI Kit lives in `ui/components`. Parameter views supply
normalized values, IDs, text and callbacks. `knob` owns dial geometry, captions,
readouts and drag sensitivity. Instrument controllers retain MIDI learning and
undo sessions. `fader::Rail` maps one fraction to the horizontal or vertical
axis for drawing and picking. Each caller supplies its own unity mark.
`button` owns mode selection and mix switch states. `curve_overlay` binds the
nearest node in screen space on press and keeps it throughout a drag.
The DAW still uses `ui/kit.rs` for GPUI Kit initialization and theme projection.

`ui/components/frequency` owns the log axis and its inverse for pointer edits.
Transfer functions map ±24 dB around unity. The FFT spans −84 to 0 dBFS
and ends at the lower of Nyquist and 20 kHz. `ui/fx/analyzers` supplies
the selected signal layers to the editors. Layer visibility is UI state and
does not change the effect graph or the audio mix.

`devices/spectrum` declares `hay.spectrum` without importing UI or audio. The
tree stores a `TrackDevice::Hay` and preserves existing operations by `FxId`.
`audio/effects` compiles a capture node at its signal position, including each
serial/parallel branch. In VST3 chains, the tap receives the actual block
between processors. Pure Utility chains keep the scalar path and its existing
ramp: the observation plan evaluates a bounded copy using each node's
coefficients to capture intermediate points without duplicating gains in the
output. During a Utility ramp, that capture represents the node's target
coefficient; the piano meter still observes its actual output.

`audio/analyzer/tap` copies stereo blocks into a bounded SPSC queue. A
non-blocking CAS guards the producer if sources overlap; saturation drops
measurements, never audio. There is no FFT, GPUI, locking, I/O, or memory
allocation in capture. Plans are published using the existing RCU mechanism and
destroyed outside the callback. Without VST3, the path accepts the stream's
actual sample rate, carried alongside each sample block.

`ui/fx/analyzers` maintains consumers, modes, and history by ID; it clears data
when topology, sample rate, or availability changes. It disables hidden taps
and taps inherited through bypass. `audio/analyzer` computes stereo energy
(avoiding mono cancellation), a 2048-sample Hann FFT, 96 bands, 128-window
history, peak, and RMS. `ui/spectrum` adapts results to visual data;
`ui/components/spectrum` does not import the engine. Piano and Track FX
inspectors share that canvas and the `< >` controls. Switching the view does
not modify the audio plan. Catalog actions share controllers with those
controls; history and mode are not serialized as DSP parameters.

## Audio devices and configuration

`audio/device::AudioConfig` is a machine-level configuration separate from the
musical project: backend, CPAL input/output IDs, sample rate, buffer size, and
physical channels. `audio/device/inventory` queries capabilities in the
background. It keeps devices enumerated by CPAL even when querying formats
fails (for example, ALSA busy), alongside direction and per-input/output
errors; it does not mistake an error for missing hardware. On Linux,
`audio/device/aliases` groups known ALSA paths by physical card/endpoint
(resolving the card ID via `/proc/asound`), preserving aliases so earlier
preferences still match. It does not group solely by name; distinct endpoints
and custom routes are preserved. Visible capabilities come from `hw`, avoiding
confusion between virtual `plughw` channels and physical outputs. Stereo pairs
are exposed as Output 1 (1/2), Output 2 (3/4), etc. Negotiation validates
supported formats on apply. `audio/output` negotiates a compatible format and
routes the stereo master to the chosen pair, leaving other outputs silent; up
to 256 physical channels, with no allocations in the callback. CPAL enables
`pipewire` (`pipewire`/`libspa` 0.10 dependencies, MIT license). On Linux, Auto
configuration without prior IDs prefers PipeWire. Profiles with existing IDs
keep their backend; the UI offers switching explicitly to PipeWire. Endpoints
are selected by node ID and preserve system descriptions. `DeviceInfo.address`
allows exposing sibling outputs of the same physical endpoint in the stereo
selector without merging their IDs or summing their channels. The `OutputRoute`
operation changes node and local channel together: physical output 3/4 is a
two-channel stereo node. The native stream shares the server and neither claims
the ALSA device exclusively nor changes the default sink. Enumeration and
negotiation remain outside the callback.

`ui/audio_preferences` coordinates drafts, async validation, commands, and
apply. `components/select` adapts the existing GPUI Kit `Select` with typed
values, search, popup, and focus. It does not depend on audio or `DawApp`;
Audio selectors maintain entities and subscriptions per window, synchronized
only when options or value change. Tab cycles controls and popup keyboard
handling stays in Kit. `list device` / `use device [input|output]
<number|ID|name|default>` and `audio.*` actions share that controller with
Settings → Audio. Apply requires stopped playback and recording. The selector and
stream builder share channel, rate, format and buffer checks. Unknown ranges
allow bounded requests. An unarmed output probe measures callback frames on
a worker for explicit checks and on apply for PipeWire, WASAPI or unreported
output sizes. The probe never changes global PipeWire settings. The most recent
playback callback takes precedence over the probe in the UI. A rejected draft
leaves the active configuration intact. Applying invalidates stale piano
preparations, and reconfigures the sampler. All four adapters receive the same
configuration; no second transport is introduced and multitrack mixing is not
implemented here. IDs are saved in `AUDIO_*` keys of the existing profile via
atomic replacement. A missing device produces an explicit error rather than
silently falling back to another output. Validation queries capabilities;
opening the stream can still fail due to permissions, exclusive access, or
disconnection.

`ui/file_playback` prepares output and clip resampling with the existing SoXR
on a worker. It opens the stream only if the result is still current; Stop
cancels startup. It checks the active source and reads current mix values
before starting. Export keeps its own settings, independent of the device.

`audio/device_probe` provides a temporary test tone at −24 dBFS and a mono
input meter. Callbacks only generate samples or publish peak/block size via
atomics. Tests use the draft configuration and stop when closing Audio. There
is no track recording or input-to-output monitoring. The displayed block
duration does not equal measured round-trip latency; under Auto, the block size
observed during the test is queried.

## Tempo and time signature

`musical/time.rs` defines `Tempo` and `Meter` without UI/audio dependencies.
`Timeline` holds the current values (120 BPM, 4/4 on startup). Transport,
`tempo.set`/`meter.set` action forms, `:tempo`/`:meter` commands, the seconds
ruler, grids, MIDI capture and import, playback, and export all read that
state. Audio is placed in beats (quarter notes); changing BPM alters its visual
length in beats without changing the source duration in seconds. Time signature
changes divisions and labels without moving events. The Loro document stores
tempo and time signature; the UI does not yet expose full project saving.

`ui/time_grid/musical` computes a sequence of integer-tick marks for
Arrangement and piano roll rulers and grids. Zoom determines visual spacing of
lines and labels, not snap or PPQ. Bars, beats, and subdivisions have distinct
contrast and length on the ruler; labels progress from bar to `bar.beat` and
`bar.beat.ticks` (offset within the beat, PPQ=960). They align with their
actual position rather than pinning an off-screen bar number to the left edge.
`components/bar_grid` shares alternating stripes, line styles, and label layout
(including overlap prevention). Both views draw a single line per mark. The
piano roll caps subdivisions at its selected `NoteGrid`; bars and beats remain
structural references. Zoom does not alter that resolution or any notes.

## Command suggestions

`ui/command_suggestions` combines executable aliases and invocable catalog
actions, deduplicates them, and prioritizes exact or prefix matches. `ui/input`
keeps free-form `:` text and handles selection with arrow keys, Tab, and Enter;
if the exact command requires parameters, it opens the existing form. The
shared `views/command_bar` visual panel overlays the bottom of the main window
and the detached piano roll. Suggestions do not execute operations until Enter;
clicking only fills in the text.

## Lua track batches (PR-02)

`musical/track/snapshot` copies tracks, session mix, and FX trees by ID along
with a source revision. `musical/track/validation` is the hierarchy rule shared
by `TrackEdit`, the batch executor, and `project/track` when importing Loro:
unique IDs, single-level groups, and contiguous children. `musical/track/batch`
applies typed operations to a copy, resolves local handles, enforces size
limits, and returns the source map. A mismatched revision or an error in any
step discards the entire candidate.

`scripting/tracks` evaluates Lua in the existing editing sandbox and converts
the returned array into Rust operations; snapshot tables are not mutable for
the session. `ui/track_scripts` reads files on a worker. `ui/track_batch`
compares the current snapshot, validates compilation of modified Hay Utility
chains, and validates a candidate `ProjectDoc::from_session` projection with
tracks, FX, MIDI, and audio metadata. Afterward, `ui/track_commit` publishes
rows, mix, clips, selection, and MIDI Learn through the same remapping used by
normal actions. Session revision advances on both paths. The bundled template
is invoked from the catalog.

The schema-4 Loro document preserves identity and order of tracks, FX, MIDI,
audio metadata, timing, and mix, but is not yet live-wired to the UI nor does
it represent track colors. The candidate projection verifies compatibility
before local commit; it does not create a distributed transaction or network
synchronization. Future remote imports will need to advance the session
revision and add a causal boundary to the snapshot before enabling
collaboration. [API and limits](LUA_TRACK_BATCHES.md).

## Lua audio components (PR-03)

`scripting/audio_components` evaluates descriptors in the existing sandbox and
validates stereo ports, Volume (v1/v2) and FunDSP SVF (v2) nodes, acyclic
edges, controls, and limits. It does not bring a Lua VM into the callback.
`devices/audio_component` prepares primitives and 512-frame buffers outside RT;
it processes the graph in topological order and sums parallel branches.
`audio/effects/component` keeps one instance per `FxId` with atomic values so
the callback applies macros without GPUI, locks, or per-block allocations. The
already-published FX plan includes the component alongside Utility and VST3.
The shared piano takes the clip track's FX route while playing (or preparing)
it, and the assigned track's route when playing live. `ui/fx/audio` shares that
selection between gain and rack; when starting a clip, its route is fixed
before opening the player.

`primitives/filter` implements the reusable SVF without GPUI. Lua v2 exposes
parameters by `(node, ParameterId)`, choice/log controls, and an optional
filter response; `ui/views/lua_component/response` computes and draws that
response outside RT.

`ui/lua_components` loads bundled templates and valid user files before project
restore. Explicit reload validates the full candidate registry on a worker
and preserves the current registry and instances on error. `[+]`, `fx.parameter`, and
the Track FX slider use `FxEdit::Parameter`; `FxId` separates two instances of
the same type. Loro preserves type IDs and numeric parameters, though its
document still has no persistent UI connection or Lua source transport. Current
offline rendering also does not process this component.
[Contract and testing](LUA_AUDIO_COMPONENTS.md).

## Lua scripts for MIDI editing

`scripting/packages` implements the headless v1 contract registry. The host
supplies bundled and user paths; `PackageRegistry::reload` builds a complete
candidate of immediate-level regular `.lua` files, sorted and bounded. Each
descriptor is evaluated in an isolated VM from the shared sandbox without
executing `run`. Only Rust-owned source and metadata are retained in
`Arc<Package>` snapshots. A valid load replaces the registry and increments its
generation; any error preserves the previous registry. Already-captured
snapshots survive removal. `ActionParameter<String>` and `OwnedActionSpec`
reuse validation from native actions, whose default type keeps static strings.
`catalog/{entry,tools}` indexes owned metadata and commands; there are no
memory leaks or VMs in the catalog.

`ui/lua_tools` coordinates one explicit reload at a time on a worker via
`midi.tools.reload`; startup, rendering, search palette, and execution never
scan packages. `PackageRegistry::request` resolves `midi.tool <id> [values...]`.
The palette and suggestions use that same command. `ActionForm` holds an
`OwnedActionSpec` for both native and Lua actions, sharing Kit controls and
validation. Its `PackageForm` rejects confirmations from an older generation
before reading values. `ToolInvocation` retains source and typed values; it may
finish after a reload or removal. Each invocation creates a VM and verifies
stable metadata before calling `run(context, params)`, with a single timeout
covering evaluation and run. The original notes/controls arrays are validated
in full; replacing them or returning a non-nil result rejects the edit.

`scripting/{notes,controls,arrays,output}` shares encoding and validation with
existing scripts. `MidiScriptTarget` retains ID/pattern and validates identity,
lock state, and drag state upon returning from the worker. `ui/scripting`
applies through the same controller, preserving selection, mutes, and
descendants. The Accent and Subdivide aliases use reloaded packages
`hay.midi.accent` and `hay.midi.subdivide`; before the first successful reload,
their built-in sources remain available. [Contract](LUA_PACKAGES.md).

`src/scripting/builtin.rs` keeps the fallback path for built-in tools; their
Lua sources remain identical. The `hay.midi.accent` and `hay.midi.subdivide`
packages are shipped in `assets/scripts/tools/midi/` and the current aliases
invoke them after a valid reload. If the package is missing, built-in subdivide
keeps its bounded immediate path: at most 16 selected notes, 128 segments, 4096
input notes, and 8192 controls. Packages execute on the worker.
`ui/scripting::apply_midi_script_result` is the shared commit for both paths.
User scripts keep the full API and always run in the background.

`scripting::edit_midi` is headless: a Lua 5.4 VM receives a copy of the
pattern's notes and returns a validated `MidiEdit`. It imports neither GPUI nor
audio. `ui/scripting` reads files and runs large operations on a worker; it
applies the result to the active clip only if its ID and pattern are unchanged
and the clip was not locked. The `midi.script` command uses the existing
parameter form; `midi.quantize`, `midi.humanize`, `midi.subdivide`, and
`midi.script.accent` share controllers with buttons, shortcuts, and gestures.
Their algorithms live in `assets/scripts/midi/`; `scripting/actions` declares
parameters and options. `musical/grid::NoteGrid` defines 1/1–1/128 resolution,
independent of zoom and time signature. `ui/piano_roll/grid_actions`
coordinates resolution and gesture accumulation without editing notes when
changing the grid. Alt+1 refines, Alt+2 coarsens; Alt+scroll wheel or
Shift+pinch invoke subdivision over the explicit selection. The grid governs
drawing, snap, and cursor stepping. Lua requests splits via `note.cuts`;
packages can also request new notes in `context.new_notes`. `scripting/output`
validates limits, assigns monotonic IDs, and returns descendant relationships
to inherit mute state and, where appropriate, selection. Each first segment
keeps its ID; new notes inherit instrument and expression from a selected
source. Expansion is capped at 16,384 notes; there is no arbitrary deletion or
undo. The future display layer will use declarative data and a common GPUI
renderer; it is not wired yet. API details and limits are in [LUA.md](LUA.md).

## Piano roll actions

`ui/piano_roll/commands` adapts catalog commands to the shared controller;
`properties` validates length, channel, and preferences; `choices` feeds the
existing context menu; `keyboard` keeps navigation and shortcuts. Toolbars and
the inspector do not implement transformations. Icons accept the same actions
and parameterized commands in both the docked panel and the detached window.

`pointer` reuses controller insertion and deletion; `selection` concentrates
batch selection and deletion (preserving CC, expression, and IDs), and
`clipboard` handles copy/cut/paste. `drag` commits the pattern on the same time
axis as Arrangement on mouse release. `motion` interpolates only on-demand
frame drawing, with lag capped at 6 px and brief settling onto snap; it never
schedules notes or alters engine time. `Delete`/Backspace affect only selected
notes; region deletion commits on release, and Esc cancels the gesture before
restoring a maximized panel.

Push is defined in `assets/scripts/midi/push.lua`; `scripting/push` prepares
one VM per gesture and transmits only geometry/selection, without CC or
expression. A per-pitch boundary search computes contacts on both sides; the
neighbor is trimmed down to one tick and bounds further advance without
deleting notes or altering preexisting overlaps. The original input is
immutable: moving back restores size within the gesture. `ui/piano_roll/push`
applies clip bounds and the shared axis/snap; Lua returns validated geometry,
and the canvas only consumes smoothed offsets from `motion`. No Lua runs in
paint or audio. Commit preserves IDs, expression, CC, and mute, and rejects
snapshot changes. The frame is drawn in `views/piano_roll/note_frame` with a
thin border and GPU shadow.

`Pattern::resize` refuses to lose notes. `MidiClip::channel` declares output
1–16; Loro persists it compatibly (absent = channel 1). Materialize requires
the same channel. Live/offline rendering delivers events to the chosen
SoundFont channel; sfizz receives all on its instance. The importer still
normalizes SMF channels. The channel command travels over the existing queue
and prepares preset/parameters outside the callback. Audition looping runs by
segments at frame boundaries, without allocations or UI timers; MIDI export
produces the clip's finite duration. `Follow` only adjusts the viewport from
the engine's clock reading.

Inventory and limits: [PIANO_ROLL_ACTIONS.md](PIANO_ROLL_ACTIONS.md).

## Time-based MIDI controls

`musical/automation` owns points with stable IDs, typed lanes, ticks, and
values. `Pattern` includes them in equality and cloning; editing notes
preserves their controls. The scheduler compiles a single Off → Control → On
stream per frame. The live/offline engine consumes native CC, pitch bend, and
pressure messages; no editing or allocation occurs in the callback. When
trimming, the last preceding control per lane is chased, and when starting
mid-clip playback the adapter prepares prior values outside the callback.

`project/midi_controls` uses Loro lists/maps by ID; missing keys mean an older
pattern without controls. `scripting/controls` encodes and validates the Lua
array; `ui/piano_roll/control_actions` is the common controller for canvas and
commands. `views/piano_roll/control_lane` draws real events over shared
geometry. The SMF importer preserves controls and release velocity while still
consolidating channels. `musical/note_expression` holds release velocity,
probability, and per-note pan. Properties travel with both scheduler events, in
Lua, and in Loro (optional keys for compatibility). Probability uses ID/cycle
without voice memory; NoteOn and NoteOff share the decision. sfizz receives
release velocity. `audio/piano/fluidsynth/voices` applies relative pan only to
newly created voices, using fixed 256-entry buffers and never retaining
pointers across renders. sfizz/RustySynth do not yet apply per-note pan; it is
not translated to CC10 because that would affect other notes.

## Project document (Loro)

`src/project.rs` and its adapters provide a headless CRDT document using Loro
1.17.1 (MIT). Schema 4 stores track name, identity, order, type, parent group,
instrument assignment, mute, and solo. Ordering uses `LoroMovableList` and each
track has its own map; renaming or muting a track does not replace the entire
list. `reconcile_tracks` adapts the existing musical model while preserving
document entries. `snapshot`/`save` and `import`/`load` exchange the binary
document; `all_updates`/`merge` expose Loro operations and validate schema,
IDs, and hierarchy before accepting external data. `src/project/fx.rs` stores
each FX node by ID, its parameters, and child ordering in movable lists. On
load, it reconstructs serial/parallel structures and reserves restored IDs for
new insertions. Saving runs outside the callback and replaces the file
atomically. `src/project/midi.rs` stores MIDI clips in a movable list and each
note in a map by ID. Each clip references its track by TrackId; when
materializing the document, the current lane index is resolved and track, FX,
and clip IDs are reserved for future insertions. The next note ID is stored per
pattern, each note's mute state is stored in its map, and the next clip ID is
stored in the document even when the most recently created entity was deleted.
`from_session` captures tracks, FX, and MIDI clips; `materialize_midi_session`
reconstructs them. `project/session_state` adds tempo, time signature, level,
and pan as independently editable fields, with compatible defaults for older
snapshots. A two-copy test confirms merging edits to distinct fields.
[State map and collaboration limits](LORO_SESSION.md). `project/audio` retains
WAV clip references by ID and TrackId, with source path, position, trim, and
properties. `audio/assets` stores the canonical path on decode; the Loro
snapshot does not embed samples. Splitting or duplicating a clip assigns a new
ID, while render snapshots keep the same ID. `project/collect` copies assets
into a new `Audio/` folder, deduplicates shared sources, and saves
`session.loro` with relative paths. It works in a temporary folder and publishes
it upon completion. `ui/collect` prepares a snapshot and runs the copy outside
the UI via `audio.collect`.

This schema does not yet represent instrument parameters or track colors.
`ui/project/{snapshot,dialogs,install}` connects Open/Save for the recoverable
subset: Arrangement, audio/MIDI, timing/mix, per-track Utility, Hay Piano, and
Drums Latex. Capture runs in UI; validation, decoding, and writing run on a
worker; publishing occurs only if the session is unchanged. The previous file
feeds the next Loro reconciliation. Non-recoverable states are rejected on
save; plugins are never silently substituted with piano. `project/instruments`
stores piano records, and `instruments/piano/persistence` restores parameters
without opening devices. README details the exclusions.

## Drums Latex: model and persistence

`musical/drums::DrumSession` groups kit, kit pieces, patterns, and Song
occurrences. Each piece uses the `InstrumentId` of its notes. Each pattern
reuses `Pattern` with local note IDs, a stable ID, its time signature, and its
subdivision. Changing the grid preserves tick positions. Changing the time
signature adjusts the end to the pattern's bar count and rejects the change if
it would truncate notes or automation. A Song occurrence points to the pattern
by ID and its absolute position in ticks. Sampler controls are shared with Hay
Sampler.

`project/drums` stores this data and layer references in an optional Loro
section. Documents lacking that section open with an empty kit (no pieces) and
an empty pattern. Patterns saved without grid settings preserve their original
duration and use the project time signature with 1/16 steps. `project/pattern`
shares note and control persistence with Arrangement MIDI clips.

The Drums Latex view shares workspace space with Arrangement. In its panel,
Song references patterns and the step grid shows the piece's notes. Piano Roll
Light replaces steps when selecting a piece and edits the same notes by ID. The
inspector edits kit layers and parameters. Dragging from the Explorer can
create a piece in empty space or replace a piece's first layer by ID. Replacing
preserves the piece's notes, mix, and links. Drag-and-drop and file pickers
validate audio off the UI thread. The player prepares kit changes on its worker
and uses sfizz for layers. Kits saved with the older synthesized voices retain
their sound. Pieces sum into the Drums bus. Arrangement clips retain kit and
piece. While linked, their notes follow the pattern. Editing notes turns only
the edited clip into a local copy. Strips in both mixers read peaks from the
Player and edit controls for their respective channels.

## Spectral analysis for effects

The evolution into a routable Spectro device and the internal port/event
contract are defined in [VISUAL_MODULATION.md](VISUAL_MODULATION.md).

`audio/analyzer` uses RealFFT 3.5.1 (MIT) to convert 2048-sample real blocks
into 48 logarithmic bands. The piano callback only pushes mono samples into a
bounded `rtrb` queue when the editor is visible; it never runs FFT, allocates
memory, or waits on a lock. The UI drains the queue and computes the spectrum
using pre-allocated buffers. `ui/components/spectrum` is a reusable panel with
`<` `>` header controls, Spectrum or Visualizer mode, bands, waveform, and
frequency guide; it receives data and callbacks without knowing about the piano
or engine. The chosen mode lives in the instrument UI. The TPT SVF filter still
processes audio separately; the spectrum displays measured signal, not the
filter's theoretical response.

## sfizz sampler

`devices/sampler` describes parameters without GPUI or audio. `audio/sampler`
owns the C ABI, generated SFZ, and prepared resources. `instruments/sampler`
owns keys, prepared engine, and player; `ui/sampler` only loads, coordinates,
and renders existing controls. The first sampler instance uses
`InstrumentId(2)` and subsequent ones receive their own IDs; piano retains
`InstrumentId(1)`. `[+]` assigns each instance to a track. Track FX projects
the assigned instrument as a virtual row before effects; it does not duplicate
it in `FxChain` or alter DSP topology. Its editor appears below Arrangement,
with no separate central Instrument view. The `track.insert_sampler` (`:sa`)
action reuses `ui/track_actions` to insert an instrument track (kind Synth,
displayed as Sampler via its assignment). Each insertion creates a new track
and a new instance.

`audio/piano/backend` now accepts either SoundFont or sfizz. The stream builder
takes a prepared backend and reuses the scheduler, bounded queue, fader, pan,
and Utility. Arrangement playback uses the common multitrack mix. Continuous
sampler parameters travel as high-resolution CCs; structural changes replace
the prepared engine outside the callback and cut previous notes.
`SamplerSnapshot` retains the shared WAV during export; offline instances
preserve release tails. Usage details, limits, and pinned dependency:
[SAMPLER.md](SAMPLER.md).

## Piano: presentation, filters, and lazy loading

The SoundFont editor follows Hay Sampler's visual hierarchy: compact header,
source, knob blocks (tuning/voices, filter, effects, and output), and
fixed-height keyboard. `views/instrument` composes `instrument_banks`,
`instrument_params`, and `instrument_actions`. Banks and credits are built when
expanded; MIDI Learn preserves previous indices.

`Piano::new` neither discovers nor decodes banks. Opening the editor or
requesting notes/Play starts a worker in `instruments/piano/loading`;
`audio/piano/prepare` discovers the output and prepares the synth without
opening the stream. The UI collects the result and never drives the scheduler.
Only one preparation is in flight at a time: bank or config changes invalidate
its generation; stale results are discarded before preparing the latest target.
The stream opens on play/note trigger. NoteOff and Stop cancel pending intent
during loading; an error stays visible until reloaded or another bank is
chosen. The SoundFont cache holds a single weak reference rather than retaining
every visited bank. Export can load the bank on its worker even if the editor
was never opened.

`devices/filter` declares headless filter state. `audio/piano/filter` applies a
stereo LP/HP/BP TPT SVF after summing voices and before FX/fader/pan/Utility,
under both FluidSynth and RustySynth. Cutoff, resonance, and bypass/mode are
smoothed over 5 ms; there are no allocations or I/O during processing. State
travels over the player queue and is captured in `PianoSnapshot` for identical
offline processing. sfizz's built-in filter remains in the sampler; the
additional stereo filter is disabled by default.

## Two targets, one package

The library explorer has its own boundary. `elevate::explorer` holds roots,
expansion state, directory cache, and rows; `scan` reads a single level and
sorts folders first. It imports no GPUI, audio, or DAW types. `persistence`
saves absolute paths in `dirs::config_dir()/hay-daw/libraries` (typically
`~/.config/hay-daw/libraries` on Linux) using atomic replacement. Removing a
shortcut never deletes files; an unavailable folder remains saved. Library
paths must be UTF-8.

`ui::explorer::Explorer` is an independent GPUI entity that does not observe
the transport. The workspace embeds it as a cached, fixed-size view;
`uniform_list` builds only visible rows. Restoration, expansion reads, and
persistence run in the background. Results from canceled scans are discarded
and writes are serialized so an older save never overwrites a newer one. Disk
changes are checked via "Reload"; there is no file watcher yet. Symbolic links
to directories are not traversed.

`ui/explorer_host` receives focus/close/insert events and retains dock width
and focus. The `explorer.insert` action uses the selected file; `file.import`
accepts a path through the parameter contract. Double-click and Enter invoke
the same import operation. `ui/file_import` prepares both audio and MIDI off
the UI thread, captures TrackId and beat on start, and resolves the row on
completion. If the track vanished, it discards the result; during an ongoing
import, it reports if another is attempted. Groups and an empty project require
selecting/creating a clip track. It adds no dependencies and does not change
the audio engine.

Project tracks form a dynamic collection. `TrackId` is stable and independent
of row order; `TrackKind::Group` represents a single-level container whose
children link via `parent`. `track/management` computes the new order and a
source-row map. `ui/track_actions` applies edits by stopping playback/recording
and remapping clips, levels, pan, colors, and MIDI Learn. Clips still store row
indices: translation is centralized in `timeline/track_edit`, minting new MIDI
IDs only on duplication. Async imports capture TrackId and resolve the row on
completion, or discard the result if deleted. `ui/track_drag.rs` preserves
musical order during drag and projects a provisional visual order. The track
header and clips leave layout flow to follow the pointer; remaining rows fill
the gap and an empty drop target is drawn. `TrackEdit::Move` applies a single
change on drop. Reordering is allowed only within the same level: a child among
siblings, a root track among roots. A root group retains and moves all its
children. Active MIDI clip identity and piano roll view are preserved when
reordering. `Track.chain` is now `musical::fx::FxChain`, with
Effect/SerialChain/ParallelChain nodes and stable IDs. Each direct child of
ParallelChain is a branch from the same input; a multi-step branch is
represented by a SerialChain. Branches sum without normalization; an empty or
bypassed container passes input through. Editing is transactional: moving keeps
IDs, duplicating renews all IDs, and cycles or missing targets are rejected.
Chains are capped at 256 nodes and 32 levels. Duplicating tracks also renews
their FX IDs. Hay Utility is the available effect. VST3 effect nodes hold
declarative identity; the Pianoteq instrument host is an earlier stage
described in `VST3.md`. A general group bus and plugin loading require a
dedicated engine increment.

Folding and track heights belong to `ui::TrackPresentation`, keyed by TrackId,
not to musical state. `TrackLayout` computes visible rows with track index, Y
origin, and height. Headers, clip/lane canvas, picking, trimming, hover,
dragging, and import drop preview share that geometry. Hiding children neither
deletes clips nor changes audio/export snapshots. Heights and folding are
preserved on reorder and copied on duplicate; their entries are removed when a
track disappears. They remain session state until project saving exists. The
default remains `TRACK_HEADER_HEIGHT` from the profile.

TreeView was extracted from the original explorer into `ui/components/tree.rs`:
both trees call the same row renderer, surface, header, footer, and
`uniform_list`. It preserves heights, indentation, guides, colors, typography,
and icons. Adapters provide data and interactions; there is no second visual
tree. `ui/fx` is another cached entity with per-TrackId presentation. It
rebuilds rows only on topology/expansion changes; name and bypass patch rows in
place. Switching tracks preserves selection, expansion, and scroll of others.
Reordering preserves IDs.

Add remains the same full search palette with its categories, actions, and
instruments. Its FX context captures TrackId/FxId: inserting inside a container
or after an effect. The FX button next to `[+]`, the track menu, and `fx.show`
open the panel; its width is resizable. `A` opens Add from the tree,
Enter/double-click opens parameters, `B` toggles bypass, `F2` renames,
`Ctrl+D` duplicates, and `Delete` removes. Space still reaches the transport.
Menus reuse `components/context_menu` and parameters reuse `ActionForm`; a form
keeps its original target even if selection changes. A deleted target produces
an error without editing another node.

`devices/fx_gain` compiles only linear transformations of the available
Utility: series multiplies and parallel sums their gains; the composite limit
is 1024× per chain. It is not a general DSP compiler and does not simulate EQ,
compressor, reverb, or VST3. The UI adapter validates before publishing;
`audio/fx_gain` receives a single atomic scalar with a 256-frame ramp for live
changes. It neither transfers nor frees trees in RT. This reduction preserves
the steady-state output of gain chains; transitions are smoothed across the
entire chain. It is applied before fader/pan and output Utility, to both audio
clips and piano. For groups, linear gain composes with each child (equivalent
to processing the sum for this single effect type); it does not create a plugin
bus. Export captures FX gain in TrackMix and preserves the snapshot for the
duration of the job. The Session drum pattern keeps its single plan without
per-track FX buses. The live engine still does not mix multiple clips/tracks.

Visual actions query `CatalogAction::parameters()` and the headless registry
`actions::find`. An `ActionSpec` declares stable keys, labels, help text,
initial values, optional fields, and their argument bindings. Quantities carry
units, bounds (including an exclusive minimum), edit step, and whether
fractions are allowed. `ParameterValues` carries text, numbers, booleans, or
absence without depending on GPUI; `command_with` validates types and encodes
arguments for the existing dispatcher without invoking a shell.

`ui/action_form` collects those values from the same form for both catalog and
icons. Its controls are `Input`, `NumberInput`, `Checkbox`, and `Button` from
GPUI Kit. Each text editor has a persistent `InputState` entity for the
lifetime of the form; Kit owns selection, cursor, IME, clipboard, and edit
history. `components/parameter_field` translates the contract to those states
and preserves musical step, decimal comma, and exclusive minimums via
`NumberInputEvent::Step`; confirmation still validates with `ActionParameter`.
Subscriptions are released on close. The dialog traps Tab/Shift+Tab within its
controls, remembers the originating window/focus, and scrolls the focused field
into view. It does not intercept characters with the musical controller. Export
starts from saved preferences and additionally validates export combinations;
Utility starts from its current gain. OK, Enter from an editor, and Ctrl+Enter
share the controller; Esc/Cancel discard. Typed commands continue executing
directly. This increment does not add a scripting engine: it exposes the
headless contract for future consumers.

`Cargo.toml` uses `gpui-kit =0.9.0` (Apache-2.0) under the `gpui` alias, with
components and assets. The facade aligns `gpui-pre =0.3.11` runtime/platforms;
it does not mix with the old Git GPUI. `ui/kit.rs` initializes the library once
and projects the Hay profile onto `Theme` only when it changes. All three
windows mount `gpui::base::Root` for focus, overlays, and controls. Hay's own
shortcuts keep a context separate from text fields. The form draws only in its
originating window, including from the detached piano roll. Audio, musical
contracts, and headless actions do not depend on Kit; the explorer keeps its
entity/cache, and Arrangement and piano roll canvases remain DAW-specific.
References: [GPUI Kit](https://gpui-kit.com/docs/installation/) and
[controls](https://gpui-kit.com/component/input/).

- `elevate` library (`src/elevate.rs`): DSP, musical core, catalog, and headless library tree.
- `daw-gpui` binary (`src/main.rs`): instruments, audio adapters, and GPUI interface.
- `--no-default-features` allows working on the library without compiling GPUI/CPAL.
- An eight-crate workspace is not needed to maintain these boundaries.

```text
main.rs → ui::run
             │
        DawApp (ui/mod.rs)
          ├── explorer_host ─→ Explorer (independent entity) ─→ elevate::explorer
          │       └── file_import ─→ audio::AudioFile / musical::smf (background)
          ├── input.rs ─────────────┐
          ├── views/* ──────────────┼→ pattern_editor.rs → musical/model.rs
          │                         ├→ palette.rs → catalog::search
          │                         │              → musical/track.rs
          │                         └→ audio_actions.rs
          ├── design.rs                          │
          └── timeline/*                         ├→ instruments::Piano → audio/piano
                                                 └→ audio/playback → CPAL

Headless library:
musical/model.rs → scheduler::compile(TimeBase) → PreparedPattern
                                                   │
Transport::advance(frames) → FrameWindow → events_in()
                                                   ↓
                                     ScheduledEvent { sample_offset, ... }
                                                   │
                                   audio/drums/mix.rs → DrumKit
                                                   ↓
                                         Volume → CPAL
```

Session and Arrangement share the mixer and the audio/MIDI clock. The drum kit
selects a source: looping Pattern or Song, or Arrangement in absolute frames.
Live piano audition retains a separate adapter. `examples/sequencer.rs` still
displays the plan without opening audio. The piano view knows nothing about
RustySynth or CPAL: it requests notes from `instruments::Piano`, which owns the
player and held notes. The descriptor painted by the view comes from
`elevate::catalog`.

## Responsibilities and state ownership

| State | Current owner | Constraint |
|---|---|---|
| Kit, patterns, and Song | `DrumSession`, held in `ui::PatternEditor` | Persisted in Loro, no coordinates, buffers, or voices |
| Selection, mode, view | `DawApp` | Workspace state, not musical project |
| Libraries and file tree | `elevate::explorer::LibraryTree`, inside `ui::explorer::Explorer` | Project-independent persistence; does not observe transport or touch audio |
| Explorer width and visibility | `ui::explorer_host::ExplorerDock` | Session state; `e` restores the panel hidden by dragging |
| Catalog and search | `elevate::catalog` | Metadata and commands; no GPUI/CPAL |
| Open search | `ui::Palette` | Query, selection, target track, and results; executes no audio |
| Settings/help | `ui::SettingsUi` | Panel and overlay visibility; does not modify bindings |
| Export preferences | `ui::ExportPreferences`, inside `SettingsUi` | Saved values separated from draft; headless validation and atomic write to profile before applying |
| Appearance persistence | `ui/profile.rs`, called from `settings.rs` | Saves theme, effective colors, and cursor in `~/.jaybu.profile`; preserves other keys and comments without touching audio |
| Tracks and assignment | `elevate::musical::track`, in `DawApp` | `Track.instrument` holds identity; does not open audio |
| Detached window | `ui::detached::DetachedPanel` | Only renders `render_instrument` and forwards input to `DawApp`; owns no audio |
| Held notes and mouse | `instruments::Piano` | Outside `DawApp`; view only reads state |
| Zoom/cursor/drag | `Timeline` | Converts pixels ↔ beats, does not drive audio |
| Navigation gestures | `ui/navigation.rs` | Normalizes native GPUI scroll/pinch; preserves both axes and precise deltas |
| Piano roll viewport | `PianoRoll::viewport`, `piano_roll/navigation.rs` | Time, independent horizontal/vertical scales, and registration shared by canvas/picking; never modifies notes or transport |
| Note scale membership | `musical/scale.rs::PitchScale` | Headless musical rule; mock uses fixed C minor for shading and drag-only warning without correcting or blocking notes |
| Arrangement clips | `Timeline::{clip,other_*_clips}`, provisional | Preserved across insert, move, and overlap; no full project model yet |
| Decoded file | `Arc<AudioFile>` | Prepared outside the callback |
| Piano voices | RustySynth inside the callback | Do not pass through GPUI |
| Drum voices | `PreparedKit` in `audio/drums/kit.rs` | Per-piece sfizz with layers, fallback synthesis, and pre-allocated buffers |
| Note plan | `PreparedPattern` | Immutable and swappable per block via `Publication` |
| Transport position | `Transport` in each callback / headless demo | Advances by processed frames |
| Pattern position | `AtomicU64` in `DrumState` | Read-only snapshot for the UI |
| Particles | `ParticleTrail` | Visual time; does not affect the scheduler |

## Catalog and search palette

`catalog/plugins` enumerates VST3 bundles containing a Linux module for the
current architecture, including yabridge wrappers. It does not execute plugin
code. `audio/vst3/scan` queries `IPluginFactory2` in a separate process and
returns class ID, name, and type (instrument/effect). It prefers VST3 over
VST2, deduplicates canonical paths, and bounds traversal depth and work.
`ui/palette/plugins` adapts owned metadata to the same list and click/Enter
dispatch as the static catalog. Scanning runs in the background when opening
Add; updates preserve filter and selection. Selecting an installed plugin
delegates to `ui/vst`, which prepares the instrument outside UI/RT and assigns
the track once output opens cleanly. `audio/vst3` uses the `vst3` 0.3.0 binding
(MIT/Apache); `instruments/vst` owns execution and shares PianoPlayer, MIDI
queue, and scheduler with piano/sampler. Each MIDI track can own a VST3
instance without state persistence. `audio/vst3/editor` keeps the
component/controller and X11 window on an owning thread, separate from the
processor transferred to the stream. `IPlugView` draws the native editor and
`IComponentHandler` communicates parameter changes over a bounded SPSC queue.
There is no plugin-specific parameter panel; Lua mapping remains pending. See
`VST3.md` for compatibility and verification.

`elevate::catalog` is a static, headless index of four categories: instruments,
primitives, components, and actions. Each entry declares ID, name, summary, and
keywords. `search` folds accents and prioritizes matches at the start of the
name. The catalog knows nothing about GPUI, CPAL, or instances.

`ui/palette.rs` holds query, selection, and target track; `views/palette.rs`
draws the overlay. Each header's `[+]` button targets that track; the `a` key
and `:add` command target the selected track. `Invoke("...")` entries translate
to the existing provisional command in `ui/input.rs`; `Unavailable` entries
explain why they cannot be instantiated yet.

`ui/toolbar/catalog.rs` discovers executable action entries and adds local UI
controls by scope (Transport or Piano Roll). It does not duplicate the headless
catalog. `dispatch.rs` calls the same controllers as the search palette and
keyboard; `picker.rs` shares assignment between mouse and Enter. `ui/icons.rs`
loads SVGs; `ui/toolbar/persistence.rs` saves and restores assignments for both
scopes in the atomic profile, including custom commands.
`views/icon_picker{,_browser}.rs` presents independent searches and scrollable
lists.

When choosing piano, `ui/palette.rs` calls `musical/track.rs::assign_instrument`,
which moves that identity to the target track. `:sa` creates a new sampler
instance per track. The header and Track FX show the assignment. `Volume` and
`Serial Component` appear as metadata: the search palette does not yet create
primitives, components, or new instances. That step belongs to the future
plugin host and action system, not this palette.

## Current musical contract

- `MidiClip::id` identifies an instance for the session. `clone()` preserves
  identity for snapshots; `duplicate()` creates a new ID for duplication and
  splitting. Arrangement multi-selection uses those IDs and survives clip
  activation and reordering.
- `MidiClip::score_setup` stores bars per system and an optional manual reading.
  Older clips default to automatic analysis. The score editor fits the pulse on entry
  and keeps it stable during edits. These choices affect LilyPond output only.
- `musical::materialize` prepares a new pattern in ticks from the visible
  windows of selected MIDI clips. `timeline::materialize` replaces the originals
  only upon success; no preparation runs in the callback. Consolidating removes
  hidden content from the result and preserves mutes without modifying other
  clip instances.
- PPQ = 960 ticks per quarter note. `Tick` accepts signed integers; this
  prototype validates non-negative pattern positions. View resolution does not
  affect PPQ.
- Patterns have arbitrary positive length. Multiple notes may share a tick and
  instrument.
- Note IDs are stable, local to the pattern, and never reused. They are not
  project UUIDs.
- Notes have positive duration, pitch 0–127, and velocity 1–127; they end
  within the pattern.
- `compile` generates NoteOn/NoteOff by rounding absolute positions to frames,
  with a minimum duration of one frame. It does not accumulate step-by-step
  rounded durations.
- `PreparedPattern::length_frames()` measures one cycle, with a minimum of one
  frame; the drum stream splits each block into segments that do not cross the
  loop boundary.
- `events_in([start, end))` does not allocate: binary search + block events.
- NoteOff events precede coincident NoteOn events. A NoteOff right at the end
  of the pattern is delivered before NoteOn events of the next cycle. Fallback
  voices are one-shot. Layers in sfizz follow the sampler's mode behavior.
- The transport uses frames, not wall-clock time. Stop preserves position; seek
  is explicit.
- Pattern audition maps `frame_global % length_frames` to local time. Events
  are queried per segment so offsets inside the buffer remain exact.
- Seek releases drum voices upon detecting a discontinuity. Note edits apply on
  the next block without interrupting active voices.
- The plan uses the effective tempo and sample rate when Play starts. Pattern
  or Song length updates with the plan on the same transport.
- Representation limits and errors are explicit; check them before publishing a
  plan.

## Existing audio and next boundary

### Offline export

`elevate::export` defines options and parser without UI or codecs.
`ui/export.rs` captures the Arrangement and configures a worker with
`audio/export::Snapshot`, which owns clip clones, references to immutable
audio, SoundFont parameters, levels/pan/mute/solo, and Utility. The worker
processes 512-frame blocks; it never opens CPAL or touches the transport or
playhead. Individual stems share a common range; master sums all selected
sources. Preroll prepares state before writing trimmed ranges; the tail lets
input decay cleanly.

`audio/piano/backend.rs` and the scheduler consumer are shared with audition.
`PianoSnapshot` contains configuration, never voices or streams. Ordinary MIDI
voices are created per clip on the worker to preserve overlaps without
cross-clip NoteOff collisions. For a Thread, the snapshot captures each branch
with its instrument and Weave rule; `PreparedMidiArrangement::compile_hilo_branch`
produces the same plan as Play, and `PreparedArrangementVoice` renders one
offline voice per branch. Individual stems correspond to the branches, with no
silent output from the header track. VST3 remains outside offline export.

Codecs are bounded C adapters around libsndfile, LAME, and libsoxr, with
worker-local RAII handles. `files.rs` prepares temporary files and publishes
the batch without overwriting existing files. The full render is not kept in
RAM: output is written block by block; decoded sources and their sample-rate
conversion do reside in memory as in import. The UI observes atomic progress
and receives a result over a channel; canceling simply publishes a flag.
Options and limits: [EXPORT.md](EXPORT.md).

### First built-in device: Hay Utility

`devices::find("hay.utility")` returns the descriptor and its headless factory.
Each build creates an independent `Utility` composed of a FunDSP `Volume` node
via `Component`. `Device` is the minimal contract for processing, parameters,
and bypass; it does not open devices.

The application owns one audition output `UtilitySlot` (not one per track). UI
actions validate and publish state in a single `AtomicU64`; each adapter
prepares the DSP instance before building the stream. The callback reads once
per block, applies changes, and processes after track Volume/pan, before the
final clamp. Inserting and removing use the pre-allocated instance and smooth
transitions to unity gain: they never construct or destroy processors inside
the callback. Parameters survive stream restarts, not application shutdown.

The former global gain/bypass control now belongs to Utility. Faders and
Mute/Solo predate it and remain independent. Factories allow independent
instances, while the UI host keeps the output slot separate from the Track FX
Tree. Available track chains reduce to linear gain; there is no dynamic
loading. The catalog publishes metadata/commands, while device construction and
chain compilation live in `devices`.

`audio/output.rs` shares format selection. `playback.rs`, `piano/`, and
`drums/` own separate, mutually exclusive streams. Clips require the file's
sample rate; piano and drums follow the device's sample rate. The current
master is a hard clamp, not a limiter.

`instruments::Piano` wraps `audio::piano::PianoPlayer` and holds sustained
notes, mouse note, and catalog descriptor. The UI no longer imports the player
or decides when to open the device: it only calls `note_on`/`note_off`, and the
instrument opens CPAL on the first note. Mutual exclusion with clip and drum
streams remains coordinated by `ui/audio_actions.rs`.

The Arrangement supports overlaps without overwriting clips. Edge trimming
changes the visible window (`trim_start`/`trim_len`) while preserving the
source file or pattern. The active clip draws above earlier ones of its type;
MIDI draws over audio. This editing/presentation policy now connects to
PR-04's audio clip mixing: each track sums its clips before FX. MIDI
instruments still use separate adapters.

`ui/clip_menu` owns Arrangement menu context and actions, separate from
`PianoRoll`. Its option list serves both keyboard and mouse; only MIDI offers
opening the piano roll. `ui/clip_actions.rs` concentrates common operations and
`timeline/clip_edit.rs` splits/restores windows without modifying sources. An
`AudioClip`'s name belongs to the instance, separate from its `Arc<AudioFile>`
name. Splitting preserves alignment of both windows; restoring recovers the
original start down to the beat-zero boundary. Muting, changing gain, and
editing windows stop current playback; they do not perform live plan editing.

`drums/mix.rs` segments the loop by frames. `drums/kit.rs` prepares velocity
layers in one sfizz engine per piece and falls back to the synthesized voice
when a piece has no layers. It tunes relative to the base note, resolves choke
groups between pieces, and measures peaks after their faders. The Drums bus
sums with MIDI/WAV before master Utility and CPAL.

`drums/live.rs` publishes note plans and controls through the existing RCU
mechanism. The worker prepares layer changes and settings that alter voice
configuration. Two bounded queues separate handoff to the callback from
retirement on the control thread, with a revision number to discard stale
preparations.

**Send to Arrangement** creates MIDI clips per piece and occurrence at the edit
cursor. Each clip stores KitId, piece, and source pattern in Loro, with its
ClipId as occurrence identity. Linked clips project that piece's notes when
editing the pattern or opening the project. Moving, trimming, or muting affects
the occurrence. Editing its notes makes it local while keeping its output on
the same piece. Events from those clips route through the kit and its bus
during playback, outside normal track or Thread MIDI routing. The absolute plan
reserves up to two seconds of tail from its last event. Offline Arrangement
export for the drum kit remains pending.

## Extensibility

Elevate maintains `Primitive`, `Component`, parameters, and `NodeId`.
`ControlEvent` is still a synchronous change request, not a notification bus.
`PatternAction` is a shared UI operation, not the global action catalog.
`elevate::catalog` is the first index of instruments, primitives, components,
and actions; its commands are provisional strings until the action system
described in README exists. The future host will connect musical events and DSP
without importing GPUI types.

## Reusable MIDI input

Layers, from data to screen; none imports the next:

1. `musical/midi.rs` (done): `MidiMessage` (NoteOn/NoteOff/AllNotesOff),
   `MidiTarget` (Instrument or Sequencer), and `MidiServer` (server/client
   architecture). Controllers publish messages to the server without knowing
   who is listening; when focus switches clients, `MidiServer` automatically
   emits pending `NoteOff` events to the previous client so no instrument
   hijacks MIDI or leaves stuck notes.
2. `musical/controller.rs` (done): `ComputerKeyboard`, Ableton-style computer
   keyboard as MIDI: `M` toggles on/off, `a w s e d f t g y h u j k o l p ;`
   notes, `Z`/`X` octave, `C`/`V` velocity. Self-contained state (octave,
   velocity, held keys); produces messages. When disabled, it reacts only to
   `M`. Any new controller (physical MIDI, XY pad) produces the same
   `MidiMessage` values.
3. `ui/audio_actions.rs`: `apply_midi` publishes to `MidiServer` and dispatches
   `RoutedMidi` to the active client (`Instrument` or `Sequencer`);
   `sync_midi_focus` updates the subscribed client when changing views, tracks,
   or windows.
4. `musical/keyboard.rs` + `ui/components/keyboard.rs` (done): reusable
   clickable keyboard with octave bar; emits notes via callback.
5. Pending: pitch bend / CC and its source → destination mapping; physical MIDI
   (`midir`, requires approval).

## Musical focus and visual position

`ui/transport::handle_performance_key` prioritizes Space and an active MIDI
keyboard across musical focuses in the workspace, FX, and instrument window.
The capture phase prevents tree navigation from consuming notes; text inputs
and overlays are respected. Target ownership stays in `MidiServer`; focusing
the same instrument does not cancel notes. The detached window shares physical
MIDI draining without creating a second transport.

`timeline/visual_transport` interpolates drawn coordinates exclusively. It
preserves exact audio and editing position, extrapolates at most 80 ms between
clock samples, and resets interpolation on discontinuities. The playhead
converges within a few frames. The visual loop requests frames while
converging; it never schedules notes or advances audio.

`timeline/slip` shares the content-slip gesture between audio and MIDI, using
beat coordinates during the gesture and converting to seconds only for audio.
The visible window stays fixed and source offsets are clamped to existing
content. Neither the file/pattern is mutated nor is a second playback model
introduced. `toolbar_icon_button` receives active state; the controller remains
the single source of truth for icon, status text, and instrument button.

### VST3 effects in the audio plan

`audio/effects` adapts existing `FxNode` trees into plans for Utility, serial,
parallel, and stereo VST3 processors. Instances live by `FxId`; editing the
tree does not change their identity. `ui/vst/effects` coordinates background
loading and publishes plans via RCU. The callback only reads the published
plan; publishing and plan retirement happen outside the callback. Musical
topology retains only IDs and parameters, importing neither audio nor GPUI.
`FxGain` keeps its scalar ramp for Utility chains and also carries an effects
route for audio/MIDI streams. Binary state saving, instance duplication, group
buses, and VST3 export remain pending.

## Extracted clip source (PR-04, commit 1)

`audio/clip_source` owns references to original or resampled samples and clip
boundaries in output frames. Its render method takes an absolute position and a
borrowed block; it overwrites samples, outputting silence outside the range. It
does not open CPAL, advance its own clock, allocate memory, or prepare
resources during render. It allows reusing the same source across different
block sizes.

`audio/playback` prepares that source before building the stream and preserves
position, FX, level, pan, Utility, and visual publication. Worker
preparation/resampling and cancellation stay on the existing path. The second
increment uses this source to mix clips; the fourth increment adds seek/loop
and FX preparation at the actual sample rate.

## Audio clip mixing (PR-04, commit 2)

`PreparedPlayback` selects an output and prepares `playback/mix::Mix` on the
worker. The plan supports up to 256 tracks and 4096 clips. Each track retains
its `TrackId`, trimmed/resampled sources, level, balance, and FX route.
Rendering sums clips with their individual gain into a track bus, processes FX
once, applies level/pan, and sums into the floating-point master. Utility
processes the master and `output::write_stereo` clamps once at the physical
output. Stack-allocated 256-frame buffers; no I/O or per-block allocations. The
callback owns the prepared plan; CPAL is destroyed before state.

The UI snapshots all audio clips, including unselected ones. Stop discards
pending work; changes to sources, track revision, tempo, or output before
completion cancel startup. Existing controls and routes are published by
TrackId to avoid applying the selected track's settings to master. The third
increment verifies and completes per-track mixing operations.

A single frame counter drives all sources and ends at the last clip. Offsets,
live loop, and live seek are connected to the shared clock. Updating sources
during Play remains pending: the source plan is immutable. MIDI mode retains
its current priority and is not yet mixed with these clips. Loro receives
neither buffers nor processors; global saving and collaboration remain pending.

Mute/solo/level/balance resolution lives in `musical/track/mix` and is shared
between preparation and UI controls. `UNITY_LEVEL` defines the unity fader;
mute overrides solo, multiple solos remain audible, and existing parent-group
inheritance is preserved. Per-track atomics are addressed by TrackId,
regardless of selection or visual order. The mixing test verifies changes
during audio rendering and track reordering.

## Live editing and transport ownership

Only explicit transport commands may request Stop. The player also releases its stream at natural completion or device failure. The UI sends ordinary edits to the score queue and structural changes to `playback/graph.rs`. A worker prepares the new mix at the running stream rate, including missing voices, group routing and delay lines. It coalesces pending snapshots. Failed preparation leaves the current mix installed.

At a block boundary the audio thread transfers surviving voices, track DSP state and the active drum bus. The transport cursor, master processing and count-in remain in the same callback. The return queue moves replaced graphs back to the control thread for destruction. The default Drums Pattern alone does not enable drum playback in Arrangement.

## Audio transport and sample-rate preparation (PR-04, commit 4)

`audio/playback/transport::Cursor` adapts the existing `musical::time::Transport`;
it does not create a second clock. It splits each block along loop boundaries
and calls the same mixer with absolute positions. The callback publishes frames
and end-of-playback; seek/loop commands are published through
`audio/publication` (RCU extracted from the rack). A confirmed revision
prevents an earlier end-of-playback from closing the stream before handling a
seek or a new loop. There are no allocations or locks during render; publishing
and retirement occur on the writer.

`ui/transport/audio` centralizes commands and buttons. Home and ⏮ seek to zero,
`:transport.seek 8` jumps to beat 8, `:transport.loop 0 8` repeats two 4/4
bars, and `:transport.loop off` disables looping. Positions start at zero. Stop
closes the stream and keeps its last observed frame at the edit cursor. Loading
prepares all clips, including those before the cursor, so seeking back to them
works. Stop cancels pending work; other audition streams continue stopping when
switching to audio mixing and vice versa.

Before activating a route, `Rack` registers the actual sample rate and prepares
its Lua components. Each instance maintains per-sample-rate DSP variants via
RCU and shared atomic controls. The callback selects the already-prepared
variant; the UI draws the curve at the active sample rate. A canceled worker
does not invalidate another variant. When publishing a new plan, all registered
sample rates—including new FX—are prepared before swapping in the active plan.
VST3 does not re-prepare this way: an incompatible sample rate is rejected
before startup and requires reloading the plugin. Loro data, UI, and processors
remain separate; session looping does not imply global persistence or project
collaboration.
