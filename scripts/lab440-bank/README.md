# Lab 440 local voicing

The converter writes a local bank of editable synth controls. The optional
`lab440_match` example compares program renders offline. Neither the original
instrument nor the analysis files are needed for playback.

## Conversion

Run `python3 -B scripts/lab440-bank/convert.py SOURCE OUTPUT`. The report
lists conversions, approximations and skipped files. Keep both the original
bank and the report. Conversion handles a partial filter mix by splitting
the return at the output of each stage, including series connections.
Two-pole low-pass and high-pass inputs on Classic use cable destinations
19–22. The original filter inputs retain their original response.

## Optional reference matching

Use local reference tones you have permission to render. Prepare one
directory per test note. Each must include a UTF-8 `status.tsv` without a
header. Its fields are zero-based row number in the baseline bank, exact
program name, and state. For `ok` rows provide `NUMBER.f32` with exactly
48,000 stereo frames of interleaved little-endian float32 at 48 kHz.
Start at note-on and hold for one second at 120 BPM. Verify each source
state before marking it `ok`. When a plugin rejects a preset, mark the
row `rejected` and exclude any audio from the plugin's fallback patch.

Run the example in release mode with the existing UI feature and FFT
dependency. Start with a fresh output path for each pass. The baseline is
the bank to preserve, including its order, names and categories. The second
bank supplies candidate settings matched by exact name. Use the converter
output in both positions for a new bank.

```sh
cargo run --release --locked --example lab440_match -- baseline.tsv converted.tsv C4 voiced.tsv
cargo run --release --locked --example lab440_match -- voiced.tsv --low C3 balanced.tsv
```

The first pass uses MIDI 60 at velocity 100. It measures stereo power
before and after 100 ms, estimates the contour of a one-second note, and
compares energy fractions across six bands. A change to master level alone
cannot improve the spectral score. It tests native oscillator shape, filter
routing, cutoff, saturation and parallel dry taps. The second part predicts
the response of signed Body and Presence sends, then renders the candidate
to check it against the target. Use `-` in place of the converted bank for
the send fitting step alone. The `--low` pass takes MIDI 48 at velocity 85.
It adjusts the low-register sends independently. MIDI 60 and higher retain
their original response to these two low-register inputs.

Two optional passes, `--attack` with C4 and `--attack-low` with C3, test
a small pre-filter oscillator send when the rendered tone still lacks
upper harmonics. Run them after both register passes. The C4 pass cancels
the extra return at C3. An optional `--family` pass with C4 only handles
explicitly rejected sources. It uses the lower quartile of at least 20
valid references in the same category as a conservative brightness target.
It cannot establish equivalence with an unavailable original.

For remaining dark programs, run the optional final pass with both sets of
references. It tests changes to the oscillator mix and existing sources
against both notes, rejecting changes that compromise the other register.
Both manifests must identify the same program at the same row as `ok`.
A subset of rows in the first manifest limits the pass to those programs.

```sh
cargo run --release --locked --example lab440_match -- balanced.tsv --paired C4 final.tsv C3
```

Compare results on another note and a chord. Check the filter sweeps and
the balance of attack, sustain and release by ear at equal loudness.
Keep the prior bank until the candidate has passed review. Loading a
program replaces current edits, while saved project parameters are separate.
The matcher never writes over an existing output file.

Run `python3 -B scripts/lab440-bank/test_convert.py` to check conversion and
`cargo test --release --locked --example lab440_match` to check analysis.
