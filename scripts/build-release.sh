#!/usr/bin/env bash
# Builds the release binary inside gpui-dev and keeps the desktop launcher in sync.
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "$0")/.." && pwd)"
RELEASE_BIN="$ROOT_DIR/target/release/daw-gpui"
LOCAL_BIN="$ROOT_DIR/.local/bin/hay-daw"

echo "==> Building Jap Studio (release + ui + p2p) in gpui-dev..."
distrobox enter gpui-dev -- bash -lc "cd '$ROOT_DIR' && bash scripts/cargo-audio.sh build --release --features ui,p2p --bin daw-gpui"

mkdir -p "$ROOT_DIR/.local/bin"
# Atomic symlink: avoids stale copies and ensures the desktop icon
# and MCP server always use the latest built binary (even if MCP is running).
ln -sfn "$RELEASE_BIN" "${LOCAL_BIN}.tmp"
mv -Tf "${LOCAL_BIN}.tmp" "$LOCAL_BIN"

if command -v update-desktop-database >/dev/null 2>&1 && [ -d "$HOME/.local/share/applications" ]; then
  update-desktop-database "$HOME/.local/share/applications" >/dev/null 2>&1 || true
fi

ls -lh "$RELEASE_BIN" "$LOCAL_BIN"
echo "✅ Release ready and synced with the desktop icon."
