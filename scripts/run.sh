#!/usr/bin/env bash
# Builds and runs Hay. From the host it enters distrobox automatically; inside the container it runs directly.
# Usage: bash scripts/run.sh [--release] [cargo run arguments]
set -euo pipefail
cd "$(dirname "$0")/.."
CONTAINER="${HAY_CONTAINER:-gpui-dev}"
if [ -z "${CONTAINER_ID:-}" ] && command -v distrobox >/dev/null 2>&1; then
    # Without this check, distrobox prompts to create an empty container (without Rust or libraries).
    if ! timeout 15 podman container exists "$CONTAINER"; then
        echo "Container '$CONTAINER' does not exist or podman is not responding (set HAY_CONTAINER to override)." >&2
        echo "Check with: podman ps -a" >&2
        exit 1
    fi
    echo "Entering '$CONTAINER'… (first build takes a while; the window will open afterward)" >&2
    extra_env=()
    [[ -n "${HAY_LUA_PREPLAY_SCRIPT:-}" ]] && extra_env+=("HAY_LUA_PREPLAY_SCRIPT=$HAY_LUA_PREPLAY_SCRIPT")
    [[ -n "${HAY_WEAVE_RULE_SCRIPT:-}" ]] && extra_env+=("HAY_WEAVE_RULE_SCRIPT=$HAY_WEAVE_RULE_SCRIPT")
    if (( ${#extra_env[@]} )); then
        exec distrobox enter "$CONTAINER" -- env "${extra_env[@]}" bash scripts/run.sh "$@"
    fi
    exec distrobox enter "$CONTAINER" -- bash scripts/run.sh "$@"
fi
export RUST_BACKTRACE="${RUST_BACKTRACE:-1}"
if [[ -z "${WINELOADER:-}" ]] && ! command -v wine >/dev/null 2>&1 \
    && command -v distrobox-host-exec >/dev/null 2>&1 && [[ -e /run/host/usr/bin/wine || -L /run/host/usr/bin/wine ]]; then
    export WINELOADER="$PWD/scripts/wine-host.sh"
    # Host and Wine live in different PID namespaces; sockets are still shared.
    export YABRIDGE_NO_WATCHDOG=1
fi
exec cargo run --bin daw-gpui "$@"
