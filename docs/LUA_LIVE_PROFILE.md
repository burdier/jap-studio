# PR-08: Live Musical Lua Profile

This document sets the contract prior to implementing and benchmarking the processor. The
current sandbox in `src/scripting/sandbox.rs` transforms clips outside the audio callback:
it creates a VM for the operation, caps memory at 8 MiB, and checks a 250 ms deadline via
a hook every 1,000 instructions. Those limits do **not** make that VM suitable for
real-time audio. `examples/midi_edit_latency.rs` measures clip editing; it does not measure
the callback either.

## Lifecycle and planned API

- Each musical instance owns its own VM and script. Loading, validation, initialization,
  allocations, and teardown all happen outside the callback. The host publishes only a
  prepared instance and fixed-capacity state. The first `LiveProcessor` accepts sources up
  to 64 KiB, a 2 MiB VM, 256 events per block, and blocks up to 4,096 frames; it uses a
  250 ms preparation budget and a 2 ms deadline per processed block.
- The processor receives MIDI events ordered by frame offset and returns events for the
  same block. It preserves the offset unless a transformation explicitly declares another
  valid offset within the block. The host preserves source IDs and pairs every NoteOn with
  its NoteOff; Lua expresses the transformation, such as the transposer interval.
- Scripts have no access to files, network, clock, module loading, UI, or plugins, and
  cannot invoke arbitrary C code. The existing transport and mixer remain the sole owners
  of time and output.
- Before activating an instance on audio, the maximum number of active notes must also be
  fixed and the 2 ms deadline verified for every buffer size. If events do not fit,
  overflow is reported and releases are preserved; a NoteOff is never silently dropped.

## Mandatory RT path audit

The next commit must inspect the actual `mlua`/Lua execution path: argument and return
conversion, tables and strings, allocator, GC, internal locks, hooks, error handling, and
`Drop`. Limiting instructions is not enough: a hook can fire after an allocation or a slow
call. No tables may be created per note, and no GC or expensive drops may run inside the
callback. Buffers and event storage are reused. If a bounded path cannot be proven, the
processor is prepared and executed pre-Play over clips without advertising live Lua.

`src/scripting/live.rs` provides a prepared per-instance Lua function that transforms one
typed event into another using a pre-allocated Rust buffer and range validation.
`src/scripting/live_notes.rs` tracks the output pitch and channel of each NoteOn by
`NoteId`; for hardware MIDI without an ID, it releases the most recent press on the same
channel and pitch. Lua chooses the interval in
`assets/scripts/components/midi/transposer.lua`. The tracker commits each full block or
retains the prior state; NoteOffs use their original offset. These methods are explicitly
invoked off RT: `mlua` can still allocate, and its hook-based deadline does not guarantee
an upper bound inside the callback. See [Measurement and scope decision](LUA_LIVE_REPORT.md).

If a script fails or exceeds its budget, the host disables only that instance, preserves
the NoteOffs required for its already-sent notes, and publishes the warning outside the
callback. Seek, Stop, script changes, and removal of a Thread release the original targets
before discarding state. Repeated notes on the same pitch and associated expression must be
covered by tests.

## Measurement and decision criteria

Benchmark in `--release` the same musical path with Lua disabled and with 1, 8, and 32
instances; use 64-, 128-, 256-, and 512-frame buffers, bursts of overlapping notes, and
CCs at the real output sample rate. Record machine, CPU, OS, Rust/Lua version, sample rate,
system load, and iteration count. Collect timings into a pre-allocated structure and
analyze them outside the callback; compute p50, p99, p99.9, max, and missed block
deadlines. Report total callback time and the overhead over the script-free path. Each
block's budget is `frames / sample_rate` seconds; a low average or low p50 does not prove
deadlines are met.

The in-memory benchmark did not miss deadlines, but the audit uncovered a reentrant mutex
and unbounded allocation/GC work on the `mlua` path. Consequently, PR-08 closes with
pre-Play transformation as its revised scope and explicitly leaves live Lua pending. No
alternative runtime is added, and PR-09 is not marked as live processing by inference.
