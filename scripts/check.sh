#!/usr/bin/env bash
# Run from the project root: distrobox enter gpui-dev -- bash scripts/check.sh
set -euo pipefail
cd "$(dirname "$0")/.."
bash scripts/repo-health.sh --boundaries
cargo fmt --all -- --check
# The workspace defaults to the DAW, so run the choir DSP tests explicitly.
cargo test -p lab440-engine --lib --locked audio::synth::choir
cargo test --no-default-features --lib --tests --examples --locked
cargo test --bin daw-gpui --locked
cargo check --bin daw-gpui --locked
