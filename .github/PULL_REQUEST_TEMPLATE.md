## What Changes and Why

<!-- Describe in 2–4 lines the problem this PR solves or the capability it adds. -->

## Layer(s) Touched

- [ ] Lua Scripts / Themes / Locales (`assets/`)
- [ ] Musical Domain / `.loro` Project / P2P (`src/musical/`, `src/project/`, `src/collaboration/`)
- [ ] DSP Primitives / Devices (`src/primitives/`, `src/devices/`)
- [ ] RT Audio Engine / Instruments (`src/audio/`, `src/instruments/`)
- [ ] GPUI Interface (`src/ui/`)
- [ ] Documentation / Scripts (`docs/`, `scripts/`)

## Verification

- [ ] `bash scripts/repo-health.sh --changed` checked (no broken boundaries and within layer budget; if a large legacy file was touched, it did not grow).
- [ ] `cargo fmt --all` and `bash scripts/check.sh` pass.
- [ ] If touching `src/audio/` or `src/primitives/`: no allocations, locks, or I/O in the RT callback; `engine_qa` passes.
- [ ] If adding visible UI text: keys updated across all 5 languages (`assets/locales/*.json`).
- [ ] If changing a boundary or capability: updated [`docs/EDITING_GUIDE.md`](docs/EDITING_GUIDE.md).
- [ ] For a desktop release, record the [native window checks](../docs/PROTOTYPE.md#window-controls-before-release) on macOS and Windows.

## Notes for Reviewers

<!-- Screenshots, manual testing steps, or key design decisions. -->
