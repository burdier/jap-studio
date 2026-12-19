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
