#!/usr/bin/env bash
# Build the two native bundles and check their public ABIs before installation.
set -euo pipefail
cd "$(dirname "$0")/.."
case "$(uname -sm)" in
    "Linux x86_64") arch=x86_64-linux ;;
    "Linux aarch64") arch=aarch64-linux ;;
    *) echo "This packaging script expects native Linux x86_64 or aarch64." >&2; exit 1 ;;
esac
target=${CARGO_TARGET_DIR:-"$PWD/target"}
mkdir -p "$target"
target=$(cd "$target" && pwd)
export CARGO_TARGET_DIR="$target"
cargo build --locked --release -p lab440-vst3 -p lab440-clap
dest="$target/release/lab440"
vst="$dest/Lab 440.vst3/Contents/$arch/Lab 440.so"
clap="$dest/Lab 440.clap"
install -Dm755 "$target/release/liblab440_vst3.so" "$vst"
install -Dm755 "$target/release/liblab440_clap.so" "$clap"
if [[ ${LAB440_WITH_EDITOR:-0} == 1 ]]; then
    cargo build --locked --release -p lab440-editor
    install -Dm755 "$target/release/lab440-editor" "$dest/editor"
fi
cargo test --locked --release -p lab440-engine
LAB440_VST3="$vst" cargo test --locked --release -p lab440-vst3 --test host
LAB440_CLAP="$clap" cargo test --locked --release -p lab440-clap --test host -- --include-ignored
printf 'Verified %s\n' "$vst" "$clap"
