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

Of 562 CC0 sources, 536 parsed and compiled, including 349 of the 375 previously rejected files. Exactly 334 originals produced a single PDF and MIDI. Nine of those originals failed to import. The reference MIDI for caromioben.ly had an unfinished note, leaving 324 complete comparisons.

| Measure | Previous | Current |
| --- | ---: | ---: |
| Imported and compiled | 187 | 536 |
| Comparable with original MIDI | 110 | 324 |
| Exact at import | 45 | 136 |
| Exact final MIDI | 91 | 247 |
| Exact at all three stages | 43 | 122 |

Of 236,130 reference events, 234,358 matched in the final MIDI, with 1,869 extra events. These totals cover only the comparable subset. The cohort grew, so compare individual pieces when checking for regressions. An exact final MIDI can hide an intermediate difference. Czerny Op. 821 No. 1 has one different imported release and an exact re-engraved MIDI. Compare all three stages when evaluating an edit.

Of the remaining 26 rejections, 21 depend on unsupported Scheme expressions. Five involve an out-of-range pitch, a grace group, a property assignment, an articulation or conflicting opening meters. The reader consumes known literal metadata without executing source code. The writer can omit layout directives and additional lyric verses. Re-engraved parts use sounding pitches. Check written transposition, dynamics, cue notes and fingerings against the source before printing.
