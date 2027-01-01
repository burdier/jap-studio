# Score editor and LilyPond import — Jap Studio

[Download Jap Studio](https://jap.sevenpitch.dev/#descargar) for Linux x86_64, Windows x64 or macOS Apple Silicon. The score editor is available from a MIDI clip.

## Install the engraving engine

Install LilyPond 2.26 from [lilypond.org](https://lilypond.org/download.html). Jap Studio searches for the executable through `JAP_LILYPOND`, then `~/.local/bin/lilypond`, then PATH. Set `JAP_LILYPOND` to the full executable path if it cannot be found. The executable must be accessible and runnable from the DAW process. The released Flatpak does not bundle LilyPond; use the Linux portable tarball with a host LilyPond installation if the sandbox cannot run the engraver. Importing supported .ly notation itself does not require LilyPond.

## Open and navigate a score

1. Open a MIDI clip in the Piano Roll. Choose **Score**, **Both**, or **Print preview**.
2. Choose **1×**, **2×**, or **4×** bars per system. Use the arrows to navigate and **Follow** to follow playback.
3. Let automatic detection choose the clef, piano grand staff, and written meter. **Piano**, **Treble/Bass**, hand split, key, pulse fitting and **Legato** let you refine the notation. Use **Detect** to restore automatic interpretation. The project remembers the clip's settings.

## Read a live take

On a single staff, **Detect** treats near-simultaneous keys with similar releases as a chord. It estimates a steady written pulse from up to 384 attacks if at least eight span four project beats. Exact programmed figures and supported tuplets keep the fine grid. Imported LilyPond and clips with tempo or meter changes keep their original reading.

Use **1/8**, **1/16** or **1/32** to choose a written grid. **1/128** returns to the fine reading. When the displayed pulse differs from the project, click the tempo arrow to use the project pulse on the staff. **Detect** analyzes the take again. These choices apply to the editor, print preview and export. They preserve MIDI, the recording and the project tempo. The fidelity comparison still measures differences against the original performance.

## Edit music and written expression

| Control | Result |
| --- | --- |
| Click a duration, then click the staff | Insert a note with the selected figure |
| Drag a note or right-click | Move or delete the corresponding MIDI note |
| Select notes and choose Set figure | Change their written durations; playback and MIDI timing stay intact |
| Tie | Toggle an internal tie on one note, or connect two touching notes of the same pitch and voice |
| Slur | Select two notes in the same voice and add or remove a phrase |
| Expression / Ornaments & piano | Add written dynamics, articulations, ornaments, fingerings, arpeggios, and related notation |
| Multi | Toggle selection without holding a modifier; select two endpoints for a hairpin or pedal line |
| Auto | Clear written overrides and attached links from selected notes |
| Playback | Explicitly apply velocity or gate-related changes to the sounding MIDI |

In the piano roll and Stepper, moving notes during playback updates the audible timing and pitch at each snapped position. Release commits the edit; Escape cancels it.

Score marks, written durations, ties and slurs are saved by note ID in the .loro project. Written interpretation and actual note edits have different effects: moving or deleting a note changes MIDI, while the written-only tools preserve its performance. Undo and redo are shared with the arrangement.

## Import a LilyPond score

Choose **File → Import LilyPond (.ly)**, click **Import .ly** in the score editor or print preview, browse for a file in the explorer, drop it into the arrangement, or enter:

```text
lilypond.import "/path/to/score.ly"
```

Each staff becomes an editable clip on its own Hay Piano track. PianoStaff and GrandStaff group both hands together. Parts align at the cursor or drop point and retain leading rests. If the project is empty, the imported tempo and time signature are adopted. An existing project retains its tempo and meter. One undo removes the entire import, and redo restores it.

- **Tempo** (`\tempo`) changes playback while preserving written note values. With `\tempo 4 = 120 c'4 \tempo 4 = 60 e'4 g'4 c''4`, the first quarter note lasts half a second and each of the next three lasts one second.
- **Meter** (`\time`) changes the signature shown in **Score** and **Print preview**. With `\time 3/4 c'4 d' e' | \time 2/4 f'4 g' |`, the second bar starts in 2/4. Check the ending before printing. Jap can show an extra quarter rest after the last bar in this example, although the clip ends after five beats.

The importer accepts self-contained UTF-8 files up to 4 MiB, including named music, relative or absolute pitches, chords, polyphonic voices, ties, slurs, tuplets, pickups, transposition, simple lyrics, grace notes and repeats. Explicit unfold repeats are expanded; volta repeats and their endings follow their written sequence once. External includes, executable Scheme and unknown music commands are unsupported. Invalid imports leave the project untouched.

For example, a vocal score with two separate voice staves and a PianoStaff imports as three Hay Piano tracks. The written information is reconstructed for each clip. Its spelling, voice assignment and page layout may differ from the original engraved score.

## Print and export

**Print preview** renders the full clip with LilyPond and provides page navigation, fit and zoom. **PDF / .ly** saves the score, and **Copy .ly** copies the generated LilyPond source. Exported notation uses the clip's saved reading and written marks.

If engraving fails, check the LilyPond executable setting and retry. For complicated imported scores, work from the MIDI and written marks or simplify the source where required. The original .ly file remains available for comparison.
