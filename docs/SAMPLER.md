# Hay Sampler · sfizz

## Play a loop with Hay Chop

Run `:chop` or drag audio onto **+ Hay Chop**. A drop on an existing Hay Chop track header, lane or instrument panel replaces the sample on that track. To keep both sounds, create another track first.

| What you want | Mode | Try this |
| --- | --- | --- |
| A pitched instrument | Classic | Play a chord. Set Start and Length, then enable Loop and adjust the loop handles and XFade. Release a key to enter the envelope's release phase. |
| A hit that rings until the next hit | 1-Shot → Trigger | Tap and release. The next note replaces the tail, even on the same key at a lower velocity. Turn Keytrack off for fixed pitch. |
| A hit that ends on release | 1-Shot → Gate | Hold the key and use Fade Out to soften the release. |
| A playable break | Slice | Use Mono for one cut at a time, Poly for overlapping cuts or Thru to continue through the remaining audio. |

Switching to 1-Shot or Slice selects Trigger. Use Gate for release-sensitive playing. In Classic and Slice Poly, Retrig replaces the previous voice on the same key while other keys keep playing.

New maps start with eight regions from C2 (MIDI 36). Choose C3 or C4 under First pad to move the mapping. Older maps keep MIDI 48. Use Slices → MIDI to write the pattern at the edit cursor. **Slice by** offers Transient with adjustable Sensitivity, Beat at the current project tempo, Region with 1–64 equal divisions and Manual. Double-click to split, drag a marker to move it or right-click to remove it. Alt-click a transient to pin it. Snap looks for nearby zero crossings. Save the project to keep the edits with the sample.

### Recover a drum part

Double-click an audio clip, select a passage and choose **Separate stems + MIDI**. [Install the optional SCNet model](../scripts/stems/README.md) first. Processing is local. Listen to the four estimates separately and keep the original audio. A full unlocked source may be muted automatically. For a partial range, check the mute states before playback. When a kit and attacks are available, audition the muted drum MIDI separately from the drum stem to avoid doubling. Use **Drum candidate** on one pad to audition a replacement while keeping its pattern.

## Load a sample with Hay Sampler

**Insert Sampler** is available in `[+]`, the track context menu, and as `:sa`
(`:track.insert_sampler`). It creates and selects a track named Hay Sampler with the
instrument assigned and opens its panel. It respects insertion inside groups.
Repeating the action creates another track and another instance with its own sample and
parameters. The catalog action can also be bound to a toolbar icon.

In the existing `[+]` menu, search for **Hay Sampler** (also accepts `:sampler`). It
assigns to the selected track, appears in Track FX, and opens the bottom editor. Load a
file with **Load Sample…**, drop it onto the panel, or use **From Library** with a file
selected in the browser.

In the Browser, **Detect Root** proposes a root note and cent deviation from several
segments of the sample. You can adjust the root with **− / +**.
**Use as Root** loads the file into the active track's Hay Sampler and compensates for the
detected cents. **Preview with Phrase** uses the selected MIDI clip, its trim, and the
project tempo. Preview starts from the beginning of the clip on an independent output and
runs for up to 30 seconds.
**Add to Thread** inserts the tuned sample as a branch with its own fader. From a root
track with an instrument, it creates a Thread in Layers mode. On an existing Thread, it
preserves its mode and keeps the MIDI clip identity. Structural edits stop Play. Saving
preserves the sample path and parameters, including the root note.

The device keeps Hay's colors, typography, buttons, knobs, and keyboard. Its layout
follows Simpler as a reference: modes on the left, waveform on top, region/tuning/voices
below, and filter/ADSR/output on a second row.

- **Drum Kit (Simpler for drums):** shortcut that enables `1-Shot`, turns `Keytrack` off
  (any MIDI key triggers the hit at its original pitch), enables `Choke` (`group=1 off_by=1`)
  so each hit cuts the tail of the previous one (e.g. hi-hats), sets an **AHD** envelope
  (`Attack`, `Hold`, `Decay`, `Sustain = 0`), enables the filter, and enables velocity sensitivity.
- **Classic:** note length governs playback; **Loop** repeats between the loop marker and
  End while held, exiting the loop on note release.
- **1-Shot:** the sample continues playing after note release until its end or the AHD
  envelope closes.
- **Keytrack / Choke / Reverse:** independent toggles to fix or chromatically track pitch
  (`pitch_keytrack`), choke previous voices of the instance, or reverse the sample
  (`direction=reverse`).
- Start, End, and Loop are expressed as percentages of the file. Drag the white markers;
  Alt+drag edits the loop start. Order and minimum range are validated.
- **Hay Filter-style filter (`CurveOverlay`):** **LP / HP / BP** modes (`lpf_2p`, `hpf_2p`,
  `bpf_2p`) with an interactive 2D curve where horizontal dragging controls cutoff frequency
  (continuous log scale) and vertical dragging or scroll wheel controls resonance (dB),
  with `Shift` for fine adjustment and double-click to reset.
- Additional controls include **Hold**, **Pitch Env** (semitones), **Pitch Decay** (ms)
  for percussive punch on kicks/toms, **Vel → Vol** (`amp_veltrack`), and **Vel → Cut**
  (`fil_veltrack`) so Piano Roll velocity curves/ramps/waves modulate dynamics and filter
  brightness.
- Volume, pan, tuning, cutoff/resonance, and envelope use sfizz high-resolution CCs.
  Values take effect according to sfizz modulation/envelope rules; changing the envelope
  does not retrigger an already sounding note.
- Region, mode, filter enable, root note, and voice count prepare a new instance in the
  background. Once ready, previous notes are cut. While dragging, preparation triggers on
  release; requests arriving during preparation are coalesced so only the latest applies.
- **M** toggles the existing MIDI keyboard. The clickable keyboard and MIDI input also work.
  MIDI clips on the assigned track use sfizz on Play alongside WAV tracks and other
  samplers on the same clock and output.
- Export captures the sample and its parameters. It creates independent sfizz instances
  for exported clips and uses the same event consumer as live playback.

## Limits of This Increment

Multiple sampler instances can play simultaneously in the Arrangement. Warp, Slice, LFO,
and MPE are not included. Live audition keeps an individual adapter and interrupts Play
when triggered.
The sampler retains its silent audition stream after Stop so you can play again without
reloading. The project saves the file reference and restores the sampler on open.

Loading decodes the entire file with Symphonia and stages a temporary float WAV for sfizz.
This shares Hay's supported import formats without depending on the codecs sfizz was
compiled with. The asset has shared ownership across playback, preparation, and export,
and is deleted when its last reference drops. Visual peaks are downsampled to at most 1024
points outside the UI. Note playback performs no I/O in our adapter.

## Quick PR-05 Smoke Test

Insert two tracks with `:sa`, load a different WAV in each panel, and create a MIDI clip
with notes on each track. Import another WAV onto a third track and press Play from
Arrangement: all three should be audible together. Mute/Solo should affect only its own
track; changing the sample or a parameter on one sampler and pressing Play again must
leave the other's sound intact. Stop cuts all voices. From Session, Space sums the
provisional pattern into the arrangement on the same output and keeps the pattern looping.

## Native Library and Build

Integrates **sfizz 1.2.3**, revision `4e70dc0bef53b41f2853ed46e26f5911114c92d0`, via its
C API. License: BSD-2-Clause; native dependencies and their licenses are listed in the
official README: <https://github.com/sfztools/sfizz/tree/1.2.3>.

No Rust crate is added. `libc` is reused to load the shared library with an RAII owner,
checked symbols, and an exclusive synth per thread. The library stays loaded until after
the synth is destroyed. Load failures are reported without substituting a mock synth.

On Linux, in an environment with git, CMake, make, and a C/C++ compiler:

```sh
bash scripts/build-sfizz.sh
```

This builds only the library—no plugins, UI, JACK, or tests—and installs it into
`.local/sfizz/` (gitignored). Lookup checks `HAY_SFIZZ`, system libraries, and
`.local/sfizz/lib{,64}` relative to the repository root. If running from another
directory, set `HAY_SFIZZ` to the absolute path of `libsfizz.so`. **Reload** re-prepares
the instrument and also recovers from audio device open errors.

Requested verification: sfizz build, `cargo check --all-targets --locked`,
`cargo check --no-default-features --lib --locked`, and application build. No tests were
run, and auditory or interactive UI validation is not claimed.

## Drums Latex Envelope

Each drum piece uses its own amplitude envelope and persists those settings on save.
**Full Tail** selects one-shot mode and sets Sustain to 100%. Steps trigger the sample,
and its audible duration is shaped by the file and the envelope.
**Cut on Repeat** makes the next hit of the same piece silence the previous one, even
across pitch changes. **Choke Group** links multiple pieces together.
Newly added samples have Full Tail and Cut on Repeat enabled by default. For an already
saved sample, enable them in that piece's **Settings**.
The initial gain for a new sample is 0 dB. Jap Studio initializes sfizz output and MIDI
volume to unity gain. Each hit's level continues to respond to velocity and the piece
fader. Saved projects retain each sample's stored gain value, though the resulting level
may be louder now that sfizz's internal attenuation has been removed.
