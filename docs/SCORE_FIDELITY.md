# Score fidelity

Open Score and click **Fidelity · ?**. Check render compares the current whole clip with the MIDI produced by compiling its generated notation. Click the result to toggle details. Use **Copy differences** for missing and extra events by tick, pitch and length. An altered length produces one event on each side. The check includes duplicate notes and ignores track ordering. A check is invalidated when the clip or reading changes.

For newly imported LilyPond files **Import vs MIDI** takes an independently generated MIDI of the complete original work. It compares that file against a fresh parse of every part of the stored source, excluding later edits. Choose the matching edition and repeat treatment. **Copy original .ly** recovers the original text. Original text is stored as inert project data. For multi-part files exceeding 8 MiB in aggregate it lives on the first part only. Only generated notation is compiled in the app.

The green check covers pitch, onset and duration at 960 PPQ. It does not certify visual layout, clefs, text, spelling, dynamics, expressions, tempo, hand assignments or audible performance. Unisons may collapse in LilyPond MIDI. Grace notes, staccato and score-only edits can change durations. Markup text, chord fingerings and placement properties can be omitted. Inspect the source before publication.

## Reproduce on Linux

Use a fresh working directory for output, Bubblewrap, the standalone LilyPond 2.26.0 distribution on PATH and Python 3.11+. The MutopiaProject/MutopiaProject archive at f0ea248460277d69abe497f962c492d35886b1d4 has SHA-256 d45b4ee8678911e510fa134d3057d1d636a9e856e6f0add9fddd106a9fb85688. Extract its ftp directory into /tmp/mutopia. This study selects files labelled CC0-1.0 containing a MIDI block and no include directive by byte search. It is not representative of every edition.

```sh
cargo build --locked --no-default-features --example score_fidelity --example compare_score
python3 scripts/fidelity/corpus.py /tmp/mutopia /tmp/refs
PYTHONPATH=scripts/fidelity python3 -c 'from corpus import sources, Path; r=Path("/tmp/mutopia"); print(*(p.relative_to(r) for p in sources(r)),sep="\n")' > /tmp/list.txt
target/debug/examples/score_fidelity /tmp/mutopia /tmp/run < /tmp/list.txt > /tmp/run.tsv
python3 scripts/fidelity/render.py /tmp/run
python3 scripts/fidelity/report.py /tmp/refs /tmp/run target/debug/examples/compare_score
```

The CSV includes rejections, missing or multiple outputs and compiler failures. Import compares reference to parsed notes. Write compares parsed notes to generated MIDI. Roundtrip compares both compiled MIDIs. PDF compilation alone cannot establish visual equivalence. A reference that fails on this version is unverified. Inspect each job's log. Keep the reference directory fixed when testing a new revision.

## Baseline and regression gate

Run `python3 scripts/fidelity/regression.py /tmp/run.csv` after the benchmark. It fails if a previously available check disappears or either missing or extra event counts increase on any piece. The pinned snapshot records reference availability, parse success, render success and pairs of unmatched counts at import, write and roundtrip. Review individual results before replacing a snapshot.

All 562 CC0 sources in the pinned sample now import and compile to a PDF and MIDI. Of the 26 recovered files, nine have a comparable original MIDI and five of those nine match it exactly after engraving. LilyPond produced a single PDF and MIDI for 334 originals. The reference MIDI for `caromioben.ly` contains an unfinished note. That leaves 333 complete comparisons. The other 228 originals include 213 compiler failures, ten missing or multiple MIDI outputs and five missing or multiple PDFs.

| Measure | Previous | Current |
| --- | ---: | ---: |
| Imported and compiled | 536 | 562 |
| Comparable with original MIDI | 324 | 333 |
| Exact at import | 136 | 172 |
| Exact final MIDI | 247 | 292 |
| Exact at all three stages | 122 | 167 |

Of 241,118 reference events, 240,638 matched in the final MIDI. There were 480 unmatched reference events and 820 additional events. On the same 324 works as before, matches rose from 234,358 to 235,670 out of 236,130. Additional events fell from 1,869 to 532. Sixty works improved their final match count and none lost matches.

The final check can hide differences at import. Czerny Op. 821 No. 1 now matches at all three stages. In No. 14, the score retains quintuplets at 96 ticks while the reference MIDI rounds some gates to 95 at the comparison resolution. All 179 notes match after engraving. In Beethoven Op. 10 No. 2, movement III, the written voices retain one simultaneous unison that the MIDI merges. All 1,915 reference events match after engraving.

### Reviewed changes to the snapshot

The previous gate flagged two increases at the intermediate write stage after fixing duration inheritance following `\skip`. Carcassi Op. 60 Nos. 1 and 3 now retain 15 and 91 simultaneous unisons respectively that LilyPond merges at playback. Every missing event has a simultaneous event of the same pitch lasting at least as long in the output. There are no extra output events in either case. No. 1 improved from 249 to 339 exact final events out of 339. For No. 3 a separate diagnostic copy with the two obsolete paper padding properties changed to dot syntax matched 276 out of 276. The unmodified source still fails in the reference compiler and remains outside the comparison totals.

### Limits

The importer recognises a subset of common engraving helpers as inert data. It never executes user Scheme. Custom layout, text, auxiliary lyrics, combined articulations, changing clefs and enharmonic spelling can differ. Inspect the two PDFs before printing. Confirm voice overlaps in the piano roll, especially where simultaneous notes of the same pitch share a MIDI channel. The largest remaining final mismatch is Liszt’s `ballade.ly`, with 6,740 of 6,958 matching events.
