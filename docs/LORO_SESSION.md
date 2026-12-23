# Session State and Collaboration

## Keep a take and change one phrase

Select a range, activate Loop, leave Punch off and disable Ovr for MIDI. Use Record for MIDI or Mic for audio. Keep tempo and loop bounds fixed through at least two passes. Stop, select the clip marked ↻ and compare the numbered takes above the ruler. Use **Choose range**, drag over a phrase in the clip and choose its take. **Whole clip** restores full-length selection. An asterisk marks an incomplete pass. Undo restores the previous choice.

Work on one unlocked clip without loop extension. Keep the recording files beside the project and verify playback on the receiving computer. A project path can be passed directly to the executable, for example `jap-studio "/path/My song.loro"`.

## Session architecture

Ardour serves as a reference for separation of concerns: the XML session file
describes editable objects, while the session directory stores audio, MIDI, and other
assets. Ardour does not use Loro for that file. Its objects expose state-reading and
state-restoration operations; Hay can apply the same separation with its Loro
document without copying the XML format.

References: [Ardour sessions](https://manual.ardour.org/introducing-ardour/understanding-basic-concepts-and-terminology/),
[Ardour files and snapshots](https://manual.ardour.org/ardourmanual.html),
[Loro sync](https://loro.dev/docs/tutorial/sync).

## Hay Map

| Editable state | Loro document | Runtime |
|---|---|---|
| Tracks, Threads, FX, and MIDI notes | Stable IDs, lists, and maps per entity | Plans and voices prepared outside the callback |
| Tempo and time signature | Separate project fields | Shared transport in frames |
| Level and pan | Fields per `TrackId` | Mix controls published to the engine |
| Audio clips | ID, `TrackId`, UTF-8 path, position, trim, and properties | Decoded file and buffers outside the callback |
| Plugins and samples | Pending: type, asset, and serializable state | Instances and editors with their own lifecycle |

Schema 4 optionally accepts tempo, time signature, level, pan, and audio clips; an older
snapshot defaults to 120 BPM, 4/4, level 75, and pan 50. `set_tempo`, `set_meter`,
`set_track_level`, and `set_track_pan` write independent fields. This lets two replicas
editing different controls merge their operations without a full save clobbering the
other. Time signature is written as a single value (`7/8`) to avoid mixing parts of two
concurrent edits; every merge is applied to a candidate before publishing the document.

`project/audio` stores metadata for each WAV clip in per-ID maps and clip order in a
movable list. `AudioFile::decode` retains the canonical asset path, and duplicated clips
receive a new ID even when they share the same source. The document allows reading
metadata even if the file no longer exists: path resolution and decoding must happen when
preparing a candidate session for Open. Paths are UTF-8. `audio.collect` copies sources
into a new `Audio/` folder and saves `session.loro` with relative paths; if multiple clips
share a file, it is copied only once. The folder is published after all copies and the
snapshot complete. Clips in the open session are repointed to the copies if they still use
their original source; the original files remain untouched. An in-memory-only source cannot
be saved as a file reference.
Position and gain support per-field edits so independent changes from two replicas can
merge; they are not wired to UI gestures yet.

Loro converges operations received by replicas. Hay must define the musical response to
concurrent edits that could leave invalid references, such as deleting a branch while
another replica routes a clip to it. The current `merge` rejects invalid candidates.
Continuous editing requires deterministically resolving or deferring those changes and
testing convergence in both orders. Audio transport, voices, and buffers are not CRDT data.

## Local Open and Save

`ui/project` captures the editable UI state, keeps the document from the last opened file,
and reconciles the next save onto it. Save As updates the file location only after success.
Writes use the atomic replacement provided by `ProjectDoc::save`.

Opening validates the document, resolves paths relative to the project file, deduplicates
audio decoding, and verifies SoundFonts/presets before publishing the session. Changes
made during loading or a missing asset preserve the previous session. Restored IDs reserve
the counters for future tracks, clips, and instruments.
`project/instruments` adds optional Hay Piano records with path, preset, and parameters;
older documents remain readable, while the UI rejects instruments without recoverable
state. Sampler/VST3/host FX remain pending.

The scope and exclusions for this increment are documented in README, "Open and Save Projects".
The `audio.collect` action retains its previous scope; it is not a full project save and
does not bundle SoundFonts automatically.

## Live Collaboration over Iroh

Open a saved copy of the same project in each window. In the first window, choose
**File → Share Session** and click **Copy Invite** in the dialog. You can also select
the code and copy it with Ctrl+C.
In the second window, copy that invite and choose **File → Join**. The window title shows
**In Session** once the guest connects. **Leave Session** closes the connection.
The Wayland test read the invite from the clipboard and used it in the second window.

Both windows exchange editable `.loro` state live. This includes tracks, groups, Threads,
and track Utility, tempo and time signature, mix controls, Arrangement clips along with
their MIDI notes and controls, Drums Latex, and Hay Piano. Dragging multiple clips
publishes on mouse release. If the Piano Roll has the same clip open, it keeps focus as
incoming notes arrive.

On join, the guest window receives the host's state. Afterward, both sides send Loro
operations tagged with the version they edited from. Edits on different clips can be
merged. If both sides edit the same clip incompatibly or a merge leaves invalid
references, the session closes and each musician can save their changes locally. Saving
remains a local action.

Audio sources, samples, and SoundFonts are shared by reference and must be available on
both copies. Sampler, external plugin state, MIDI Learn, and output Utility remain outside
recoverable state. Each window controls its own selection, view, and transport.

Using two windows of the same release build, two clips on different tracks were moved,
duplicated, and deleted in both directions. With the same clip open in both Piano Rolls,
the host duplicated notes and the guest deleted and restored them. Changes appeared before
saving. Both saved files retained identical IDs, positions, and notes, as well as the
shared tempo and mute states.

## One-Shot CLI Exchange

With the `p2p` feature enabled, the Hay binary itself provides a one-shot exchange between
two `.loro` copies of the same project. The host generates a single-use invite and both
processes authenticate with distinct Iroh identities. Each side validates the session
origin and merges its peer's operations before atomically saving its own copy. The invite
grants access to the document history and should be shared only with the intended
collaborator. The pilot limit is 16 MiB of operations per replica.

```sh
cargo build --release --bin daw-gpui --features p2p --locked -j 2
target/release/daw-gpui --collab share host.loro
target/release/daw-gpui --collab join guest.loro '<invite from HAY_INVITE>'
```

`share` runs Iroh in automatic mode. It optionally accepts `direct` (no relay) or `relay`
(no direct IP connection). After `relay`, you may pass a custom relay URL. The `HAY_SYNC`
output reports the chosen path.

To verify both directions, use two fresh output directories. `probe` creates a test
project, copies the base file, makes one change in each copy, launches two processes of
the same binary, and checks that both files recover both changes.

```sh
target/release/daw-gpui --collab probe /tmp/hay-p2p-direct direct
target/release/daw-gpui --collab probe /tmp/hay-p2p-relay relay
```

The release test passed first over direct QUIC, then via an official local `iroh-relay`,
and via a public Iroh relay. Both relay tests disabled direct IP sockets. In every test,
both copies recovered the host's hi-hat hit and the guest's level 53 change.

Changes from one-shot exchanges are written directly to the `.loro` files and appear when
opened in Hay.

## Next Increments

1. State for Sampler, plugins, Pattern, MIDI Learn, and output Utility.
2. Integrate asset collection into the active project and missing-asset recovery.
3. Transfer audio files and SoundFonts associated with the shared project.

VST3 effect nodes store their preset in the binary `vst_state` field. Each participant
needs the same effect class installed. Branch volume and Solo sync under independent keys
and preserve the currently sounding instance.
