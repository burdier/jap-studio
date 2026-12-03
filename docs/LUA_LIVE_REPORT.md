# PR-08: Measurement and Scope Decision

## Reproducible diagnostic

Command: `distrobox enter gpui-dev -- cargo run --release --example lua_live_latency --locked`.
Run on November 15, 2026 on an Intel Core i5-13420H (12 logical CPUs),
Linux 7.3.3-ogc1.1.fc45.x86_64, Rust 1.99.1, and `mlua` 0.12.2. System load average at
measurement time: 1.67/1.85/1.78; CPU frequency is dynamic. The diagnostic uses 48 kHz,
2,000 blocks per case, eight events per instance, and 64/128/256/512-frame buffers.
The baseline runs the same event walk and note tracker in Rust without Lua; values are
in-memory batch wall-clock times, **not** full CPAL callback times. The benchmark
pre-allocates its timing vector before the loop and prints the table afterward.

| Frames | Instances | Base p50 µs | Lua p50 µs | Lua p99 µs | Lua p99.9 µs | Lua max µs | Missed deadlines |
|---:|---:|---:|---:|---:|---:|---:|---:|
| 64 | 1 | 0.025 | 1.248 | 1.476 | 4.364 | 6.074 | 0 |
| 64 | 8 | 0.121 | 9.229 | 12.291 | 14.559 | 33.476 | 0 |
| 64 | 32 | 0.466 | 36.961 | 74.275 | 92.427 | 105.400 | 0 |
| 128 | 1 | 0.023 | 1.171 | 1.356 | 2.230 | 4.382 | 0 |
| 128 | 8 | 0.118 | 9.152 | 11.952 | 13.125 | 13.269 | 0 |
| 128 | 32 | 0.433 | 37.032 | 47.962 | 54.158 | 60.486 | 0 |
| 256 | 1 | 0.023 | 1.166 | 1.608 | 2.825 | 3.813 | 0 |
| 256 | 8 | 0.119 | 9.101 | 11.749 | 12.711 | 13.295 | 0 |
| 256 | 32 | 0.457 | 36.664 | 45.441 | 52.250 | 53.184 | 0 |
| 512 | 1 | 0.023 | 1.163 | 1.927 | 2.317 | 4.011 | 0 |
| 512 | 8 | 0.118 | 9.131 | 11.963 | 13.401 | 14.700 | 0 |
| 512 | 32 | 0.472 | 36.754 | 44.945 | 54.832 | 152.171 | 0 |

The deadline for a 64-frame block at 48 kHz is 1,333 µs. Zero misses in this synthetic
diagnostic neither proves the full callback meets deadlines under load nor bounds the
worst case. The p99.9 sample contains only two observations per case; an RT decision
would require longer sessions with live audio.

## Audit of the executed path

In `mlua` 0.12.2, `Function::call` acquires `Lua::lock()` (a reentrant mutex guard),
prepares the stack, calls `lua_pcall`, and translates errors/results. Inside Lua,
permitted scripts can allocate tables and trigger heap allocation or GC. The 2 MiB limit
caps total memory, not the work or latency of an allocation or GC pause. The 1,000-instruction
hook can only observe an overrun after it has happened; the 2 ms budget is not a hard
deadline. Nor has the callback been measured alongside instruments, FX, and physical output.

**Decision:** PR-08 closes with the revised scope defined in `LUA_LIVE_PROFILE.md`.
The Lua transposer is applied to MIDI snapshots on the worker before Play; the audio
engine receives the resulting pattern and never runs Lua in audio. Any failure cancels
the entire preparation and leaves editable clips intact. `LiveNoteProcessor::process_or_disable`
releases targets of already-published notes and disables that instance, though it is not
yet wired into RT. Live musical Lua remains pending, and PR-09 cannot claim live rules for it.

Verification: `distrobox enter gpui-dev -- bash scripts/check.sh` passed; 95 binary
tests passed and one optional VST3 test was ignored. An earlier parallel run failed in an
unrelated MIDI export test; that test passed in isolation, and the entire binary suite
passed serially. For this reason, `scripts/check.sh` runs the binary audio tests serially.

To test the pre-Play path from the project root:

```bash
HAY_LUA_PREPLAY_SCRIPT=assets/scripts/components/midi/transposer.lua bash scripts/run.sh
```

Open a MIDI clip, press Play, and hear the seven-semitone transposition.
The piano roll pattern keeps its original pitches; Stop and Play regenerate the snapshot
from the current file. Unset the variable to play back without transformation. This path
is local to the current run and is not persisted in Loro.
